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
use crate::i18n::{dec, tr};
use crate::names;
use onezan_music::reading::{Beat, Lesson, LessonDone, News, Session, Summary};
use onezan_music::song::Run;

/// The strip below the staff: the lesson and its notes, in points.
const READING_STRIP: f32 = 64.0;
/// How often the progress window reads the practice history again.
const REFRESH: Duration = Duration::from_secs(3);
/// How long a finished lesson is celebrated before the next one is shown, in seconds.
const CELEBRATE: f64 = 2.8;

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
    /// A card over the music until the player starts: a lesson just finished, or its step on
    /// the beat just begun.
    card: Option<Card>,
    /// The click's tempo the trainer last set (on the beat), so a tempo the player picks
    /// stays until the trainer moves it.
    beat_bpm: Option<u32>,
    /// The line being read last frame (its lesson, and whether a review) and the last step
    /// on, to see them change; the banner saying so, while it shows.
    seen: Option<(&'static str, bool)>,
    seen_news: Option<News>,
    banner: Option<Banner>,
}

/// How long a banner shows, in seconds (the last part fading).
const BANNER: f64 = 3.5;

/// A change worth seeing, said large above the music for a few seconds.
struct Banner {
    text: String,
    kind: Change,
    /// When (the window's clock).
    since: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    /// The line being read reviews an earlier lesson...
    Review,
    /// ... or is back in the current one.
    Back,
    /// A step on: a new note, a larger move, on the beat, faster or slower.
    Step,
}

/// What a card over the music says, and since when (the window's clock).
#[derive(Clone, Copy)]
enum Card {
    /// Celebrated, then the next lesson is shown.
    Done(LessonDone, f64),
    /// The same notes, now with the click.
    Beat(Beat, f64),
}

impl Card {
    const fn since(self) -> f64 {
        match self {
            Self::Done(_, t) | Self::Beat(_, t) => t,
        }
    }

    /// How long before a key starts the next run (the last keys played are not a start).
    const fn hold(self) -> f64 {
        match self {
            Self::Done(..) => CELEBRATE,
            Self::Beat(..) => 1.0,
        }
    }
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

    fn name(&self) -> String {
        tr!("reading-name")
    }

    fn hint(&self) -> String {
        tr!("reading-hint")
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
        // Waiting for new notes, the click on a lesson's step on the beat.
        self.practice.wait = trainer.beat().is_none();
        self.beat_bpm = None;
        self.seen = None;
        self.seen_news = None;
        self.banner = None;
        self.session = Some(Box::new(Session::new(trainer, now)));
        self.follow_beat(cx);
    }

    fn leave(&mut self, cx: &mut Cx<'_>) {
        self.practice.stop(cx);
        self.session = None;
    }

