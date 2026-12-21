//! The development build's frame log, to find what makes a frame late in a real window. Built only with
//! the `frame-log` feature, which `scripts/dev-app.sh` turns on; without it every function here does
//! nothing and the compiler drops the calls.
//!
//! `logs/frames.log` in the data folder, started anew at each launch: a line per frame, a summary every
//! five seconds. The times are the processor's: how long our code and wgpu's calls took on this thread.
//! The graphics processor's own work shows only as `wait`, the time spent waiting for the next surface
//! texture, and in the interval between frames.

#[cfg(feature = "frame-log")]
pub use enabled::*;

#[cfg(not(feature = "frame-log"))]
pub use disabled::*;

/// What a timed part of a frame is.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    /// The app's update, for all messages before the frame.
    Update,
    /// The app's view, the page built again.
    View,
    /// The glass shapes' preparation: their values written for the graphics processor.
    Glass,
    /// The frosted band's and the dialogs' blur: preparation and its passes.
    Frost,
    /// The frame copied for that blur.
    Copy,
}

#[cfg(not(feature = "frame-log"))]
mod disabled {
    use super::Part;

    /// Times nothing; it has a `Drop` so that callers may end it early as they would the real one.
    pub struct Timer;

    impl Drop for Timer {
        fn drop(&mut self) {}
    }

    pub fn time(_part: Part) -> Timer {
        Timer
    }

    pub fn start(_data: &std::path::Path, _refresh: Option<f64>) {}
    pub fn note_view(_page: crate::model::Page, _background_moving: bool) {}
    pub fn note_settings(_fps: u32, _liquid: bool) {}
    pub fn note_scroll(_offset: f32) {}
    pub fn note_wheel(_down: f32) {}
    pub fn note_spring() {}
}

#[cfg(feature = "frame-log")]
mod enabled {
    use std::fmt::Write as _;
    use std::io::Write as _;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use super::Part;

    const PARTS: usize = 5;

    static ON: AtomicBool = AtomicBool::new(false);
    /// Microseconds each part took since the last frame.
    static SPENT: [AtomicU64; PARTS] = [const { AtomicU64::new(0) }; PARTS];
    static SCROLL: AtomicU32 = AtomicU32::new(0);
    /// How far the wheel asked to move lists down since the last frame, in points.
    static WHEEL: AtomicU32 = AtomicU32::new(0);
    static SPRING: AtomicBool = AtomicBool::new(false);
    static MOVING: AtomicBool = AtomicBool::new(false);
    static STATE: Mutex<State> = Mutex::new(State { page: String::new(), view_end: None, last: None });
    static TO_WRITER: OnceLock<Mutex<Sender<Line>>> = OnceLock::new();

    struct State {
        page: String,
        /// When the last view ended; the runtime lays out and draws the page after it.
        view_end: Option<Instant>,
        /// When the last frame was presented, and its scroll offset.
        last: Option<(Instant, f32)>,
    }

    enum Line {
        Frame(Frame),
        Settings { fps: u32, liquid: bool },
    }

    struct Frame {
        at: Instant,
        interval: Option<Duration>,
        spent: [u64; PARTS],
        /// From the end of a view to the frame's render: iced's layout and drawing of the page.
        layout: Option<Duration>,
        wait: Duration,
        render: Duration,
        present: Duration,
        page: String,
        scroll: f32,
        /// How far the list moved since the frame before, and how far the wheel asked it to.
        moved: f32,
        wheel: f32,
        background: bool,
        spring: bool,
    }

    /// Adds how long it lived to its part.
    pub struct Timer(Option<(Part, Instant)>);

    impl Drop for Timer {
        fn drop(&mut self) {
            if let Some((part, start)) = self.0 {
                SPENT[part as usize].fetch_add(start.elapsed().as_micros() as u64, Ordering::Relaxed);
            }
        }
    }

    pub fn time(part: Part) -> Timer {
        Timer(ON.load(Ordering::Relaxed).then(|| (part, Instant::now())))
    }

