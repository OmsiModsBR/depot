#[cfg(not(target_os = "android"))]
pub(crate) mod client;
pub(crate) mod search;
pub(crate) mod store;