    fn tick(&mut self, cx: &mut Cx<'_>, presses: &[Press]) {
        if let Some(card) = self.card {
            // After a moment, a key starts the next run (the key itself not read).
            if cx.time - card.since() >= card.hold() && !presses.is_empty() && cx.shown {
                super::toggle_run(self, cx);
            }
            return;
        }
        self.follow_beat(cx);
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
            // A lesson finished, or its step on the beat begun, ends the run there.
            session.idle || session.lesson_done.is_some() || session.beat_begins.is_some()
        });
        let (done, begins) = (session.lesson_done.take(), session.beat_begins.take());
        self.watch(cx.time);
        if let Some(done) = done {
            self.practice.stop(cx);
            self.practice.wait = true;
            self.card = Some(Card::Done(done, cx.time));
        }
        if let Some(beat) = begins {
            self.practice.stop(cx);
            self.practice.wait = false;
            self.card = Some(Card::Beat(beat, cx.time));
            self.follow_beat(cx);
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, _cx: &mut Cx<'_>) {
        crate::widgets::window_button(ui, &mut self.window, "reading", tr!("reading-progress"))
            .on_hover_text(tr!("reading-progress-hint"));
    }

    fn draw(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], cx: &Cx<'_>) {
        let Some(session) = &self.session else { return };
        let song = self
            .practice
            .run
            .as_ref()
            .map_or_else(|| Cow::Owned(session.song()), |r| Cow::Borrowed(&r.song));
        let live = match (session.news.map(news), session.message.map(summary)) {
            (Some(n), Some(m)) => format!("{n}   ·   {m}"),
            (Some(t), None) | (None, Some(t)) => t,
            (None, None) => tr!("reading-start"),
        };
        let stage = Stage {
            // The phrase's key.
            sig: song.keys.first().map_or(0, |k| k.1),
            song,
            view: View::Staff,
            bottom: READING_STRIP,
            start: tr!("key-space"),
            idle: session.idle,
            // A banner, while it shows, takes the place of the line above the music.
            live: (self.banner.is_none() || self.practice.run.is_none()).then_some(live),
            names: cx.falling_names,
        };
        let (strip, lines) = practice::draw(painter, area, spans, &self.practice, &stage, cx);
        if self.card.is_none() {
            review_lines(painter, &lines, &session.lines());
        }
        reading_strip(painter, strip, session);
        if let Some(b) = self.banner.as_ref().filter(|_| self.practice.run.is_some()) {
            cx.ctx.request_repaint();
            banner(painter, area, b, cx.time);
        }
        match self.card {
            Some(Card::Done(done, since)) => {
                let t = cx.time - since;
                if t < CELEBRATE {
                    cx.ctx.request_repaint();
                    celebrate(painter, area, done, t);
                } else {
                    next_lesson(painter, area, done);
                }
            }
            Some(Card::Beat(beat, _)) => on_the_beat(painter, area, beat),
            None => {
                let (lesson, review) = session.reading();
                let beat = session.trainer.beat().filter(|_| !review);
                lesson_note(painter, area, lesson, review, beat);
            }
        }
    }

    fn windows(&mut self, cx: &mut Cx<'_>) {
        if self.window
            && let Some(lesson) = self.progress_window(cx)
        {
            self.reset_lesson(lesson, cx);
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
        self.card = None;
        let session = self.session.as_mut()?;
        Some(session.run(wait, crate::progress::now_ms()))
    }
}

impl SightReading {
    /// Sees the line being read go from the lesson to a review or back, and a step on, and
    /// puts up a banner saying so (a step on wins when both come at once).
    fn watch(&mut self, now: f64) {
        let Some(session) = &self.session else { return };
        let (lesson, review) = session.reading();
        let line = (lesson.name, review);
        let was = self.seen.replace(line);
        if was != Some(line) {
            if review {
                self.banner = Some(Banner {
                    text: tr!("reading-review", lesson = names::lesson(lesson)),
                    kind: Change::Review,
                    since: now,
                });
            } else if was.is_some_and(|(_, r)| r) {
                self.banner = Some(Banner {
                    text: tr!("reading-back", lesson = names::lesson(lesson)),
                    kind: Change::Back,
                    since: now,
                });
            }
        }
        if session.news != self.seen_news {
            self.seen_news = session.news;
            if let Some(n) = session.news {
                self.banner = Some(Banner {
                    text: news(n),
                    kind: Change::Step,
                    since: now,
                });
            }
        }
        if self.banner.as_ref().is_some_and(|b| now - b.since >= BANNER) {
            self.banner = None;
        }
    }

    /// On a lesson's step on the beat, the metronome takes the trainer's tempo whenever the
    /// trainer moves it (a tempo the player sets stays until then; it changes from the next
    /// click, so also while a run goes).
    fn follow_beat(&mut self, cx: &Cx<'_>) {
        let want = self.session.as_ref().and_then(|s| s.trainer.beat()).map(Beat::bpm);
        if want == self.beat_bpm {
            return;
        }
        self.beat_bpm = want;
        if let Some(bpm) = want {
            self.bpm = bpm;
            if let Some(m) = &cx.metronome {
                m.set_bpm(bpm);
            }
        }
    }

