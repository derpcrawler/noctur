//! The apps behind connections: the bundle a process runs from, its name and its icon.

use std::path::Path;

/// What the Connections page shows for a process, once looked up.
#[derive(Debug, Clone, Default)]
pub struct App {
    pub name: Option<String>,
    pub icon: Option<iced::widget::image::Handle>,
}

/// The bundle a process path runs from, as 1.5 picks it: of the `.app` and `.xpc` folders on the path,
/// the innermost one with an icon of its own, or the outermost. None for a program outside a bundle.
pub fn bundle(process_path: &str) -> Option<String> {
    let parts: Vec<&str> = process_path.split('/').collect();
    let bundles: Vec<String> = (0..parts.len())
        .filter(|&i| parts[i].ends_with(".app") || parts[i].ends_with(".xpc"))
        .map(|i| parts[..=i].join("/"))
        .collect();
    let outermost = bundles.first()?.clone();
    Some(bundles.into_iter().rev().find(|bundle| has_icon(Path::new(bundle))).unwrap_or(outermost))
}

/// A macOS bundle with an .icns file, or an iPhone app on the Mac with an AppIcon picture.
fn has_icon(bundle: &Path) -> bool {
    let named = |folder: &Path, wanted: &dyn Fn(&str) -> bool| {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|entry| wanted(&entry.file_name().to_string_lossy().to_lowercase()))
        })
    };
    if bundle.join("Contents").exists() {
        named(&bundle.join("Contents/Resources"), &|name| name.ends_with(".icns"))
    } else {
        named(bundle, &|name| {
            name.starts_with("appicon") && [".png", ".jpg", ".jpeg"].iter().any(|end| name.ends_with(end))
        })
    }
}

/// Looks up the name and icon of the app behind `process_path`. Slow: run it away from the window.
pub fn look_up(process_path: &str) -> App {
    let Some(bundle) = bundle(process_path) else { return App::default() };
    #[cfg(target_os = "macos")]
    {
        App {
            name: crate::mac::app_name(&bundle),
            // 32 px on the page, twice that for a Retina screen.
            icon: crate::mac::app_icon(&bundle, 64).map(iced::widget::image::Handle::from_bytes),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bundle;
        App::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a helper inside an app taking the app's place, or the reverse: the innermost
    // bundle with an icon wins, and the outermost when none has one.
    #[test]
    fn the_innermost_bundle_with_an_icon_wins() {
        let root = std::env::temp_dir().join(format!("noctur-bundles-{}", std::process::id()));
        let outer = root.join("Big.app");
        let inner = outer.join("Contents/Frameworks/Helper.app");
        std::fs::create_dir_all(outer.join("Contents/Resources")).unwrap();
        std::fs::create_dir_all(inner.join("Contents/Resources")).unwrap();
        std::fs::write(outer.join("Contents/Resources/Big.icns"), b"").unwrap();
        let process = format!("{}/Contents/MacOS/Helper", inner.display());
        assert_eq!(bundle(&process).as_deref(), Some(outer.to_str().unwrap()));
        std::fs::write(inner.join("Contents/Resources/Helper.icns"), b"").unwrap();
        assert_eq!(bundle(&process).as_deref(), Some(inner.to_str().unwrap()));
        assert_eq!(bundle("/usr/bin/curl"), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