    /// Starts the log in `data`/logs/frames.log. `refresh` is the display's rate in frames a second.
    pub fn start(data: &Path, refresh: Option<f64>) {
        let folder = data.join("logs");
        let _ = std::fs::create_dir_all(&folder);
        let Ok(mut file) = std::fs::File::create(folder.join("frames.log")) else { return };
        let slow = refresh.map_or(Duration::from_millis(20), |hz| Duration::from_secs_f64(1.5 / hz));
        let rate = refresh.map_or_else(|| "unknown".to_owned(), |hz| format!("{hz:.0} Hz"));
        let _ = writeln!(
            file,
            "Noctur frame log, development build. Display refresh: {rate}. A frame is SLOW when its interval \
             is over {:.1} ms.\nTimes in ms: int, the time since the frame before; upd and view, the app's; \
             layout, iced's layout and drawing after a view; glass, frost and copy, our shapes' preparation, \
             the blur and its frame copy; wait, for the next surface texture; render, the frame's encoding \
             and submission (glass, frost and copy are inside it); present. After the page, in points: scroll, \
             how far its list is scrolled; moved, how far it moved since the frame before; wheel, how far the \
             wheel and trackpad asked lists to move since then.",
            slow.as_secs_f64() * 1000.0
        );
        let (to, from) = channel();
        let _ = TO_WRITER.set(Mutex::new(to));
        std::thread::spawn(move || write(file, from, slow));
        let _ = iced_wgpu::window::compositor::FRAME_HOOK.set(on_frame);
        ON.store(true, Ordering::Relaxed);
    }

