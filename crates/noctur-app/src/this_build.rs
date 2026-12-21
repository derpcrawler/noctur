//! Which build this is. Without the cargo feature `release` it is the development build
//! (`development.rs`), which cannot reach an installed Noctur's data or change the computer's network. The
//! packaging scripts turn the feature on for the packaged app (`release.rs`).

#[cfg(all(windows, not(feature = "release")))]
pub use crate::development::APP_ID;
#[cfg(not(feature = "release"))]
pub use crate::development::{link, options, prepare};
#[cfg(all(windows, feature = "release"))]
pub use crate::release::APP_ID;
#[cfg(feature = "release")]
pub use crate::release::{link, options, prepare};

/// The build's number and commit, which `scripts/package-mac.sh` and the Windows packaging pass in.
pub const BUILD: Option<&str> = option_env!("NOCTUR_BUILD");

/// The development build, which says so in the window and keeps the TUN off.
pub const DEVELOPMENT: bool = cfg!(not(feature = "release"));

#[cfg(all(test, not(feature = "release")))]
mod tests {
    // Guards against a build without the feature that works on the installed Noctur's data folder or runs
    // the commands that change the computer's network.
    #[test]
    fn a_build_without_the_release_feature_keeps_to_its_own_places() {
        let options = super::options();
        assert_eq!(options.locations.name, "noctur-dev");
        if std::env::var_os("NOCTUR_DATA").is_none() {
            assert!(options.locations.data.ends_with("noctur-dev"), "{:?}", options.locations.data);
        }
        assert!(!options.runner.allows("a test"));
    }
}
