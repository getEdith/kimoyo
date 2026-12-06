use std::collections::BTreeMap;
use std::f64::consts::{E, PI, TAU};

use anyhow::Result;
use serde_json::{Map, json};

use super::{bad, clean, num};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, text};
use crate::{aliases, examples, params};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Expr {
    Num(String),
    Var(String),
    Neg(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Fact(Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(String),
    Ident(String),
    Op(char),
    Open,
    Close,
    Comma,
    Bang,
}

const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "sec", "csc", "cot", "asin", "acos", "atan", "atan2", "sinh", "cosh",
    "tanh", "asinh", "acosh", "atanh", "sqrt", "cbrt", "root", "abs", "exp", "ln", "log", "log2",
    "log10", "floor", "ceil", "round", "trunc", "sign", "min", "max", "hypot", "pow", "ncr", "npr",
    "gcd", "lcm", "mod", "deg", "rad", "fact", "avg",
];

const CONSTANTS: &[(&str, f64)] = &[
    ("pi", PI),
    ("e", E),
    ("tau", TAU),
    ("phi", std::f64::consts::GOLDEN_RATIO),
];

const MAX_DEPTH: usize = 200;

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while let Some(&c) = chars.get(index) {
        if c.is_whitespace() {
            index += 1;
            continue;
        }
        if c.is_ascii_digit()
            || (c == '.' && chars.get(index + 1).is_some_and(char::is_ascii_digit))
        {
            let start = index;
            while chars
                .get(index)
                .is_some_and(|d| d.is_ascii_digit() || *d == '.' || *d == '_')
            {
                index += 1;
            }
            if chars.get(index).is_some_and(|d| *d == 'e' || *d == 'E') {
                let sign = chars.get(index + 1).is_some_and(|d| *d == '+' || *d == '-');
                let digit_at = if sign { index + 2 } else { index + 1 };
                if chars.get(digit_at).is_some_and(char::is_ascii_digit) {
                    index = digit_at;
                    while chars.get(index).is_some_and(char::is_ascii_digit) {
                        index += 1;
                    }
                }
            }
            let raw: String = chars
                .get(start..index)
                .unwrap_or_default()
                .iter()
                .filter(|d| **d != '_')
                .collect();
            if raw.matches('.').count() > 1 {
                return Err(bad(format!("\"{raw}\" is not a valid number")));
            }
            tokens.push(Token::Num(raw));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = index;
            while chars
                .get(index)
                .is_some_and(|d| d.is_alphanumeric() || *d == '_')
            {
                index += 1;
            }
            let word: String = chars.get(start..index).unwrap_or_default().iter().collect();
            let word = if word == "π" { "pi".to_owned() } else { word };
            tokens.push(Token::Ident(word));
            continue;
        }
        let token = match c {
            '+' => Token::Op('+'),
            '-' | '−' => Token::Op('-'),
            '*' | '×' | '·' => {
                if chars.get(index + 1) == Some(&'*') {
                    index += 1;
                    Token::Op('^')
                } else {
                    Token::Op('*')
                }
            }
            '/' | '÷' => Token::Op('/'),
            '%' => Token::Op('%'),
            '^' => Token::Op('^'),
            '(' | '[' => Token::Open,
            ')' | ']' => Token::Close,
            ',' => Token::Comma,
            '!' => Token::Bang,
            '√' => Token::Ident("sqrt".to_owned()),
            'π' => Token::Ident("pi".to_owned()),
            other => {
                return Err(bad(format!(
                    "unexpected character '{other}' in the expression"
                )));
            }
        };
        tokens.push(token);
        index += 1;
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        token
    }

    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(bad("the expression is nested too deeply"));
        }
        Ok(())
    }

    fn expr(&mut self) -> Result<Expr> {
        self.enter()?;
        let mut left = self.term()?;
        while let Some(Token::Op(op @ ('+' | '-'))) = self.peek() {
            let op = if *op == '+' { Op::Add } else { Op::Sub };
            self.pos += 1;
            let right = self.term()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        self.depth -= 1;
        Ok(left)
    }

    fn term(&mut self) -> Result<Expr> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Op('*')) => Op::Mul,
                Some(Token::Op('/')) => Op::Div,
                Some(Token::Op('%')) => Op::Rem,
                Some(Token::Ident(_) | Token::Open) => {
                    let right = self.power()?;
                    left = Expr::Bin(Op::Mul, Box::new(left), Box::new(right));
                    continue;
                }
                _ => break,
            };
            self.pos += 1;
            let right = self.unary()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr> {
        self.enter()?;
        let result = match self.peek() {
            Some(Token::Op('-')) => {
                self.pos += 1;
                Ok(Expr::Neg(Box::new(self.unary()?)))
            }
            Some(Token::Op('+')) => {
                self.pos += 1;
                self.unary()
            }
            _ => self.power(),
        };
        self.depth -= 1;
        result
    }

    fn power(&mut self) -> Result<Expr> {
        let base = self.postfix()?;
        if let Some(Token::Op('^')) = self.peek() {
            self.pos += 1;
            let exponent = self.unary()?;
            return Ok(Expr::Bin(Op::Pow, Box::new(base), Box::new(exponent)));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut value = self.primary()?;
        while let Some(Token::Bang) = self.peek() {
            self.pos += 1;
            value = Expr::Fact(Box::new(value));
        }
        Ok(value)
    }

    fn primary(&mut self) -> Result<Expr> {
        match self.next() {
            Some(Token::Num(raw)) => Ok(Expr::Num(raw)),
            Some(Token::Ident(name)) => {
                let lower = name.to_lowercase();
                if FUNCTIONS.contains(&lower.as_str()) {
                    if let Some(Token::Open) = self.peek() {
                        self.pos += 1;
                        let mut args = Vec::new();
                        if let Some(Token::Close) = self.peek() {
                            self.pos += 1;
                            return Ok(Expr::Call(lower, args));
                        }
                        loop {
                            args.push(self.expr()?);
                            match self.next() {
                                Some(Token::Comma) => {}
                                Some(Token::Close) => break,
                                _ => {
                                    return Err(bad(format!(
                                        "missing ')' after the arguments of {lower}"
                                    )));
                                }
                            }
                        }
                        return Ok(Expr::Call(lower, args));
                    }
                    if matches!(lower.as_str(), "sqrt" | "cbrt") {
                        let arg = self.postfix()?;
                        return Ok(Expr::Call(lower, vec![arg]));
                    }
                    return Err(bad(format!(
                        "{lower} is a function; call it like {lower}(x)"
                    )));
                }
                Ok(Expr::Var(name))
            }
            Some(Token::Open) => {
                let inner = self.expr()?;
                match self.next() {
                    Some(Token::Close) => Ok(inner),
                    _ => Err(bad("missing closing parenthesis")),
                }
            }
            Some(Token::Op(op)) => Err(bad(format!("unexpected operator '{op}'"))),
            Some(Token::Close) => Err(bad("unexpected ')'")),
            Some(Token::Comma) => Err(bad("unexpected ','")),
            Some(Token::Bang) => Err(bad("unexpected '!'")),
            None => Err(bad("the expression ends too early")),
        }
    }
}

