//! Chrome: its open tabs through our extension, its history, the packing of the extension.
pub mod bridge;
pub mod history;
pub mod pack;
mod settings;
#[cfg(test)]
mod trial;
