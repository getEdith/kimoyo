use std::cell::RefCell;
use std::future::Future as _;
use std::sync::mpsc;
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use boa_engine::builtins::promise::PromiseState;
use boa_engine::object::ObjectInitializer;
use boa_engine::object::builtins::JsPromise;
use boa_engine::property::Attribute;
use boa_engine::{Context, JsError, JsResult, JsValue, NativeFunction, Script, Source, js_string};
use serde_json::{Value, json};

use super::invalid;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, float, text};
use crate::{aliases, examples, params};

const CONSOLE_MAX: usize = 1024 * 1024;
const BUDGET: u32 = 4_096;
const LOOP_LIMIT: u64 = 200_000_000;
const RECURSION_LIMIT: usize = 4_096;
const STACK_BYTES: usize = 256 * 1024 * 1024;
const GRACE: Duration = Duration::from_secs(2);

pub fn tool() -> Tool {
    Tool::new(
        "js-run",
        Category::Developer,
        "Run JavaScript in a sandboxed pure-Rust engine (Boa) and capture console output and the final value, with a time limit. Scripts have no network, file or process access",
        params![
            text("code", "JavaScript to run; the value of the last expression is reported, and a returned Promise is awaited").pos().len(1, 1_000_000),
            float("timeout", "Stop the script after this many seconds", 0.1, 120.0).default("5"),
        ],
        run,
    )
    .examples(examples![
        example("Console output and the last value", r##"{"code":"const xs = [3, 1, 2];\nconsole.log('sorted', xs.sort());\nxs.map(x => x * 2).reduce((a, b) => a + b, 0)"}"##).expect("=> 12"),
        example("Classes and getters", r##"{"code":"class Point {\n  constructor(x, y) { this.x = x; this.y = y; }\n  get length() { return Math.hypot(this.x, this.y); }\n}\nnew Point(3, 4).length"}"##).expect("=> 5"),
        example("Await a promise", r##"{"code":"Promise.resolve(21).then(n => n * 2)"}"##).expect("=> 42"),
    ])
    .aliases(aliases![
        alias("javascript-playground", "Run JavaScript and see console output"),
        alias("js-playground", "Try JavaScript snippets"),
        alias("javascript-runner", "Execute JavaScript code"),
        alias("run-javascript", "Run a JavaScript snippet"),
    ])
}

#[derive(Default)]
struct Console {
    lines: Vec<(&'static str, String)>,
    bytes: usize,
    truncated: bool,
}

thread_local! {
    static CONSOLE: RefCell<Console> = RefCell::new(Console::default());
}

fn show(value: &JsValue) -> String {
    value.as_string().map_or_else(
        || value.display().to_string(),
        |text| text.to_std_string_escaped(),
    )
}

fn render(value: &JsValue, context: &mut Context) -> String {
    if value.is_object() && !value.is_callable() {
        if let Ok(Some(json)) = value.to_json(context) {
            return json.to_string();
        }
    }
    value.display().to_string()
}

fn record(level: &'static str, args: &[JsValue], context: &mut Context) {
    let line = args
        .iter()
        .map(|value| {
            if value.is_string() {
                show(value)
            } else {
                render(value, context)
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    CONSOLE.with(|console| {
        let mut console = console.borrow_mut();
        if console.truncated {
            return;
        }
        if console.bytes + line.len() > CONSOLE_MAX {
            console.truncated = true;
            return;
        }
        console.bytes += line.len();
        console.lines.push((level, line));
    });
}

fn console_method(level: &'static str) -> NativeFunction {
    NativeFunction::from_copy_closure(move |_, args, context| {
        record(level, args, context);
        Ok(JsValue::undefined())
    })
}

fn install_console(context: &mut Context) -> JsResult<()> {
    let mut console = ObjectInitializer::new(context);
    for (name, level) in [
        ("log", "log"),
        ("info", "info"),
        ("warn", "warn"),
        ("error", "error"),
        ("debug", "debug"),
        ("trace", "log"),
    ] {
        console.function(console_method(level), js_string!(name), 0);
    }
    let console = console.build();
    context.register_global_property(js_string!("console"), console, Attribute::all())
}

enum Outcome {
    Value {
        shown: String,
        json: Option<Value>,
        kind: String,
    },
    Thrown(String),
    Syntax(String),
    TimedOut,
}

struct Finished {
    outcome: Outcome,
    console: Vec<(&'static str, String)>,
    truncated: bool,
}

fn describe_error(error: &JsError, context: &mut Context) -> String {
    match error.clone().into_opaque(context) {
        Ok(opaque) if !show(&opaque).is_empty() => show(&opaque),
        _ => error.to_string(),
    }
}

fn settle(value: JsValue, context: &mut Context) -> Outcome {
    let promise = value
        .as_object()
        .and_then(|object| JsPromise::from_object(object).ok());
    if let Err(error) = context.run_jobs() {
        return Outcome::Thrown(describe_error(&error, context));
    }
    let value = match promise.map(|promise| promise.state()) {
        None => value,
        Some(PromiseState::Fulfilled(inner)) => inner,
        Some(PromiseState::Rejected(reason)) => {
            return Outcome::Thrown(format!("(in promise) {}", show(&reason)));
        }
        Some(PromiseState::Pending) => {
            return Outcome::Value {
                shown: "Promise { <pending> }".to_owned(),
                json: None,
                kind: "promise".to_owned(),
            };
        }
    };
    let kind = value.type_of().to_owned();
    let shown = render(&value, context);
    let json = value.to_json(context).ok().flatten();
    Outcome::Value { shown, json, kind }
}

fn execute(code: &str, deadline: Instant) -> Outcome {
    let mut context = Context::default();
    context
        .runtime_limits_mut()
        .set_loop_iteration_limit(LOOP_LIMIT);
    context
        .runtime_limits_mut()
        .set_recursion_limit(RECURSION_LIMIT);
    if let Err(error) = install_console(&mut context) {
        return Outcome::Thrown(describe_error(&error, &mut context));
    }
    let script = match Script::parse(Source::from_bytes(code), None, &mut context) {
        Ok(script) => script,
        Err(error) => return Outcome::Syntax(describe_error(&error, &mut context)),
    };
    let result = {
        let future = script.evaluate_async_with_budget(&mut context, BUDGET);
        let mut future = std::pin::pin!(future);
        let mut task = TaskContext::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(result) = future.as_mut().poll(&mut task) {
                break Some(result);
            }
            if Instant::now() >= deadline {
                break None;
            }
        }
    };
    match result {
        None => Outcome::TimedOut,
        Some(Ok(value)) => settle(value, &mut context),
        Some(Err(error)) => Outcome::Thrown(describe_error(&error, &mut context)),
    }
}

fn run_isolated(code: String, limit: Duration) -> Result<Finished> {
    let (sender, receiver) = mpsc::channel();
    let deadline = Instant::now() + limit;
    std::thread::Builder::new()
        .name("kimoyo-js".to_owned())
        .stack_size(STACK_BYTES)
        .spawn(move || {
            let outcome = execute(&code, deadline);
            let console = CONSOLE.with(RefCell::take);
            drop(sender.send(Finished {
                outcome,
                console: console.lines,
                truncated: console.truncated,
            }));
        })
        .map_err(|error| anyhow!("cannot start the JavaScript engine: {error}"))?;
    match receiver.recv_timeout(limit + GRACE) {
        Ok(finished) => Ok(finished),
        Err(mpsc::RecvTimeoutError::Timeout) => Ok(Finished {
            outcome: Outcome::TimedOut,
            console: Vec::new(),
            truncated: false,
        }),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(anyhow!("the JavaScript engine stopped unexpectedly"))
        }
    }
}

fn console_text(console: &[(&'static str, String)], truncated: bool) -> Vec<String> {
    let mut lines: Vec<String> = console
        .iter()
        .map(|(level, text)| match *level {
            "warn" | "error" | "debug" | "info" => format!("[{level}] {text}"),
            _ => text.clone(),
        })
        .collect();
    if truncated {
        lines.push(format!(
            "[console output stopped after {}]",
            output::human_bytes(CONSOLE_MAX as u64)
        ));
    }
    lines
}

fn run(args: &Args) -> Result<Output> {
    let code = args.str("code")?.to_owned();
    let limit = Duration::from_secs_f64(args.f64("timeout")?);
    let finished = run_isolated(code, limit)?;
    let mut lines = console_text(&finished.console, finished.truncated);
    let console: Vec<Value> = finished
        .console
        .iter()
        .map(|(level, text)| json!({ "level": level, "text": text }))
        .collect();
    match finished.outcome {
        Outcome::Value { shown, json, kind } => {
            lines.push(format!("=> {shown}"));
            Ok(Output::with(
                lines.join("\n"),
                json!({
                    "console": console,
                    "result": json,
                    "display": shown,
                    "type": kind,
                    "truncated": finished.truncated,
                }),
            ))
        }
        Outcome::Syntax(message) => Err(invalid(format!("SyntaxError: {message}"))),
        Outcome::Thrown(message) => {
            lines.push(format!("Uncaught {message}"));
            Err(invalid(lines.join("\n")))
        }
        Outcome::TimedOut => {
            lines.push(format!(
                "Stopped: the script ran longer than {}",
                output::elapsed(limit)
            ));
            Err(invalid(lines.join("\n")))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::cli::run_tool;
    use crate::registry::find;

    fn js(args: Value) -> anyhow::Result<crate::output::Output> {
        let found = find("javascript-playground").unwrap();
        run_tool(&found, args.as_object().cloned().unwrap())
    }

    #[test]
    fn captures_console_and_value() {
        let out = js(json!({ "code": "console.log('a', 1, {b: 2}); console.warn('careful'); [1, 2].map(x => x + 1)" })).unwrap();
        assert!(out.text.starts_with("a 1 "), "{}", out.text);
        assert!(out.text.contains("[warn] careful"));
        assert_eq!(out.data["result"], json!([2, 3]));
        assert_eq!(out.data["console"][1]["level"], "warn");
    }

    #[test]
    fn reports_errors_and_stops_runaway_scripts() {
        let thrown = js(json!({ "code": "console.log('before'); null.x" })).unwrap_err();
        assert!(thrown.downcast_ref::<crate::spec::Invalid>().is_some());
        assert!(thrown.to_string().contains("before") && thrown.to_string().contains("TypeError"));
        let syntax = js(json!({ "code": "let = ;" })).unwrap_err();
        assert!(syntax.to_string().contains("SyntaxError"));
        let started = std::time::Instant::now();
        let looping =
            js(json!({ "code": "let i = 0; while (true) { i++; }", "timeout": 0.3 })).unwrap_err();
        assert!(looping.to_string().contains("ran longer than"));
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let recursion = js(json!({ "code": "function f() { return f(); } f()" })).unwrap_err();
        assert!(recursion.downcast_ref::<crate::spec::Invalid>().is_some());
        let rejected = js(json!({ "code": "Promise.reject(new Error('nope'))" })).unwrap_err();
        assert!(rejected.to_string().contains("nope"));
    }

    #[test]
    fn has_no_host_access() {
        let out = js(json!({ "code": "[typeof fetch, typeof require, typeof process, typeof Deno, typeof XMLHttpRequest].join()" })).unwrap();
        assert_eq!(
            out.data["result"],
            "undefined,undefined,undefined,undefined,undefined"
        );
    }
}