pub(super) fn parse(input: &str) -> Result<Expr> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Err(bad("the expression is empty"));
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        depth: 0,
    };
    let expr = parser.expr()?;
    if let Some(token) = parser.peek() {
        let shown = match token {
            Token::Num(raw) => raw.clone(),
            Token::Ident(name) => name.clone(),
            Token::Op(op) => op.to_string(),
            Token::Open => "(".to_owned(),
            Token::Close => ")".to_owned(),
            Token::Comma => ",".to_owned(),
            Token::Bang => "!".to_owned(),
        };
        return Err(bad(format!("unexpected \"{shown}\" in the expression")));
    }
    Ok(expr)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Angle {
    Degrees,
    Radians,
    Gradians,
}

impl Angle {
    fn to_rad(self, x: f64) -> f64 {
        match self {
            Self::Degrees => x.to_radians(),
            Self::Radians => x,
            Self::Gradians => x * PI / 200.0,
        }
    }

    fn rad_to_unit(self, x: f64) -> f64 {
        match self {
            Self::Degrees => x.to_degrees(),
            Self::Radians => x,
            Self::Gradians => x * 200.0 / PI,
        }
    }
}

fn snap_trig(x: f64) -> f64 {
    let rounded = x.round();
    if (x - rounded).abs() < 1e-15 {
        rounded
    } else {
        x
    }
}

