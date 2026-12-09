//! Falling notes: a song or a scale comes down towards the keyboard, each note reaching the
//! keys when it is to be played, the way piano videos and learning games show music. The song
//! and the judging of a play through it are [`onezan_music::song`]'s; this draws them.

use crate::keyboard::{LEFT_HAND, RIGHT_HAND};
use egui::{Align2, Color32, FontId, Rect, Stroke, StrokeKind, pos2};
use onezan_music::fingering::Hand;
use onezan_music::is_black;
use onezan_music::song::{FLASH_SECS, Run, Song, Status};

/// How many seconds of music the area shows above the keys.
const SECONDS_SHOWN: f64 = 3.0;

/// The colour of `n`'s hand: faint in the hand not practised, going by.
fn hand_colour(song: &Song, n: &onezan_music::song::Note) -> Color32 {
    let colour = match n.hand {
        Hand::Left => LEFT_HAND,
        Hand::Right => RIGHT_HAND,
    };
    if song.only.is_some_and(|h| h != n.hand) {
        colour.gamma_multiply(OTHER_HAND)
    } else {
        colour
    }
}

/// How strongly the hand not practised ([`Song::only`]) is drawn, its notes and on the staff.
pub const OTHER_HAND: f32 = 0.3;

/// Draws `song` falling into `area` at the song's `beat`, over the key columns `spans` (from
/// [`crate::keyboard::key_spans`]); the keys are just below the area's bottom edge. `run` gives
/// each note's status; `time` (the window's clock, seconds) fades the flashes. `rising` turns
/// time around: what was played rises from the keys (free play), the newest at the bottom.
/// Colours: the theme's [`crate::palette`].
#[expect(clippy::too_many_arguments, reason = "one drawing call with its inputs")]
pub fn draw(
    painter: &egui::Painter,
    area: Rect,
    spans: &[(u8, f32, f32)],
    song: &Song,
    run: Option<&Run>,
    beat: f64,
    bpm: f64,
    time: f64,
    rising: bool,
) {
    let pal = crate::palette::of_painter(painter);
    painter.rect_filled(area, 0.0, pal.paper);
    let line = area.bottom();
    let shown = (SECONDS_SHOWN * bpm / 60.0).max(3.0);
    let per_beat = f64::from(area.height()) / shown;
    // Screen y of a song beat: the future above the line, or rising, the past.
    let y = |b: f64| {
        let ahead = if rising { b - beat } else { beat - b };
        let v = ahead.mul_add(per_beat, f64::from(line));
        #[expect(clippy::cast_possible_truncation, reason = "screen coordinates")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let v = v.clamp(-1e6, 1e6) as f32;
        v
    };
    let span = |key: u8| spans.iter().find(|&&(k, _, _)| k == key).map(|&(_, l, r)| (l, r));

    // A faint line on every beat in sight.
    let (first, step): (f64, f64) = if rising {
        (beat.ceil(), -1.0)
    } else {
        (beat.floor(), 1.0)
    };
    let beats = (0..=200u32)
        .map(|i| step.mul_add(f64::from(i), first))
        .take_while(|b| (b - beat).abs() <= shown + 1.0);
    grid(painter, area, spans, pal, beats.map(y));

    // In sight: falling, from the line up to `shown` beats ahead; rising, `shown` beats back.
    let (from, to) = if rising {
        (beat - shown, beat)
    } else {
        (beat, beat + shown)
    };
    for (i, n) in song.notes.iter().enumerate() {
        if n.beat > to + 0.1 {
            break;
        }
        if n.beat + n.len < from - 0.1 {
            continue;
        }
        let Some((left, right)) = span(n.key) else { continue };
        let pad = ((right - left) * 0.08).max(1.0);
        let (start, end) = (y(n.beat), y(n.beat + n.len));
        let rect = Rect::from_min_max(
            pos2(left + pad, start.min(end) + 1.0),
            pos2(right - pad, start.max(end) - 1.0),
        );
        let hand = hand_colour(song, n);
        let base = if is_black(n.key) {
            hand.lerp_to_gamma(Color32::BLACK, 0.3)
        } else {
            hand
        };
        let status = run.map_or(Status::Coming, |r| r.status(i));
        let (fill, edge) = match status {
            Status::Coming => (base, base.lerp_to_gamma(Color32::WHITE, 0.35)),
            Status::Hit => (base.lerp_to_gamma(pal.good, 0.55), Color32::WHITE),
            Status::Missed => (pal.missed_note, hand.lerp_to_gamma(pal.missed_note, 0.4)),
        };
        let radius = (rect.width() * 0.25).min(6.0);
        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
        // At the bottom, where it lands: the finger (scales), and the note's name above it.
        if rect.width() >= 10.0 {
            let size = (rect.width() * 0.62).clamp(10.5, 16.0);
            let name_size = (rect.width() * 0.5).clamp(9.5, 14.0);
            let mut bottom = rect.bottom() - 3.0;
            if let Some(finger) = n.finger.filter(|_| rect.height() >= 14.0) {
                painter.text(
                    pos2(rect.center().x, bottom),
                    Align2::CENTER_BOTTOM,
                    finger.to_string(),
                    FontId::proportional(size),
                    Color32::WHITE,
                );
                bottom -= size + 2.0;
            }
            if bottom - name_size >= rect.top() + 2.0 {
                painter.text(
                    pos2(rect.center().x, bottom),
                    Align2::CENTER_BOTTOM,
                    crate::names::note(n.spelled()),
                    FontId::proportional(name_size),
                    Color32::WHITE.gamma_multiply(0.85),
                );
            }
        }
    }

    // The line the notes fall onto, lit where a key was just played.
    painter.hline(area.x_range(), line - 1.5, Stroke::new(3.0, pal.hit_line));
    for &(key, hit, at) in run.map_or(&[][..], |r| r.flashes.as_slice()) {
        let age = time - at;
        let Some((left, right)) = span(key).filter(|_| (0.0..FLASH_SECS).contains(&age)) else {
            continue;
        };
        #[expect(clippy::cast_possible_truncation, reason = "an opacity")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let fade = (1.0 - age / FLASH_SECS) as f32;
        let colour = if hit { pal.good } else { pal.bad };
        let glow = Rect::from_min_max(pos2(left, (-40.0f32).mul_add(fade, line)), pos2(right, line));
        painter.rect_filled(glow, 2.0, colour.gamma_multiply(0.35 * fade));
        painter.hline(left..=right, line - 1.5, Stroke::new(4.0, colour.gamma_multiply(fade)));
    }
}

/// The lines behind the notes: between octaves (B|C) and at E|F down the area, like the gaps
/// between groups of black keys, and across it at the heights `beats`.
fn grid(
    painter: &egui::Painter,
    area: Rect,
    spans: &[(u8, f32, f32)],
    pal: &crate::palette::Palette,
    beats: impl Iterator<Item = f32>,
) {
    for y in beats {
        painter.hline(area.x_range(), y, Stroke::new(1.0, pal.beat_line));
    }
    for &(key, left, _) in spans {
        let colour = match key % 12 {
            0 => pal.octave_line,
            5 => pal.fifth_line,
            _ => continue,
        };
        painter.vline(left, area.y_range(), Stroke::new(1.0, colour));
    }
}
