//! Learn sight reading: the trainer (see `reading`) writes phrases on the staff, a few notes at a
//! time, bringing in new ones as the ones so far become secure; its progress window says where
//! the player is and why.

use std::borrow::Cow;
use std::time::{Duration, Instant};

use egui::RichText;
use serde::{Deserialize, Serialize};

use super::practice::{self, Practice, Stage};
use super::{Cx, Feature, Press, View};
use crate::fit::Fit;
use onezan_music::reading::Session;
use onezan_music::song::Run;

/// The strip below the staff: the lesson and its notes, in points.
const READING_STRIP: f32 = 64.0;
/// How often the progress window reads the practice history again.
const REFRESH: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct SightReading {
    /// The trainer, while this is the feature (from the history when it is entered).
    session: Option<Box<Session>>,
    practice: Practice,
    bpm: u32,
    /// The progress window: open or not, and the days read, as last read, and when.
    window: bool,
    days: Vec<onezan_music::reading::Day>,
    read: Option<Instant>,
    fit: Fit,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    bpm: u32,
    wait: bool,
    play: bool,
}

impl Feature for SightReading {
    fn id(&self) -> &'static str {
        "reading"
    }

    fn name(&self) -> &'static str {
        "Learn sight reading"
    }

    fn hint(&self) -> &'static str {
        "Read music from the staff: onezan picks what to read next and brings in new notes as the ones so \
         far become secure"
    }

    fn load(&mut self, saved: Option<&serde_json::Value>, old: &crate::settings::Settings) {
        let s: Saved = super::section(saved, || Saved {
            bpm: old.metronome.bpm.unwrap_or(super::DEFAULT_BPM),
            wait: old.wait,
            play: old.play_notes,
        });
        self.bpm = super::saved_bpm(s.bpm);
        self.practice.wait = s.wait;
        self.practice.play = s.play;
    }

    fn save(&self) -> serde_json::Value {
        super::to_section(&Saved {
            bpm: self.bpm,
            wait: self.practice.wait,
            play: self.practice.play,
        })
    }

    /// The trainer starts from the history.
    fn enter(&mut self, cx: &mut Cx<'_>) {
        self.practice.stop(cx);
        let history = cx.progress_path.map_or_else(Vec::new, crate::progress::readings);
        let now = crate::progress::now_ms();
        let seed = u64::try_from(now).unwrap_or(1) ^ 0x5EED;
        let trainer = onezan_music::reading::Trainer::new(&history, crate::progress::today_start_ms(), seed);
        self.session = Some(Box::new(Session::new(trainer, now)));
    }

    fn leave(&mut self, cx: &mut Cx<'_>) {
        self.practice.stop(cx);
        self.session = None;
    }

    fn tick(&mut self, cx: &mut Cx<'_>, presses: &[Press]) {
        // Waiting: always ready, the next phrase waits for its first note.
        if cx.shown && self.practice.wait && self.practice.run.is_none() {
            super::toggle_run(self, cx);
        }
        let recorder = cx.recorder;
        let Some(session) = self.session.as_mut() else { return };
        self.practice.step(cx, presses, true, |run| {
            let attempts = session.step(run, crate::progress::now_ms());
            if !attempts.is_empty()
                && let Some(r) = recorder
            {
                r.record_reading(attempts);
            }
            session.idle
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui, _cx: &mut Cx<'_>) {
        crate::widgets::toggle(ui, &mut self.window, "Progress")
            .on_hover_text("Where you are, what comes next and why, and the days read");
    }

    fn draw(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], cx: &Cx<'_>) {
        let Some(session) = &self.session else { return };
        let song = self
            .practice
            .run
            .as_ref()
            .map_or_else(|| Cow::Owned(session.song()), |r| Cow::Borrowed(&r.song));
        let live = match (&session.news, &session.message) {
            (Some(n), Some(m)) => format!("{n}   ·   {m}"),
            (Some(t), None) | (None, Some(t)) => t.clone(),
            (None, None) => "Play the notes as you read them".to_owned(),
        };
        let stage = Stage {
            // The phrase's key.
            sig: song.keys.first().map_or(0, |k| k.1),
            song,
            view: View::Staff,
            bottom: READING_STRIP,
            start: "Space".to_owned(),
            idle: session.idle,
            live: Some(live),
        };
        let strip = practice::draw(painter, area, spans, &self.practice, &stage, cx);
        reading_strip(painter, strip, session);
        lesson_note(painter, area, session.trainer.lesson());
    }

    fn windows(&mut self, cx: &mut Cx<'_>) {
        if self.window {
            self.progress_window(cx);
        }
    }

    fn tempo(&mut self) -> Option<&mut u32> {
        Some(&mut self.bpm)
    }

    fn practice(&self) -> Option<&Practice> {
        Some(&self.practice)
    }

    fn practice_mut(&mut self) -> Option<&mut Practice> {
        Some(&mut self.practice)
    }

    fn new_run(&mut self, wait: bool, _cx: &mut Cx<'_>) -> Option<Run> {
        let session = self.session.as_mut()?;
        Some(session.run(wait, crate::progress::now_ms()))
    }
}

