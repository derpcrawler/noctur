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
    let reader = || ::image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok();
    let (width, height) = reader()?.into_dimensions().ok()?;
    if width.max(height) > WIDEST {
        return None;
    }
    let picture = reader()?.decode().ok()?;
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

/// Pixels a side. A picture is unpacked whole before it is made small, and a small file can hold a huge one.
const WIDEST: u32 = 2048;

fn is_svg(bytes: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    let start = start.trim_start_matches('\u{feff}').trim_start();
    start.starts_with("<svg") || (start.starts_with("<?xml") && start.contains("<svg"))
}

/// The ways to ask for a profile's pictures, in order: Noctur's proxy port, or None for directly. A picture's
/// server may be blocked without the proxy, or answer only without it. For a profile that is updated through
/// the proxy the direct way is left out: the server that names the picture would learn the user's address by
/// refusing the first request.
pub fn ways(proxy_port: Option<u16>, only_by_proxy: bool) -> Vec<Option<u16>> {
    let direct = (!only_by_proxy).then_some(None);
    proxy_port.map(Some).into_iter().chain(direct).collect()
}

/// Gets the picture of a link: an address, the picture itself as a data link, or an SVG as text. One from
/// the internet is kept in `folder`, so it is there at the next start, also without a connection.
pub async fn load(link: String, size: u32, folder: PathBuf, ways: &[Option<u16>]) -> Option<Picture> {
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
    let mut bytes = None;
    for proxy_port in ways {
        bytes = download(&link, *proxy_port).await;
        if bytes.is_some() {
            break;
        }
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
    noctur_core::profile::capped(answer.error_for_status().ok()?, LARGEST).await.ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a small file that takes hundreds of megabytes: a picture is unpacked whole.
    #[test]
    fn a_huge_picture_in_a_small_file_is_not_unpacked() {
        let png = |side: u32| {
            let mut file = std::io::Cursor::new(Vec::new());
            let picture = ::image::GrayImage::new(side, side);
            picture.write_to(&mut file, ::image::ImageFormat::Png).unwrap();
            file.into_inner()
        };
        assert!(prepare(&png(64), 48).is_some());
        assert!(prepare(&png(WIDEST + 1), 48).is_none());
    }

    // Guards against a server that learns the user's address by refusing the request for a picture that
    // came through the proxy; and against the pictures of other profiles staying away with it.
    #[test]
    fn a_picture_refused_through_the_proxy_is_not_asked_for_directly() {
        use std::io::{Read as _, Write as _};
        // Answers every request with a picture, and tells of it.
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let (tell, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for connection in server.incoming() {
                let mut connection = connection.unwrap();
                let _ = connection.read(&mut [0; 4096]);
                let _ = connection.write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\nconnection: close\r\n\r\n<svg></svg>",
                );
                let _ = tell.send(());
            }
        });
        // A port nothing listens on: the proxy that fails.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let folder = std::env::temp_dir().join(format!("noctur-pictures-{}", std::process::id()));
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let load = |name: &str, only_by_proxy: bool| {
            let link = format!("http://{address}/{name}");
            runtime.block_on(load(link, 48, folder.clone(), &ways(Some(closed), only_by_proxy)))
        };
        assert!(load("a", true).is_none());
        assert!(asked.try_recv().is_err());
        assert!(load("b", false).is_some());
        assert!(asked.recv().is_ok());
        let _ = std::fs::remove_dir_all(folder);
    }
}
