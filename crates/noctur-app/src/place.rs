//! Where the window was, for the next time. The file and its format are those of 1.5
//! (`window-state.json`), so the window stays where it is when one version replaces the other.

use std::path::Path;

use iced::{Point, Size};
use serde_json::{Value, json};

pub const SMALLEST: Size = Size::new(800.0, 600.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub size: Size,
    /// The top left corner, counted from the main screen's.
    pub corner: Option<Point>,
    /// Windows: the scaling of the window's screen, which `corner` was divided by. Screens differ in it, so
    /// the corner alone does not say where the window was. None in a file of 1.5.
    pub scale: Option<f32>,
}

/// Whether enough of the window's top edge is on the screen to move it by.
fn reachable(corner: Point, size: Size, scale: f32, screen: &iced::Rectangle) -> bool {
    let grip = iced::Rectangle::new(corner, Size::new(size.width * scale, 30.0 * scale));
    screen.intersection(&grip).is_some_and(|part| part.width >= 100.0 * scale && part.height >= 15.0 * scale)
}

pub fn read(file: &Path) -> Option<Place> {
    let state: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    let number = |key: &str| state.get(key)?.as_f64().map(|n| n as f32);
    let size = Size::new(number("width")?.max(SMALLEST.width), number("height")?.max(SMALLEST.height));
    let corner = number("x").zip(number("y")).map(|(x, y)| Point::new(x, y));
    Some(Place { size, corner, scale: number("scale").filter(|scale| *scale > 0.0) })
}

/// What else stands in the file stays.
pub fn write(file: &Path, place: Place) -> std::io::Result<()> {
    let old = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok());
    let mut state = old.filter(Value::is_object).unwrap_or_else(|| json!({}));
    state["width"] = json!(place.size.width.round() as i64);
    state["height"] = json!(place.size.height.round() as i64);
    if let Some(corner) = place.corner {
        state["x"] = json!(corner.x.round() as i64);
        state["y"] = json!(corner.y.round() as i64);
    }
    if let Some(scale) = place.scale {
        state["scale"] = json!(scale);
    }
    std::fs::write(file, state.to_string())
}

impl Place {
    /// Without the corner when the window's top edge would be on none of these screens, as after a monitor
    /// was taken away: the window could not be reached there.
    #[cfg(any(not(windows), test))]
    pub fn on(self, screens: &[iced::Rectangle]) -> Self {
        let on_one = |corner: &Point| screens.iter().any(|screen| reachable(*corner, self.size, 1.0, screen));
        Place { corner: self.corner.filter(on_one), ..self }
    }

    /// Windows: the corner in pixels, on screens given in pixels with their scaling, the main one first. None
    /// as in `on`. A corner without its scaling is taken for the first screen it lies on.
    #[cfg(any(windows, test))]
    pub fn pixels(self, screens: &[(iced::Rectangle, f32)]) -> Option<Point> {
        let corner = self.corner?;
        let at = |scale: f32| Point::new((corner.x * scale).round(), (corner.y * scale).round());
        if let Some(scale) = self.scale {
            let there = screens.iter().any(|(screen, _)| reachable(at(scale), self.size, scale, screen));
            return there.then(|| at(scale));
        }
        let found = screens.iter().find(|(screen, scale)| reachable(at(*scale), self.size, *scale, screen));
        found.map(|(_, scale)| at(*scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against a window opened on a monitor that is gone, and against a file of 1.5 that loses what
    // only 1.5 reads.
    #[test]
    fn a_window_comes_back_where_it_can_be_reached() {
        let folder = std::env::temp_dir().join(format!("noctur-place-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("window-state.json");
        std::fs::write(&file, r#"{"width":1165,"height":300,"x":1700,"y":99,"isMaximized":false}"#).unwrap();
        let place = read(&file).unwrap();
        let corner = Some(Point::new(1700.0, 99.0));
        assert_eq!(place, Place { size: Size::new(1165.0, 600.0), corner, scale: None });
        let laptop = iced::Rectangle::new(Point::ORIGIN, Size::new(1512.0, 982.0));
        let monitor = iced::Rectangle::new(Point::new(1512.0, 0.0), Size::new(2560.0, 1440.0));
        assert_eq!(place.on(&[laptop]).corner, None);
        assert_eq!(place.on(&[laptop, monitor]), place);
        write(&file, Place { corner: Some(Point::new(10.0, 20.0)), ..place }).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(text.contains("\"isMaximized\":false") && text.contains("\"x\":10"), "{text}");
    }
    // Guards against a window that opens in the middle, or away from where it was, because its screen has another
    // scaling than the main one, and against one opened on a screen that is gone.
    #[test]
    fn a_window_comes_back_on_a_screen_of_another_scaling() {
        let screen = |x, y, width, height| iced::Rectangle::new(Point::new(x, y), Size::new(width, height));
        let main = (screen(0.0, 0.0, 3840.0, 2160.0), 1.25);
        let left = (screen(-1440.0, -200.0, 1440.0, 2560.0), 1.0);
        let size = Size::new(1120.0, 800.0);
        let place = |x, y, scale| Place { size, corner: Some(Point::new(x, y)), scale };
        assert_eq!(place(-1420.0, 300.0, Some(1.0)).pixels(&[main, left]), Some(Point::new(-1420.0, 300.0)));
        assert_eq!(place(929.0, 468.0, Some(1.25)).pixels(&[main, left]), Some(Point::new(1161.0, 585.0)));
        assert_eq!(place(-1420.0, 300.0, Some(1.0)).pixels(&[main]), None);
        // 1.5's file.
        assert_eq!(place(-1420.0, 300.0, None).pixels(&[main, left]), Some(Point::new(-1420.0, 300.0)));
        assert_eq!(place(929.0, 468.0, None).pixels(&[main, left]), Some(Point::new(1161.0, 585.0)));
    }
}
