pub mod hardware;

#[cfg(feature = "test")]
pub mod mock;
#[cfg(any(all(feature = "test", test), feature = "hardware_integration_test"))]
pub mod test;

use std::path::PathBuf;

pub use crate::bridge::utils::UtilitiesError;

pub trait PlatformUtilities {
    async fn storage_path() -> Result<PathBuf, UtilitiesError>;
}