    pub fn note_view(page: crate::model::Page, background_moving: bool) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        MOVING.store(background_moving, Ordering::Relaxed);
        let mut state = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let page = format!("{page:?}");
        if state.page != page {
            state.page = page;
        }
        state.view_end = Some(Instant::now());
    }

    /// Written when it changes.
    pub fn note_settings(fps: u32, liquid: bool) {
        static NOTED: Mutex<Option<(u32, bool)>> = Mutex::new(None);
        let mut noted = NOTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if *noted != Some((fps, liquid)) {
            *noted = Some((fps, liquid));
            send(Line::Settings { fps, liquid });
        }
    }

    pub fn note_scroll(offset: f32) {
        SCROLL.store(offset.to_bits(), Ordering::Relaxed);
    }

    /// A wheel or trackpad event over a list, `down` points down it.
    pub fn note_wheel(down: f32) {
        let _ = WHEEL.try_update(Ordering::Relaxed, Ordering::Relaxed, |sum| {
            Some((f32::from_bits(sum) + down).to_bits())
        });
    }

    /// A spring moved: a switch's knob or the sidebar's selection.
    pub fn note_spring() {
        SPRING.store(true, Ordering::Relaxed);
    }

    fn send(line: Line) {
        if let Some(to) = TO_WRITER.get() {
            let _ = to.lock().unwrap_or_else(std::sync::PoisonError::into_inner).send(line);
        }
    }

    fn on_frame(times: iced_wgpu::window::compositor::FrameTimes) {
        let end = times.start + times.wait + times.render + times.present;
        let spent = SPENT.each_ref().map(|part| part.swap(0, Ordering::Relaxed));
        let scroll = f32::from_bits(SCROLL.load(Ordering::Relaxed));
        let wheel = f32::from_bits(WHEEL.swap(0, Ordering::Relaxed));
        let (interval, moved, layout, page) = {
            let mut state = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let interval = state.last.map(|(at, _)| end.saturating_duration_since(at));
            let moved = state.last.map_or(0.0, |(_, before)| scroll - before);
            let layout = state
                .view_end
                .filter(|view| state.last.is_none_or(|(at, _)| *view > at))
                .map(|view| times.start.saturating_duration_since(view));
            state.last = Some((end, scroll));
            (interval, moved, layout, state.page.clone())
        };
        send(Line::Frame(Frame {
            at: end,
            interval,
            spent,
            layout,
            wait: times.wait,
            render: times.render,
            present: times.present,
            page,
            scroll,
            moved,
            wheel,
            background: MOVING.load(Ordering::Relaxed),
            spring: SPRING.swap(false, Ordering::Relaxed),
        }));
    }

    /// The writer's thread: lines go out in batches, about once a second, with a summary every five.
    fn write(mut file: std::fs::File, from: Receiver<Line>, slow: Duration) {
        let started = Instant::now();
        let mut text = String::new();
        let mut flushed = Instant::now();
        let mut summary = Summary::default();
        loop {
            match from.recv_timeout(Duration::from_millis(500)) {
                Ok(Line::Frame(frame)) => {
                    let late = frame.interval.is_some_and(|interval| interval > slow);
                    summary.add(&frame, late);
                    line(&mut text, &frame, started, late);
                }
                Ok(Line::Settings { fps, liquid }) => {
                    let _ = writeln!(
                        text,
                        "{:9.3} settings: Background Frame Rate {fps} a second, Liquid Glass {}",
                        started.elapsed().as_secs_f64(),
                        if liquid { "on" } else { "off" }
                    );
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if summary.since.elapsed() >= Duration::from_secs(5) {
                summary.write(&mut text, started);
                summary = Summary::default();
            }
            if flushed.elapsed() >= Duration::from_secs(1) && !text.is_empty() {
                let _ = file.write_all(text.as_bytes());
                text.clear();
                flushed = Instant::now();
            }
        }
    }

    fn ms(duration: Duration) -> f64 {
        duration.as_secs_f64() * 1000.0
    }

    fn line(text: &mut String, frame: &Frame, started: Instant, late: bool) {
        let at = frame.at.saturating_duration_since(started).as_secs_f64();
        let part = |n: usize| frame.spent[n] as f64 / 1000.0;
        let _ = write!(
            text,
            "{at:9.3} int {:6.2} upd {:5.2} view {:5.2} layout {:5.2} glass {:5.2} frost {:5.2} copy {:5.2} \
             wait {:5.2} render {:5.2} present {:5.2} | {} scroll {:.1}{}{}{}{}",
            frame.interval.map_or(0.0, ms),
            part(Part::Update as usize),
            part(Part::View as usize),
            frame.layout.map_or(0.0, ms),
            part(Part::Glass as usize),
            part(Part::Frost as usize),
            part(Part::Copy as usize),
            ms(frame.wait),
            ms(frame.render),
            ms(frame.present),
            frame.page,
            frame.scroll,
            if frame.moved != 0.0 { format!(" moved {:+.1}", frame.moved) } else { String::new() },
            if frame.wheel != 0.0 { format!(" wheel {:+.1}", frame.wheel) } else { String::new() },
            if frame.background { " background" } else { "" },
            if frame.spring { " spring" } else { "" },
        );
        text.push_str(if late { " SLOW\n" } else { "\n" });
    }

    struct Summary {
        since: Instant,
        frames: usize,
        slow: usize,
        worst: Duration,
        /// Each frame's parts: update, view, layout, glass, frost, copy, wait, render, present.
        costs: Vec<[f64; 9]>,
    }

    impl Default for Summary {
        fn default() -> Self {
            Summary { since: Instant::now(), frames: 0, slow: 0, worst: Duration::ZERO, costs: Vec::new() }
        }
    }

    impl Summary {
        fn add(&mut self, frame: &Frame, late: bool) {
            self.frames += 1;
            self.slow += usize::from(late);
            self.worst = self.worst.max(frame.interval.unwrap_or_default());
            let part = |n: usize| frame.spent[n] as f64 / 1000.0;
            self.costs.push([
                part(0),
                part(1),
                frame.layout.map_or(0.0, ms),
                part(2),
                part(3),
                part(4),
                ms(frame.wait),
                ms(frame.render),
                ms(frame.present),
            ]);
        }

        fn write(&self, text: &mut String, started: Instant) {
            let median = |n: usize| {
                let mut values: Vec<f64> = self.costs.iter().map(|cost| cost[n]).collect();
                values.sort_by(f64::total_cmp);
                values.get(values.len() / 2).copied().unwrap_or(0.0)
            };
            let _ = writeln!(
                text,
                "{:9.3} SUMMARY {} frames, {} slow, worst interval {:.2} ms; medians: upd {:.2} view {:.2} \
                 layout {:.2} glass {:.2} frost {:.2} copy {:.2} wait {:.2} render {:.2} present {:.2}",
                started.elapsed().as_secs_f64(),
                self.frames,
                self.slow,
                ms(self.worst),
                median(0),
                median(1),
                median(2),
                median(3),
                median(4),
                median(5),
                median(6),
                median(7),
                median(8),
            );
        }
    }
}
