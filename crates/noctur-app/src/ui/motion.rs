//! 1.5.5's springs for the switch's knob and the sidebar's selection, and whether their Liquid Glass
//! lens is on.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

static LIQUID: AtomicBool = AtomicBool::new(true);
static STILL: AtomicBool = AtomicBool::new(false);

/// Set by the app before each view: whether the lens is drawn (the Liquid Glass setting, on a moving
/// background), and whether the system asks for less motion, which puts every spring at its place.
pub fn set(liquid: bool, still: bool) {
    LIQUID.store(liquid, Ordering::Relaxed);
    STILL.store(still, Ordering::Relaxed);
}

pub fn liquid() -> bool {
    LIQUID.load(Ordering::Relaxed) && !still()
}

pub fn still() -> bool {
    STILL.load(Ordering::Relaxed)
}

thread_local! {
    static PICTURE: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

/// For pictures of the lens: a switch made after this starts at `place` (0 off, 1 on), swollen by
/// `swell`, and a choice's selection halfway on its way from the option above.
pub fn hold_for_picture(at: Option<(f32, f32)>) {
    PICTURE.with(|picture| picture.set(at));
}

pub(super) fn picture() -> Option<(f32, f32)> {
    PICTURE.with(Cell::get)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

impl Spring {
    pub fn at(x: f32) -> Self {
        Spring { x, v: 0.0 }
    }

    /// Moves towards `target` for `dt` seconds; true while it still moves.
    pub fn step(&mut self, target: f32, omega: f32, zeta: f32, dt: f32) -> bool {
        let d = self.x - target;
        if zeta > 0.9995 {
            let b = self.v + omega * d;
            let e = (-omega * dt).exp();
            self.x = target + (d + b * dt) * e;
            self.v = (self.v - omega * b * dt) * e;
        } else {
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            let b = (self.v + zeta * omega * d) / wd;
            let e = (-zeta * omega * dt).exp();
            let (sin, cos) = (wd * dt).sin_cos();
            self.x = target + (d * cos + b * sin) * e;
            self.v = e * (-zeta * omega * (d * cos + b * sin) + wd * (b * cos - d * sin));
        }
        let moving = (self.x - target).abs() > 1e-3 || self.v.abs() > 1e-2;
        if moving {
            crate::frame_log::note_spring();
        } else {
            *self = Spring::at(target);
        }
        moving
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The time since the last frame, in seconds; at most a twentieth, so a pause does not jump.
pub fn since(last: &mut Option<std::time::Instant>, now: std::time::Instant) -> f32 {
    let dt = last.map_or(1.0 / 120.0, |last| now.saturating_duration_since(last).as_secs_f32());
    *last = Some(now);
    dt.min(0.05)
}
