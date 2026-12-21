//! Draws a page into a PNG file, without opening a window:
//! cargo run --release -p noctur-app --example picture -- out.png [state=menu] [light] [lang=ru-RU]
//! [size=800x600] [clock=67.5] [scroll=40] [lens=0.5,1] [pointer=300,200] [pressed] [frames=60] [scale=1.25]
//! lens=PLACE,SWELL holds every switch's knob at PLACE (0 off, 1 on) swollen by SWELL, and the sidebar's
//! selection PLACE options short of the chosen one. scale is pixels per point: 2 unless told.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |key: &str| args.iter().find_map(|arg| arg.strip_prefix(key)?.strip_prefix('='));
    let number = |key: &str, default: f32| value(key).and_then(|text| text.parse().ok()).unwrap_or(default);
    let Some(file) = args.first() else { return eprintln!("the name of a PNG file is missing") };
    let size = value("size").and_then(|size| size.split_once('x'));
    let size = size.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    let (width, height) = size.unwrap_or((1180.0, 760.0));
    let wish = noctur_app::Wish {
        state: value("state").unwrap_or("home"),
        dark: !args.iter().any(|arg| arg == "light"),
        language: value("lang").unwrap_or("en-US"),
        width,
        height,
        clock: number("clock", 150.0),
        scrolled: number("scroll", 0.0),
        pointer: value("pointer")
            .and_then(|at| at.split_once(','))
            .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))),
        pressed: args.iter().any(|arg| arg == "pressed"),
        frames: value("frames").and_then(|n| n.parse().ok()).unwrap_or(60),
        scale: number("scale", 2.0),
        lens: value("lens")
            .and_then(|lens| lens.split_once(','))
            .and_then(|(place, swell)| Some((place.parse().ok()?, swell.parse().ok()?))),
    };
    match noctur_app::draw(&wish) {
        Ok((width, height, pixels)) => {
            let saved = image::save_buffer(file, &pixels, width, height, image::ColorType::Rgba8);
            println!("{file}: {saved:?}");
        }
        Err(e) => eprintln!("{e}"),
    }
}
