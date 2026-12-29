mod entry;
mod fetch;
mod pick;
mod swap;
#[cfg(test)]
mod tests;

pub use entry::note;
pub use fetch::{Count, fetch, look};
pub use pick::{Channel, Offer};
pub use semver::Version;
pub use swap::{beside, swap, sweep};

pub const HOME: &str = "https://api.github.com/repos/Henny263462/vibeview";
pub const FILE: &str = "VibeView.exe";
