//! Pictures: the ones built into the program, and the icons and logos a subscription links to.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use base64::Engine as _;
use iced::widget::{image, svg};

static BUILT_IN: LazyLock<[image::Handle; 4]> = LazyLock::new(|| {
    [
        decoded(include_bytes!("../assets/images/mark-light.png")),
        decoded(include_bytes!("../assets/images/mark-dark.png")),
        decoded(include_bytes!("../assets/images/plan-moon-light.png")),
        decoded(include_bytes!("../assets/images/plan-moon-dark.png")),
    ]
});

/// The eclipse at the top of the sidebar.
pub fn mark(dark: bool) -> image::Handle {
    BUILT_IN[usize::from(dark)].clone()
}

/// The logo of a plan whose provider sends none.
pub fn moon(dark: bool) -> image::Handle {
    BUILT_IN[2 + usize::from(dark)].clone()
}

fn decoded(bytes: &[u8]) -> image::Handle {
    let picture = ::image::load_from_memory(bytes).map(|picture| picture.to_rgba8()).unwrap_or_default();
    image::Handle::from_rgba(picture.width(), picture.height(), picture.into_raw())
}

#[derive(Debug, Clone)]
pub enum Picture {
    Raster(image::Handle),
    Vector(svg::Handle),
}

/// Twice the size the pictures are shown at, for a screen with two pixels per point. iced makes a picture
/// smaller by leaving out pixels, so it gets one of the right size.
pub const ICON: u32 = 48;
pub const LOGO: u32 = 80;

/// A picture from its file's content, cut to a square with round corners. None when it is no picture.
fn prepare(bytes: &[u8], size: u32) -> Option<Picture> {
    if is_svg(bytes) {
        return Some(Picture::Vector(svg::Handle::from_memory(bytes.to_vec())));
    }
    let picture = ::image::load_from_memory(bytes).ok()?;
    let mut picture =
        picture.resize_to_fill(size, size, ::image::imageops::FilterType::CatmullRom).into_rgba8();
    // A quarter of the shown size, as the corners of the interface's small tiles.
    let radius = size as f32 / 4.0;
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let outside = |at: u32| {
            let at = at as f32 + 0.5;
            (radius - at).max(at - (size as f32 - radius)).max(0.0)
        };
        let cover = (radius + 0.5 - outside(x).hypot(outside(y))).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * cover).round() as u8;
    }
    Some(Picture::Raster(image::Handle::from_rgba(size, size, picture.into_raw())))
}

fn is_svg(bytes: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    let start = start.trim_start_matches('\u{feff}').trim_start();
    start.starts_with("<svg") || (start.starts_with("<?xml") && start.contains("<svg"))
}

/// Gets the picture of a link: an address, the picture itself as a data link, or an SVG as text. One from
/// the internet is kept in `folder`, so it is there at the next start, also without a connection.
pub async fn load(link: String, size: u32, folder: PathBuf, proxy_port: Option<u16>) -> Option<Picture> {
    if link.trim_start().starts_with("<svg") {
        return prepare(link.trim_start().as_bytes(), size);
    }
    if link.starts_with("data:") {
        return prepare(&data_link(&link)?, size);
    }
    if !noctur_core::profile::is_web_link(&link) {
        return None;
    }
    let file = folder.join(file_name(&link));
    if let Ok(bytes) = tokio::fs::read(&file).await {
        return prepare(&bytes, size);
    }
    let mut bytes = download(&link, proxy_port).await;
    if bytes.is_none() && proxy_port.is_some() {
        bytes = download(&link, None).await;
    }
    let bytes = bytes?;
    let picture = prepare(&bytes, size)?;
    // Without the copy the picture is fetched again at the next start.
    let _ = keep(&folder, &file, &bytes).await;
    Some(picture)
}

async fn keep(folder: &Path, file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    tokio::fs::create_dir_all(folder).await?;
    tokio::fs::write(file, bytes).await
}

const LARGEST: usize = 4 * 1024 * 1024;

async fn download(link: &str, proxy_port: Option<u16>) -> Option<Vec<u8>> {
    let answer = noctur_core::http::client(proxy_port).ok()?.get(link).send().await.ok()?;
    let answer = answer.error_for_status().ok()?;
    if answer.content_length().is_some_and(|length| length > LARGEST as u64) {
        return None;
    }
    let bytes = answer.bytes().await.ok()?;
    (bytes.len() <= LARGEST).then(|| bytes.to_vec())
}

/// A name for the kept copy that is the same at every start (FNV-1a).
fn file_name(link: &str) -> String {
    let hash = link.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

fn data_link(link: &str) -> Option<Vec<u8>> {
    let (kind, data) = link.strip_prefix("data:")?.split_once(',')?;
    if kind.ends_with(";base64") {
        base64::engine::general_purpose::STANDARD.decode(data.trim()).ok()
    } else {
        Some(percent_encoding::percent_decode_str(data).collect())
    }
}