fn whole(x: f64, what: &str) -> Result<u64> {
    if x.fract() != 0.0 || !(0.0..=1e15).contains(&x) {
        return Err(bad(format!(
            "{what} needs a whole number from 0 to 1e15, got {}",
            num(x)
        )));
    }
    Ok(x as u64)
}

fn factorial(x: f64) -> Result<f64> {
    if x.fract() != 0.0 || !(0.0..=170.0).contains(&x) {
        return Err(bad(format!(
            "factorial needs a whole number from 0 to 170, got {}; use factorial-calculator for exact large factorials",
            num(x)
        )));
    }
    Ok((1..=(x as u64)).fold(1.0, |acc, n| acc * n as f64))
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

fn combinations(n: f64, k: f64, ordered: bool) -> Result<f64> {
    let n = whole(n, "nCr/nPr")? as f64;
    let k = whole(k, "nCr/nPr")? as f64;
    if k > n {
        return Ok(0.0);
    }
    let mut result = 1.0;
    let take = if ordered { k } else { k.min(n - k) };
    let mut i = 0.0;
    while i < take {
        result *= n - i;
        if !ordered {
            result /= i + 1.0;
        }
        i += 1.0;
    }
    Ok(result.round())
}

struct Eval<'a> {
    angle: Angle,
    vars: &'a BTreeMap<String, f64>,
}

