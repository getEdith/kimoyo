use crate::registry::Tool;

pub mod certs;
pub mod hashes;
mod keys;
mod passwords;
mod random;
mod secrets;
mod strength;
mod totp;
pub mod vault;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(random::tools());
    tools.extend(hashes::tools());
    tools.extend(vault::tools());
    tools.extend(totp::tools());
    tools.extend(keys::tools());
    tools.extend(passwords::tools());
    tools.extend(certs::tools());
    tools.extend(strength::tools());
    tools.extend(secrets::tools());
    tools
}

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(crate::spec::Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn random_bytes(len: usize) -> anyhow::Result<Vec<u8>> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("the system random generator failed: {error}"))?;
    Ok(bytes)
}