    /// The progress, in a window of its own: where the player is, why, and what comes next; the
    /// days read. Returns the lesson to reset, when a developer clicked that.
    fn progress_window(&mut self, cx: &Cx<'_>) -> Option<usize> {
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
        let dev = kept && crate::settings::developer();
        let mut reset = None;
        let fit = &mut self.fit;
        let builder = fit.sized(crate::widgets::window("onezan sight reading"), [700.0, 720.0]);
        let close = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("reading"), builder, |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                if !kept {
                    ui.label(RichText::new(tr!("history-off")).weak());
                }
                fit.show(ui, |ui| {
                    if let Some(r) = &report {
                        reset = crate::reading_view::show(ui, r, days, now, dev);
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
        reset
    }

    /// Back to the beginning of `lesson`: what was read since it began is taken out of the
    /// history, and the trainer starts again from the rest.
    fn reset_lesson(&mut self, lesson: usize, cx: &mut Cx<'_>) {
        let after = self.session.as_ref().and_then(|s| s.trainer.last_phrase_before(lesson));
        let (Some(after), Some(recorder)) = (after, cx.recorder) else {
            return;
        };
        if recorder.reset_readings(after) {
            self.card = None;
            self.read = None;
            self.enter(cx);
        }
    }
}

/// A lesson finished, `t` seconds ago: a card saying so, with confetti falling over the music.
fn celebrate(painter: &egui::Painter, area: egui::Rect, done: LessonDone, t: f64) {
    let pal = crate::palette::of_painter(painter);
    #[expect(clippy::cast_possible_truncation, reason = "seconds of an animation")]
    #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
    let t = t as f32;
    #[expect(clippy::cast_possible_truncation, reason = "seconds of an animation")]
    #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
    let fade = (((CELEBRATE as f32) - t) / 0.6).clamp(0.0, 1.0);
    painter.rect_filled(area, 0.0, pal.paper.gamma_multiply(0.75));
    // The card pops in: a little larger than its size, settling.
    let pop = 0.12f32.mul_add(1.0 - (t / 0.25).clamp(0.0, 1.0), 1.0);
    let card = egui::Rect::from_center_size(area.center(), egui::vec2(380.0 * pop, 150.0 * pop));
    painter.rect_filled(card, 14.0, pal.card.gamma_multiply(fade));
    painter.rect_stroke(
        card,
        14.0,
        egui::Stroke::new(1.0, pal.card_edge.gamma_multiply(fade)),
        egui::StrokeKind::Inside,
    );
    let line = |dy: f32, text: &str, size: f32, colour: egui::Color32| {
        painter.text(
            egui::pos2(card.center().x, dy.mul_add(pop, card.center().y)),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size * pop),
            colour.gamma_multiply(fade),
        );
    };
    line(-34.0, &tr!("reading-lesson-done"), 32.0, pal.good);
    line(10.0, &names::lesson(done.done), 18.0, pal.ink);
    line(40.0, &tr!("reading-every-note-secure"), 14.0, pal.weak);
    // Confetti: pieces falling from above the music, drifting and turning, through the whole
    // celebration.
    let colours = [pal.good, pal.cursor, pal.star, pal.fair, pal.bad];
    for i in 0..140u32 {
        let x0 = area.width().mul_add(rand01(i, 1), area.left());
        let drift = (rand01(i, 2) - 0.5) * 60.0;
        let sway = 18.0 * rand01(i, 6);
        let fall = 120.0f32.mul_add(rand01(i, 3), 90.0);
        let delay = 1.4 * rand01(i, 4);
        let s = t - delay;
        if s <= 0.0 {
            continue;
        }
        let x = sway.mul_add(rand01(i, 7).mul_add(6.0, s * 3.0).sin(), drift.mul_add(s, x0));
        let y = 160.0f32.mul_add(s * s, fall.mul_add(s, area.top() - 12.0));
        let pos = egui::pos2(x, y);
        if !area.expand(20.0).contains(pos) {
            continue;
        }
        let spin = (s * 8.0f32.mul_add(rand01(i, 5), 6.0)).sin().abs();
        let size = egui::vec2(9.0f32.mul_add(spin, 1.5), 6.0);
        let colour = colours
            .get(usize::try_from(i % 5).unwrap_or(0))
            .copied()
            .unwrap_or(pal.good);
        painter.rect_filled(
            egui::Rect::from_center_size(pos, size),
            1.0,
            colour.gamma_multiply(fade),
        );
    }
}

/// A number from 0 to 1 for piece `i`'s property `k`, the same every frame.
fn rand01(i: u32, k: u32) -> f32 {
    let x = i.wrapping_mul(2_654_435_761).wrapping_add(k.wrapping_mul(40_503));
    let x = x ^ x.wrapping_shr(13);
    let x = x.wrapping_mul(1_274_126_177);
    f32::from(u16::try_from(x.wrapping_shr(16) % 1000).unwrap_or(0)) / 1000.0
}

/// After the celebration: the next lesson, over its first page, until the player starts.
fn next_lesson(painter: &egui::Painter, area: egui::Rect, done: LessonDone) {
    let pal = crate::palette::of_painter(painter);
    painter.rect_filled(area, 0.0, pal.paper.gamma_multiply(0.6));
    let width = (area.width() - 32.0).min(460.0);
    let about = painter.layout(
        hand_position(done.next),
        egui::FontId::proportional(14.0),
        pal.weak,
        width - 48.0,
    );
    let height = about.size().y + 150.0;
    let card = egui::Rect::from_center_size(area.center(), egui::vec2(width, height));
    painter.rect_filled(card, 14.0, pal.card);
    painter.rect_stroke(
        card,
        14.0,
        egui::Stroke::new(1.0, pal.card_edge),
        egui::StrokeKind::Inside,
    );
    let top = card.top() + 22.0;
    let centre = |y: f32, text: &str, size: f32, colour: egui::Color32| {
        painter.text(
            egui::pos2(card.center().x, y),
            egui::Align2::CENTER_TOP,
            text,
            egui::FontId::proportional(size),
            colour,
        );
    };
    centre(top, &tr!("reading-next-lesson"), 14.0, pal.weak);
    centre(top + 22.0, &names::lesson(done.next), 24.0, pal.ink);
    let about_top = top + 62.0;
    painter.galley(
        egui::pos2(card.center().x - about.size().x / 2.0, about_top),
        about.clone(),
        pal.weak,
    );
    centre(
        about_top + about.size().y + 18.0,
        &tr!("reading-key-to-start"),
        15.0,
        pal.cursor,
    );
}

/// The lines on the page that review an earlier lesson, marked so they are seen coming: a
/// tint over the line, a bar at its left and the lesson's name above it. `shown`: each line's
/// first beat and staff (see `staff::draw`); `lines`: each phrase's lesson and whether a review.
fn review_lines(
    painter: &egui::Painter,
    shown: &[(f64, egui::Rect)],
    lines: &[(&'static onezan_music::reading::Lesson, bool)],
) {
    let pal = crate::palette::of_painter(painter);
    let per_line = f64::from(u32::try_from(onezan_music::reading::PHRASE).unwrap_or(8));
    for &(from, staff) in shown {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a line's index")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to usize conversion")]
        let k = (from / per_line).round().max(0.0) as usize;
        let Some(&(lesson, true)) = lines.get(k) else { continue };
        let band = egui::Rect::from_min_max(
            egui::pos2(staff.left() - 14.0, staff.top() - 16.0),
            egui::pos2(staff.right() + 8.0, staff.bottom() + 14.0),
        );
        painter.rect_filled(band, 8.0, pal.cursor.gamma_multiply(0.10));
        painter.rect_filled(
            egui::Rect::from_min_size(band.min, egui::vec2(5.0, band.height())),
            egui::CornerRadius {
                nw: 0,
                sw: 8,
                ne: 0,
                se: 0,
            },
            pal.cursor,
        );
        // The name on a tab over the band's top left, clear of the notes and the cursor.
        let name = painter.layout_no_wrap(
            tr!("reading-review-tab", lesson = names::lesson(lesson)),
            egui::FontId::proportional(13.0),
            pal.paper,
        );
        let tab = egui::Rect::from_min_max(
            egui::pos2(band.left(), band.top() - name.size().y - 6.0),
            egui::pos2(band.left() + name.size().x + 20.0, band.top()),
        );
        painter.rect_filled(
            tab,
            egui::CornerRadius {
                nw: 6,
                ne: 6,
                sw: 0,
                se: 0,
            },
            pal.cursor,
        );
        painter.galley(egui::pos2(tab.left() + 10.0, tab.top() + 3.0), name, pal.paper);
    }
}

/// A change said large in the strip above the music, `b.since` seconds ago against `now`:
/// popping in, fading at the end.
fn banner(painter: &egui::Painter, area: egui::Rect, b: &Banner, now: f64) {
    let pal = crate::palette::of_painter(painter);
    #[expect(clippy::cast_possible_truncation, reason = "seconds of an animation")]
    #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
    let (t, total) = ((now - b.since) as f32, BANNER as f32);
    let fade = ((total - t) / 0.7).clamp(0.0, 1.0);
    let pop = 0.15f32.mul_add(1.0 - (t / 0.2).clamp(0.0, 1.0), 1.0);
    let fill = match b.kind {
        Change::Review => pal.cursor,
        Change::Back | Change::Step => pal.good,
    };
    let text = painter.layout_no_wrap(
        b.text.clone(),
        egui::FontId::proportional(20.0 * pop),
        pal.paper.gamma_multiply(fade),
    );
    let centre = egui::pos2(area.center().x, practice::STAFF_STRIP.mul_add(0.5, area.top()));
    let pill = egui::Rect::from_center_size(centre, text.size()).expand2(egui::vec2(18.0 * pop, 6.0 * pop));
    painter.rect_filled(pill, pill.height() / 2.0, fill.gamma_multiply(fade));
    let corner = egui::pos2(centre.x - text.size().x / 2.0, centre.y - text.size().y / 2.0);
    painter.galley(corner, text, pal.paper.gamma_multiply(fade));
}

/// A lesson's step on the beat begun: what changes, over its first page, until the player
/// starts.
fn on_the_beat(painter: &egui::Painter, area: egui::Rect, beat: Beat) {
    let pal = crate::palette::of_painter(painter);
    painter.rect_filled(area, 0.0, pal.paper.gamma_multiply(0.6));
    let width = (area.width() - 32.0).min(460.0);
    let about = painter.layout(
        tr!("reading-beat-about", bpm = beat.bpm(), goal = beat.goal_bpm()),
        egui::FontId::proportional(14.0),
        pal.weak,
        width - 48.0,
    );
    let height = about.size().y + 150.0;
    let card = egui::Rect::from_center_size(area.center(), egui::vec2(width, height));
    painter.rect_filled(card, 14.0, pal.card);
    painter.rect_stroke(
        card,
        14.0,
        egui::Stroke::new(1.0, pal.card_edge),
        egui::StrokeKind::Inside,
    );
    let top = card.top() + 22.0;
    let centre = |y: f32, text: &str, size: f32, colour: egui::Color32| {
        painter.text(
            egui::pos2(card.center().x, y),
            egui::Align2::CENTER_TOP,
            text,
            egui::FontId::proportional(size),
            colour,
        );
    };
    centre(top, &tr!("reading-every-note-secure"), 14.0, pal.good);
    centre(top + 22.0, &tr!("reading-now-on-beat"), 24.0, pal.ink);
    let about_top = top + 62.0;
    painter.galley(
        egui::pos2(card.center().x - about.size().x / 2.0, about_top),
        about.clone(),
        pal.weak,
    );
    centre(
        about_top + about.size().y + 18.0,
        &tr!("reading-key-to-start-count-in"),
        15.0,
        pal.cursor,
    );
}

/// In the music's upper left, under the line for what to do: the lesson of the line being read
/// (marked when it reviews an earlier one), where the hand is (the five-finger position
/// assumed, so the fingering is known), and on the beat, the click's tempo and the way to the
/// next.
fn lesson_note(
    painter: &egui::Painter,
    area: egui::Rect,
    lesson: &onezan_music::reading::Lesson,
    review: bool,
    beat: Option<Beat>,
) {
    let pal = crate::palette::of_painter(painter);
    let width = (area.width() * 0.4).clamp(220.0, 380.0);
    let at = egui::pos2(area.left() + 16.0, area.top() + practice::STAFF_STRIP + 4.0);
    // A review is a tag, filled, so it stands out from the lesson's plain name.
    let (name, colour) = if review {
        (tr!("reading-review", lesson = names::lesson(lesson)), pal.paper)
    } else {
        (names::lesson(lesson), pal.ink)
    };
    let title = painter.layout(name, egui::FontId::proportional(14.0), colour, width);
    let pad = if review { egui::vec2(8.0, 3.0) } else { egui::Vec2::ZERO };
    let tag = egui::Rect::from_min_size(at, title.size()).expand2(pad);
    let inside = egui::pos2(at.x + pad.x, at.y + pad.y);
    if review {
        painter.rect_filled(tag.translate(pad), 6.0, pal.cursor);
    }
    let below = inside.y + title.size().y + pad.y + 4.0;
    painter.galley(inside, title, colour);
    let about = painter.layout(hand_position(lesson), egui::FontId::proportional(13.0), pal.weak, width);
    let after = below + about.size().y + 4.0;
    painter.galley(egui::pos2(at.x, below), about, pal.weak);
    let below = after;
    if let Some(b) = beat {
        let streak = if b.missed > 0 {
            tr!("reading-beat-missed", n = b.missed)
        } else {
            tr!(
                "reading-beat-streak",
                clean = b.clean,
                streak = onezan_music::reading::BEAT_STREAK
            )
        };
        let text = tr!("reading-beat-line", bpm = b.bpm(), goal = b.goal_bpm(), streak = streak);
        let line = painter.layout(text, egui::FontId::proportional(13.0), pal.cursor, width);
        painter.galley(egui::pos2(at.x, below), line, pal.cursor);
    }
}

/// While sight reading, below the music: the lesson, each of its notes with how strong it is on
/// the layer the step is passed on (a bar filling up; green when secure), and how many notes
/// were read.
fn reading_strip(painter: &egui::Painter, strip: egui::Rect, session: &onezan_music::reading::Session) {
    let t = &session.trainer;
    let pal = crate::palette::of_painter(painter);
    let weak = pal.weak;
    let left = strip.left() + 16.0;
    let top = strip.top() + 6.0;
    let items = t.current_items();
    // One layer for all (the usual case) is said once; else each note says its own.
    let one_layer = items.first().map(|i| i.1).filter(|l| items.iter().all(|i| i.1 == *l));
    let title = painter.text(
        egui::pos2(left, top),
        egui::Align2::LEFT_TOP,
        names::lesson(t.lesson()),
        egui::FontId::proportional(15.0),
        pal.ink,
    );
    if let Some(layer) = one_layer {
        painter.text(
            egui::pos2(title.right() + 10.0, top + 1.0),
            egui::Align2::LEFT_TOP,
            tr!("reading-each-note", after = names::layer_after(layer)),
            egui::FontId::proportional(13.0),
            weak,
        );
    }
    painter.text(
        egui::pos2(strip.right() - 16.0, top),
        egui::Align2::RIGHT_TOP,
        tr!("reading-counts", today = t.today_notes, total = t.total_notes),
        egui::FontId::proportional(13.0),
        weak,
    );
    let mut x = left;
    let y = top + 24.0;
    for (item, layer, strength, secure) in items {
        let label = if one_layer.is_some() {
            names::item(item)
        } else {
            format!("{} {}", names::item(item), names::layer(layer))
        };
        let name = painter.layout_no_wrap(label, egui::FontId::proportional(14.0), pal.ink);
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

/// A step on, or a change of tempo, as the banner and the line above the music say it.
fn news(n: News) -> String {
    match n {
        News::Lesson(l) => tr!("news-lesson", lesson = names::lesson_at(l)),
        News::Note(it) => tr!("news-note", note = names::item(it)),
        News::Moves { moves, lesson } => tr!(
            "news-moves",
            moves = names::moves(moves),
            lesson = names::lesson_at(lesson)
        ),
        News::Beat(bpm) => tr!("news-beat", bpm = bpm),
        News::Faster(bpm) => tr!("news-faster", bpm = bpm),
        News::Slower(bpm) => tr!("news-slower", bpm = bpm),
    }
}

/// How a line went: "7 of 8 right first time, 0.9 s a note"; "8 of 8 on time".
fn summary(m: Summary) -> String {
    let (right, notes) = (m.right, m.notes);
    if m.paced {
        return tr!("summary-paced", right = right, notes = notes);
    }
    m.median_secs.map_or_else(
        || tr!("summary-waiting", right = right, notes = notes),
        |s| tr!("summary-waiting-time", right = right, notes = notes, secs = dec(s, 1)),
    )
}

/// What the hand does in `lesson`: the five-finger position it stays in, or that it moves
/// with the music and the fingering is the player's.
fn hand_position(lesson: &Lesson) -> String {
    lesson.position().map_or_else(
        || tr!("reading-position-free"),
        |(thumb, little)| {
            tr!(
                "reading-position",
                thumb = names::item(thumb),
                little = names::item(little)
            )
        },
    )
}