impl Eval<'_> {
    fn eval(&self, expr: &Expr) -> Result<f64> {
        match expr {
            Expr::Num(raw) => raw
                .parse::<f64>()
                .map_err(|_| bad(format!("\"{raw}\" is not a valid number"))),
            Expr::Var(name) => {
                if let Some(value) = self.vars.get(name) {
                    return Ok(*value);
                }
                let lower = name.to_lowercase();
                CONSTANTS
                    .iter()
                    .find(|(key, _)| *key == lower)
                    .map(|(_, value)| *value)
                    .ok_or_else(|| {
                        bad(format!(
                            "unknown name \"{name}\"; constants are pi, e, tau, phi, functions are {}",
                            FUNCTIONS.join(", ")
                        ))
                    })
            }
            Expr::Neg(inner) => Ok(-self.eval(inner)?),
            Expr::Fact(inner) => factorial(self.eval(inner)?),
            Expr::Bin(op, left, right) => {
                let a = self.eval(left)?;
                let b = self.eval(right)?;
                match op {
                    Op::Add => Ok(a + b),
                    Op::Sub => Ok(a - b),
                    Op::Mul => Ok(a * b),
                    Op::Div => {
                        if b == 0.0 {
                            Err(bad("division by zero"))
                        } else {
                            Ok(a / b)
                        }
                    }
                    Op::Rem => {
                        if b == 0.0 {
                            Err(bad("modulo by zero"))
                        } else {
                            Ok(a % b)
                        }
                    }
                    Op::Pow => Ok(a.powf(b)),
                }
            }
            Expr::Call(name, args) => {
                let values = args
                    .iter()
                    .map(|arg| self.eval(arg))
                    .collect::<Result<Vec<f64>>>()?;
                self.call(name, &values)
            }
        }
    }

    fn call(&self, name: &str, values: &[f64]) -> Result<f64> {
        let arity = |count: usize| -> Result<()> {
            if values.len() == count {
                Ok(())
            } else {
                Err(bad(format!(
                    "{name} takes {count} argument{}, got {}",
                    if count == 1 { "" } else { "s" },
                    values.len()
                )))
            }
        };
        let first = values.first().copied().unwrap_or(f64::NAN);
        let second = values.get(1).copied().unwrap_or(f64::NAN);
        let angle = self.angle;
        let value = match name {
            "min" | "max" | "avg" | "gcd" | "lcm" => {
                if values.is_empty() {
                    return Err(bad(format!("{name} needs at least one argument")));
                }
                match name {
                    "min" => values.iter().copied().fold(f64::INFINITY, f64::min),
                    "max" => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    "avg" => values.iter().sum::<f64>() / values.len() as f64,
                    "gcd" => {
                        let mut acc = 0;
                        for value in values {
                            acc = gcd(acc, whole(value.abs(), "gcd")?);
                        }
                        acc as f64
                    }
                    _ => {
                        let mut acc: f64 = 1.0;
                        for value in values {
                            let n = whole(value.abs(), "lcm")?;
                            if n == 0 {
                                return Ok(0.0);
                            }
                            let current = acc as u64;
                            acc = (current / gcd(current, n)) as f64 * n as f64;
                        }
                        acc
                    }
                }
            }
            "log" if values.len() == 2 => {
                if second <= 0.0 || second == 1.0 {
                    return Err(bad("the base of log must be positive and not 1"));
                }
                first.ln() / second.ln()
            }
            "root" => {
                arity(2)?;
                if second == 0.0 {
                    return Err(bad("root degree must not be zero"));
                }
                if first < 0.0 && second.fract() == 0.0 && (second as i64) % 2 != 0 {
                    -(-first).powf(1.0 / second)
                } else {
                    first.powf(1.0 / second)
                }
            }
            "atan2" | "hypot" | "pow" | "ncr" | "npr" | "mod" => {
                arity(2)?;
                match name {
                    "atan2" => angle.rad_to_unit(first.atan2(second)),
                    "hypot" => first.hypot(second),
                    "pow" => first.powf(second),
                    "ncr" => combinations(first, second, false)?,
                    "npr" => combinations(first, second, true)?,
                    _ => {
                        if second == 0.0 {
                            return Err(bad("modulo by zero"));
                        }
                        first - second * (first / second).floor()
                    }
                }
            }
            _ => {
                arity(1)?;
                let x = first;
                match name {
                    "sin" => snap_trig(angle.to_rad(x).sin()),
                    "cos" => snap_trig(angle.to_rad(x).cos()),
                    "tan" => {
                        let cos = snap_trig(angle.to_rad(x).cos());
                        if cos == 0.0 {
                            return Err(bad(format!("tan is undefined at {}", num(x))));
                        }
                        snap_trig(angle.to_rad(x).sin()) / cos
                    }
                    "sec" => 1.0 / snap_trig(angle.to_rad(x).cos()),
                    "csc" => 1.0 / snap_trig(angle.to_rad(x).sin()),
                    "cot" => {
                        let sin = snap_trig(angle.to_rad(x).sin());
                        snap_trig(angle.to_rad(x).cos()) / sin
                    }
                    "asin" => angle.rad_to_unit(x.asin()),
                    "acos" => angle.rad_to_unit(x.acos()),
                    "atan" => angle.rad_to_unit(x.atan()),
                    "sinh" => x.sinh(),
                    "cosh" => x.cosh(),
                    "tanh" => x.tanh(),
                    "asinh" => x.asinh(),
                    "acosh" => x.acosh(),
                    "atanh" => x.atanh(),
                    "sqrt" => {
                        if x < 0.0 {
                            return Err(bad(format!(
                                "square root of a negative number ({}) is not real",
                                num(x)
                            )));
                        }
                        x.sqrt()
                    }
                    "cbrt" => x.cbrt(),
                    "abs" => x.abs(),
                    "exp" => x.exp(),
                    "ln" | "log" | "log10" | "log2" if x <= 0.0 => {
                        return Err(bad(format!(
                            "{name}({}) is undefined: logarithms need a number greater than zero",
                            num(x)
                        )));
                    }
                    "ln" => x.ln(),
                    "log" | "log10" => x.log10(),
                    "log2" => x.log2(),
                    "floor" => x.floor(),
                    "ceil" => x.ceil(),
                    "round" => x.round(),
                    "trunc" => x.trunc(),
                    "sign" => {
                        if x == 0.0 {
                            0.0
                        } else {
                            x.signum()
                        }
                    }
                    "deg" => x.to_degrees(),
                    "rad" => x.to_radians(),
                    "fact" => factorial(x)?,
                    other => return Err(bad(format!("unknown function {other}"))),
                }
            }
        };
        Ok(value)
    }
}

type Evaluation = (f64, Vec<(String, f64)>, BTreeMap<String, f64>);

