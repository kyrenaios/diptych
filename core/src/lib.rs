//! What Diptych does without a screen. The desktop and the phone share it.

pub mod ask;
pub mod dictionary;
#[cfg(feature = "net")]
pub mod fetch;
#[cfg(feature = "html")]
pub mod html;
pub mod notes;
pub mod packed;
pub mod page;
#[cfg(feature = "net")]
pub mod service;
pub mod spans;
#[cfg(feature = "html")]
pub mod store;
pub mod texts;
