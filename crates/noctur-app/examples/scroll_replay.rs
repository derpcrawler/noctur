//! Scrolls Settings without a window, frame by frame at 120 frames a second, with a trackpad swipe whose
//! events come out of step with the frames, and prints how far the list moved in each frame with the wheel
//! paced and without:
//! cargo run --release -p noctur-app --example scroll_replay
//!
//! The swipe is one measured in a real window with the frame log: the points each frame's events asked
//! for, some frames none.

const SWIPE: [f32; 21] = [
    2.0, 10.0, 32.0, 0.0, 26.0, 0.0, 126.0, 106.0, 18.0, 52.0, 0.0, 70.0, 152.0, 0.0, 88.0, 176.0, 0.0, 90.0,
    88.0, 258.0, 0.0,
];

fn main() {
    let frames: Vec<Vec<f32>> =
        SWIPE.iter().map(|&down| if down > 0.0 { vec![down] } else { vec![] }).collect();
    for (name, paced) in [("without pacing", false), ("paced", true)] {
        match noctur_app::scroll_replay("settings", noctur_app::SETTINGS_LIST, &frames, paced) {
            Ok(moved) => {
                let still = moved.iter().filter(|&&step| step == 0.0).count();
                let shown: Vec<String> = moved.iter().map(|step| format!("{step:.0}")).collect();
                println!(
                    "{name:>15}: {} ({still} frames still, {:.0} points in all)",
                    shown.join(" "),
                    moved.iter().sum::<f32>()
                );
            }
            Err(e) => return eprintln!("{e}"),
        }
    }
}