pub(super) fn evaluate(input: &str, angle: &str) -> Result<Evaluation> {
    let angle = match angle {
        "rad" => Angle::Radians,
        "grad" => Angle::Gradians,
        _ => Angle::Degrees,
    };
    let mut vars: BTreeMap<String, f64> = BTreeMap::new();
    let mut steps = Vec::new();
    let mut last = None;
    for statement in input
        .split([';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (target, body) = match statement.split_once('=') {
            Some((name, body))
                if !name.trim().is_empty()
                    && name.trim().chars().all(|c| c.is_alphanumeric() || c == '_')
                    && name
                        .trim()
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphabetic() || c == '_') =>
            {
                let name = name.trim();
                let lower = name.to_lowercase();
                if FUNCTIONS.contains(&lower.as_str())
                    || CONSTANTS.iter().any(|(key, _)| *key == lower)
                {
                    return Err(bad(format!(
                        "\"{name}\" is a built-in name and cannot be assigned"
                    )));
                }
                (Some(name.to_owned()), body)
            }
            Some(_) => {
                return Err(bad(format!(
                    "\"{statement}\" is not a valid assignment; use name = expression"
                )));
            }
            None => (None, statement),
        };
        let expr = parse(body)?;
        let value = Eval { angle, vars: &vars }.eval(&expr)?;
        if value.is_nan() {
            return Err(bad(format!(
                "\"{}\" is undefined (not a real number)",
                body.trim()
            )));
        }
        if value.is_infinite() {
            return Err(bad(format!("\"{}\" overflows to infinity", body.trim())));
        }
        let _ = vars.insert("ans".to_owned(), value);
        if let Some(name) = &target {
            let _ = vars.insert(name.clone(), value);
        }
        steps.push((statement.to_owned(), value));
        last = Some(value);
    }
    let result = last.ok_or_else(|| bad("the expression is empty"))?;
    let _ = vars.remove("ans");
    Ok((result, steps, vars))
}

