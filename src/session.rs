use std::collections::VecDeque;
use std::io::{self, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use anyhow::{Context as _, Result, anyhow};
use clap::Command;
use serde_json::{Map, Value, json};

use crate::host::failure;
use crate::progress::{self, Notify, Reporter};
use crate::registry;
use crate::spec;

pub const NAME: &str = "session";

pub fn command() -> Command {
    Command::new(NAME).about(
        "Keep one process open and run tools sent as JSON lines on standard input, answering each with id-tagged JSON lines",
    )
}

struct Request {
    id: Value,
    tool: String,
    args: Map<String, Value>,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Request>,
    current: Option<(Value, Arc<AtomicBool>)>,
    closed: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
    out: Mutex<Box<dyn io::Write + Send>>,
}

impl Shared {
    fn send(&self, id: &Value, mut event: Value) {
        event["id"] = id.clone();
        let mut line = event.to_string();
        line.push('\n');
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        drop(out.write_all(line.as_bytes()).and_then(|()| out.flush()));
    }

    fn queue(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn cancelled(shared: &Shared, id: &Value) {
    shared.send(
        id,
        json!({ "event": "error", "kind": "cancelled", "message": "cancelled" }),
    );
}

fn accept(shared: &Shared, line: &str) {
    let parsed: Result<Map<String, Value>> = match serde_json::from_str(line) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(spec::invalid("each request must be a JSON object")),
        Err(error) => Err(spec::invalid(format!(
            "the request is not valid JSON: {error}"
        ))),
    };
    let mut map = match parsed {
        Ok(map) => map,
        Err(error) => {
            shared.send(&Value::Null, failure(&error));
            return;
        }
    };
    let id = map.remove("id").unwrap_or(Value::Null);
    if let Some(target) = map.remove("cancel") {
        let mut queue = shared.queue();
        if let Some((current, flag)) = &queue.current
            && *current == target
        {
            flag.store(true, Ordering::Relaxed);
            return;
        }
        let before = queue.waiting.len();
        queue.waiting.retain(|request| request.id != target);
        let dropped = before != queue.waiting.len();
        drop(queue);
        if dropped {
            cancelled(shared, &target);
        }
        return;
    }
    let Some(Value::String(tool)) = map.remove("tool") else {
        shared.send(
            &id,
            failure(&spec::invalid("the request needs a `tool` name")),
        );
        return;
    };
    let args = match map.remove("args") {
        Some(Value::Object(args)) => args,
        None | Some(Value::Null) => Map::new(),
        Some(_) => {
            shared.send(&id, failure(&spec::invalid("`args` must be a JSON object")));
            return;
        }
    };
    shared.queue().waiting.push_back(Request { id, tool, args });
    shared.ready.notify_one();
}

fn perform(shared: &Arc<Shared>, request: Request, cancel: Arc<AtomicBool>) {
    let id = request.id;
    let Some(found) = registry::find(&request.tool).filter(|found| found.tool.for_agents()) else {
        shared.send(
            &id,
            failure(&spec::invalid(format!("no tool called `{}`", request.tool))),
        );
        return;
    };
    shared.send(&id, json!({ "event": "started", "tool": found.tool.name }));
    let sink = Arc::clone(shared);
    let tagged = id.clone();
    let notify: Notify = Arc::new(move |done, total, message| {
        sink.send(
            &tagged,
            json!({ "event": "progress", "done": done, "total": total, "message": message }),
        );
    });
    let reporter = Reporter::new(Arc::clone(&cancel), Some(notify));
    let args = request.args;
    let result = thread::Builder::new()
        .name("kimoyo-session-tool".to_owned())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || progress::scope(reporter, || crate::cli::run_tool(&found, args)))
        .context("failed to start the tool")
        .and_then(|worker| {
            worker
                .join()
                .map_err(|_| anyhow!("the tool stopped unexpectedly"))
        });
    let result = match result {
        Ok(Ok(_)) if cancel.load(Ordering::Relaxed) => Err(anyhow::Error::new(progress::Cancelled)),
        Ok(other) => other,
        Err(error) => Err(error),
    };
    match result {
        Ok(output) => {
            let files: Vec<String> = output
                .files
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            shared.send(
                &id,
                json!({ "event": "result", "text": output.text, "data": output.data, "files": files }),
            );
        }
        Err(error) => shared.send(&id, failure(&error)),
    }
}

fn work(shared: &Arc<Shared>) {
    loop {
        let (request, cancel) = {
            let mut queue = shared.queue();
            loop {
                if let Some(request) = queue.waiting.pop_front() {
                    let cancel = Arc::new(AtomicBool::new(false));
                    queue.current = Some((request.id.clone(), Arc::clone(&cancel)));
                    break (request, cancel);
                }
                if queue.closed {
                    return;
                }
                queue = shared
                    .ready
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        perform(shared, request, cancel);
        shared.queue().current = None;
    }
}

pub fn serve(input: impl io::BufRead, output: Box<dyn io::Write + Send>) -> Result<()> {
    let shared = Arc::new(Shared {
        queue: Mutex::new(Queue::default()),
        ready: Condvar::new(),
        out: Mutex::new(output),
    });
    let worker = {
        let shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("kimoyo-session".to_owned())
            .spawn(move || work(&shared))
            .context("failed to start the session")?
    };
    for line in input.lines() {
        let line = line.context("failed to read a request")?;
        if !line.trim().is_empty() {
            accept(&shared, &line);
        }
    }
    shared.queue().closed = true;
    shared.ready.notify_all();
    worker
        .join()
        .map_err(|_| anyhow!("the session stopped unexpectedly"))
}

pub fn run() -> Result<()> {
    serve(io::stdin().lock(), Box::new(io::stdout()))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};

    use super::serve;

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn session(requests: &[Value]) -> Vec<Value> {
        let input = requests
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let capture = Capture::default();
        serve(input.as_bytes(), Box::new(capture.clone())).unwrap();
        let bytes = capture.0.lock().unwrap().clone();
        String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn last(events: &[Value], id: i64) -> Value {
        events
            .iter()
            .rev()
            .find(|event| event["id"] == json!(id))
            .cloned()
            .unwrap()
    }

    #[test]
    fn answers_each_request_in_order_with_its_id() {
        let events = session(&[
            json!({ "id": 1, "tool": "uuid", "args": { "count": 2 } }),
            json!({ "id": 2, "tool": "no-such-tool" }),
            json!({ "id": 3, "tool": "uuid", "args": { "count": "many" } }),
            json!({ "id": 4, "tool": "uuid" }),
        ]);
        assert_eq!(last(&events, 1)["event"], "result");
        assert_eq!(last(&events, 2)["kind"], "invalid");
        assert_eq!(last(&events, 3)["kind"], "invalid");
        assert_eq!(last(&events, 4)["event"], "result");
        let order: Vec<i64> = events
            .iter()
            .filter(|event| event["event"] == "result" || event["event"] == "error")
            .map(|event| event["id"].as_i64().unwrap())
            .collect();
        assert_eq!(order, [1, 2, 3, 4]);
    }

    #[test]
    fn reports_broken_requests_without_stopping() {
        let input = "not json\n{\"id\":5}\n{\"id\":6,\"tool\":\"uuid\",\"args\":[1]}\n{\"id\":7,\"tool\":\"uuid\"}\n";
        let capture = Capture::default();
        serve(input.as_bytes(), Box::new(capture.clone())).unwrap();
        let text = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
        let events: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(events[0]["id"], Value::Null);
        assert_eq!(events[0]["kind"], "invalid");
        assert_eq!(last(&events, 5)["kind"], "invalid");
        assert_eq!(last(&events, 6)["kind"], "invalid");
        assert_eq!(last(&events, 7)["event"], "result");
    }

    #[test]
    fn errors_carry_the_result_of_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let broken = ["one.pdf", "two.pdf"].map(|name| dir.path().join(name));
        for path in &broken {
            std::fs::write(path, "not a PDF").unwrap();
        }
        let events = session(&[json!({
            "id": 1,
            "tool": "pdf-redact",
            "args": { "input": broken, "terms": ["secret"] },
        })]);
        let error = last(&events, 1);
        assert_eq!(error["event"], "error");
        assert_eq!(
            error["results"].as_array().map(Vec::len),
            Some(2),
            "{error}"
        );
    }

    #[test]
    fn a_cancel_drops_a_waiting_request_or_flags_the_running_one() {
        let capture = Capture::default();
        let shared = super::Shared {
            queue: Mutex::new(super::Queue::default()),
            ready: std::sync::Condvar::new(),
            out: Mutex::new(Box::new(capture.clone())),
        };
        let running = Arc::new(std::sync::atomic::AtomicBool::new(false));
        shared.queue().current = Some((json!(1), Arc::clone(&running)));
        for id in 2..5 {
            super::accept(&shared, &json!({ "id": id, "tool": "uuid" }).to_string());
        }
        super::accept(&shared, r#"{"cancel":3}"#);
        super::accept(&shared, r#"{"cancel":1}"#);
        super::accept(&shared, r#"{"cancel":99}"#);
        let waiting: Vec<Value> = shared
            .queue()
            .waiting
            .iter()
            .map(|r| r.id.clone())
            .collect();
        assert_eq!(waiting, [json!(2), json!(4)]);
        assert!(running.load(std::sync::atomic::Ordering::Relaxed));
        let text = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
        let events: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            events,
            [json!({ "event": "error", "kind": "cancelled", "message": "cancelled", "id": 3 })]
        );
    }
}