impl SightReading {
    /// The progress, in a window of its own: where the player is, why, and what comes next; the
    /// days read.
    fn progress_window(&mut self, cx: &Cx<'_>) {
        let ctx = cx.ctx;
        if self.read.is_none_or(|t| t.elapsed() >= REFRESH)
            && let Some(path) = cx.progress_path
        {
            self.days = crate::progress::reading_days(path);
            self.read = Some(Instant::now());
        }
        ctx.request_repaint_after(REFRESH);
        let now = crate::progress::now_ms();
        let report = self.session.as_ref().map(|s| s.trainer.report(now));
        let days = &self.days;
        let kept = cx.recorder.is_some();
        let fit = &mut self.fit;
        let builder = fit.sized(crate::widgets::window("onezan sight reading"), [700.0, 720.0]);
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("reading"), builder, |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                if !kept {
                    ui.label(RichText::new("Practice history is off (see the log): nothing is kept").weak());
                }
                fit.show(ui, |ui| {
                    if let Some(r) = &report {
                        crate::reading_view::show(ui, r, days, now);
                    }
                });
            });
            ui.ctx().input(|i| i.viewport().close_requested())
        });
        if close {
            self.window = false;
            self.read = None;
            self.fit.closed();
        }
    }
}
/// In the music's upper left, under the line for what to do: the lesson, and where the hand
/// is (the five-finger position assumed, so the fingering is known).
fn lesson_note(painter: &egui::Painter, area: egui::Rect, lesson: &onezan_music::reading::Lesson) {
    let pal = crate::palette::of_painter(painter);
    let width = (area.width() * 0.4).clamp(220.0, 380.0);
    let at = egui::pos2(area.left() + 16.0, area.top() + practice::STAFF_STRIP + 4.0);
    let title = painter.layout(lesson.name.to_owned(), egui::FontId::proportional(14.0), pal.ink, width);
    let below = at.y + title.size().y + 4.0;
    painter.galley(at, title, pal.ink);
    let about = painter.layout(
        lesson.hand_position(),
        egui::FontId::proportional(13.0),
        pal.weak,
        width,
    );
    painter.galley(egui::pos2(at.x, below), about, pal.weak);
}

/// While sight reading, below the music: the lesson, each of its notes with how strong it is
/// (a bar filling up; green when secure), and how many notes were read.
fn reading_strip(painter: &egui::Painter, strip: egui::Rect, session: &onezan_music::reading::Session) {
    let t = &session.trainer;
    let pal = crate::palette::of_painter(painter);
    let weak = pal.weak;
    let left = strip.left() + 16.0;
    let top = strip.top() + 6.0;
    painter.text(
        egui::pos2(left, top),
        egui::Align2::LEFT_TOP,
        t.lesson().name,
        egui::FontId::proportional(15.0),
        pal.ink,
    );
    painter.text(
        egui::pos2(strip.right() - 16.0, top),
        egui::Align2::RIGHT_TOP,
        format!("today {} notes   ·   all told {}", t.today_notes, t.total_notes),
        egui::FontId::proportional(13.0),
        weak,
    );
    let mut x = left;
    let y = top + 24.0;
    for (item, strength, secure) in t.current_items() {
        let name = painter.layout_no_wrap(item.name(), egui::FontId::proportional(14.0), pal.ink);
        let w = name.size().x.max(26.0);
        painter.galley(egui::pos2(x, y), name, pal.ink);
        let bar = egui::Rect::from_min_size(egui::pos2(x, y + 19.0), egui::vec2(w, 4.0));
        painter.rect_filled(bar, 2.0, pal.track);
        #[expect(clippy::cast_possible_truncation, reason = "0 to 1")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let filled = (strength.clamp(0.0, 1.0) as f32) * w;
        let fill = if secure { pal.good } else { pal.cursor };
        painter.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(filled, 4.0)), 2.0, fill);
        x += w + 14.0;
    }
}