pub fn tools() -> Vec<Tool> {
    vec![Tool::new(
        "scientific-calculator",
        Category::Utilities,
        "Evaluate math safely: + - * / % ^ !, parentheses, sin cos tan and inverses, logs, roots, nCr, constants pi e tau phi, degrees or radians, and variables across lines",
        params![
            text("expression", "Expression such as 2^10 + sqrt(16) * sin(30); separate several with ; or new lines and assign with x = ...").len(1, 10_000).pos(),
            choice("angle", "Angle unit for trigonometry", &["deg", "rad", "grad"]).default("deg"),
        ],
        scientific_calculator,
    )
    .examples(examples![
        example("Powers and roots", r##"{"expression":"2^10 + sqrt(16)"}"##).expect("1028"),
        example("Variables across lines", r##"{"expression":"r = 3\npi * r^2"}"##).expect("28.2743338823"),
        example("Radians and combinations", r##"{"expression":"cos(pi) + nCr(10, 3)","angle":"rad"}"##).expect("119"),
    ])
    .aliases(aliases![
        alias("scientific-calculator-pro", "Multi-line calculator with variables, ans and every scientific function"),
        alias("calculator", "Evaluate a math expression"),
        alias("math-evaluator", "Evaluate a math expression safely"),
    ])]
}

fn scientific_calculator(args: &Args) -> Result<Output> {
    let input = args.str("expression")?;
    let angle = args.str("angle")?;
    let (result, steps, vars) = evaluate(input, angle)?;
    let text = if steps.len() == 1 {
        num(result)
    } else {
        steps
            .iter()
            .map(|(statement, value)| format!("{statement}  =>  {}", num(*value)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut variables = Map::new();
    for (name, value) in &vars {
        drop(variables.insert(name.clone(), clean(*value)));
    }
    Ok(Output::with(
        text,
        json!({
            "expression": input,
            "angle": angle,
            "result": clean(result),
            "formatted": num(result),
            "steps": steps.iter().map(|(statement, value)| json!({ "input": statement, "value": clean(*value) })).collect::<Vec<_>>(),
            "variables": variables,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::calc::testing::run_in;

    fn run(name: &str, args: serde_json::Value) -> anyhow::Result<Output> {
        run_in(&tools(), name, args)
    }

    fn calc(expression: &str, angle: &str) -> f64 {
        evaluate(expression, angle).unwrap().0
    }

    #[test]
    fn respects_precedence() {
        assert_eq!(calc("2 + 3 * 4", "deg"), 14.0);
        assert_eq!(calc("-2^2", "deg"), -4.0);
        assert_eq!(calc("2^3^2", "deg"), 512.0);
        assert_eq!(calc("2^-1", "deg"), 0.5);
        assert_eq!(calc("(1 + 2)(3 + 4)", "deg"), 21.0);
        assert_eq!(calc("2pi", "deg"), 2.0 * PI);
        assert_eq!(calc("5!", "deg"), 120.0);
        assert_eq!(calc("10 % 3", "deg"), 1.0);
        assert_eq!(calc("1.5e3 + 1", "deg"), 1501.0);
        assert_eq!(calc("√16 + 2**3", "deg"), 12.0);
        assert_eq!(calc("ncr(5, 2) + npr(5, 2)", "deg"), 30.0);
    }

    #[test]
    fn handles_angles_and_functions() {
        assert!((calc("sin(30)", "deg") - 0.5).abs() < 1e-15);
        assert_eq!(calc("cos(90)", "deg"), 0.0);
        assert!((calc("sin(pi/2)", "rad") - 1.0).abs() < 1e-15);
        assert!((calc("asin(1)", "deg") - 90.0).abs() < 1e-12);
        assert!((calc("log(8, 2)", "deg") - 3.0).abs() < 1e-12);
        assert!((calc("ln(e)", "deg") - 1.0).abs() < 1e-15);
        assert_eq!(calc("log(1000)", "deg"), 3.0);
        assert_eq!(calc("root(-27, 3)", "deg"), -3.0);
        assert_eq!(calc("gcd(12, 18) + lcm(4, 6)", "deg"), 18.0);
    }

    #[test]
    fn supports_variables() {
        assert_eq!(calc("r = 2; area = pi * r^2; area / pi", "deg"), 4.0);
        assert_eq!(calc("3 + 4\nans * 2", "deg"), 14.0);
    }

    #[test]
    fn rejects_bad_input() {
        for bad_input in [
            "1 / 0", "2 +", "sqrt(-1)", "foo + 1", "(1 + 2", "171!", "sin", "1..2", "pi = 3",
            "tan(90)",
        ] {
            assert!(
                evaluate(bad_input, "deg").is_err(),
                "{bad_input} should fail"
            );
        }
        let tools = tools();
        let out = run_in(
            &tools,
            "scientific-calculator",
            json!({ "expression": "x = 3; x^2 + 1" }),
        )
        .unwrap();
        assert_eq!(out.data["result"], json!(10.0));
        assert_eq!(out.data["variables"]["x"], json!(3.0));
    }

    #[test]
    fn exact_results_and_domain_errors() {
        for (expression, expected) in [
            ("2^3^2", 512.0),
            ("-2^2", -4.0),
            ("10 % 3", 1.0),
            ("2(3)", 6.0),
            ("0.1 + 0.2", 0.3),
            ("sin(180) + cos(90)", 0.0),
            ("acos(0.5)", 60.0),
            ("abs(-3) + floor(2.7) + ceil(2.1) + round(2.5)", 11.0),
            ("min(3, 1, 2) + max(1, 5)", 6.0),
            ("hypot(3, 4)", 5.0),
            ("ln(e^2)", 2.0),
            ("tau / pi", 2.0),
            ("phi^2 - phi", 1.0),
        ] {
            let out = run("scientific-calculator", json!({ "expression": expression })).unwrap();
            let value = out.data["result"].as_f64().unwrap();
            assert!((value - expected).abs() < 1e-9, "{expression} = {value}");
        }
        let out = run(
            "scientific-calculator",
            json!({ "expression": "sin(100)", "angle": "grad" }),
        )
        .unwrap();
        assert_eq!(out.text, "1");
        for bad in [
            "sqrt(-1)",
            "log(0)",
            "ln(-1)",
            "log2(0)",
            "asin(2)",
            "tan(90)",
            "1e308 * 10",
            "171!",
            "1 +* 2",
            "pi = 3",
            "1/0",
        ] {
            assert!(
                crate::tools::calc::testing::is_invalid(run(
                    "scientific-calculator",
                    json!({ "expression": bad })
                )),
                "{bad}"
            );
        }
        let error = run("scientific-calculator", json!({ "expression": "log(0)" }))
            .unwrap_err()
            .to_string();
        assert!(error.contains("greater than zero"), "{error}");
        let deep = format!("{}1{}", "(".repeat(300), ")".repeat(300));
        assert!(run("scientific-calculator", json!({ "expression": deep })).is_err());
        let fine = format!("{}1{}", "(".repeat(20), ")".repeat(20));
        assert_eq!(
            run("scientific-calculator", json!({ "expression": fine }))
                .unwrap()
                .text,
            "1"
        );
    }
}
