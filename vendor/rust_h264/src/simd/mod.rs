#[cfg(target_arch = "aarch64")]
mod neon;
#[allow(dead_code)]
pub(crate) mod scalar;
#[cfg(target_arch = "x86_64")]
mod x86;

#[cfg(target_arch = "aarch64")]
pub use neon::*;
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub use scalar::*;
#[cfg(target_arch = "x86_64")]
pub use x86::*;
