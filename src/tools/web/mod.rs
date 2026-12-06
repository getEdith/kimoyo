use crate::registry::Tool;
use crate::spec::Invalid;

mod bundle;
mod http;
mod latex;

pub fn tools() -> Vec<Tool> {
    vec![http::tool(), latex::tool(), bundle::tool()]
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}
