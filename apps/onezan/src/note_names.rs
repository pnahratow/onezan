//! The names of notes just played, falling off the staff: each note the player gets past drops
//! its name from its head, in the colour the head takes, fading as it falls. The name comes
//! only once the note is judged, so it confirms the reading and never gives it away.
//!
//! A name keeps the place its note had on the page when last drawn: the page may turn in the
//! very frame a line's last note is played, and the note is gone from it then.

use std::cell::RefCell;

use egui::{Align2, FontId, Painter, Pos2, pos2};
use onezan_music::chords::Spelled;
use onezan_music::song::{Run, Status};

/// How long a name falls, in seconds.
const FALL: f64 = 2.2;

/// How far the copies of a name are drawn to each side of it, in points: the text font has no
/// bold of its own, so this thickens its strokes.
const BOLD: f32 = 0.6;

/// How a note was got past, as the staff colours its head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Hit,
    /// Played, but after a wrong key first (waiting).
    Retry,
    Missed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Falling {
    name: Spelled,
    outcome: Outcome,
    /// The note's head.
    from: Pos2,
    /// When it started (the window's clock, seconds).
    since: f64,
}

#[derive(Default)]
pub struct NoteNames {
    /// Where the notes' heads were when the page was last drawn, by their index in the song
    /// (in a cell: drawing only looks at the features).
    heads: RefCell<Vec<(usize, Pos2)>>,
    /// Those of them still to be played, as this frame began.
    coming: Vec<(usize, Pos2)>,
    falling: Vec<Falling>,
}

impl NoteNames {
    /// The page was drawn with these heads (index in the song, place).
    pub fn drawn(&self, heads: Vec<(usize, Pos2)>) {
        self.heads.replace(heads);
    }

    /// Another run starts: the page drawn last was not its own.
    pub fn new_page(&mut self) {
        self.heads.get_mut().clear();
    }

    /// Before the frame's keys: remembers which of the notes on the page are still to come.
    pub fn before(&mut self, run: &Run) {
        self.coming = std::mem::take(self.heads.get_mut());
        self.coming
            .retain(|&(i, _)| run.yours(i) && run.status(i) == Status::Coming);
    }

    /// After the frame's keys, and before notes are dropped from the run: the notes got past
    /// since [`Self::before`] let their names fall.
    pub fn after(&mut self, run: &Run, time: f64) {
        self.falling.retain(|f| time - f.since < FALL);
        for (i, from) in self.coming.drain(..) {
            let outcome = match run.status(i) {
                Status::Coming => continue,
                Status::Hit if run.first_try_wrong(i) => Outcome::Retry,
                Status::Hit => Outcome::Hit,
                Status::Missed => Outcome::Missed,
            };
            if let Some(note) = run.song.notes.get(i) {
                self.falling.push(Falling {
                    name: note.spelled(),
                    outcome,
                    from,
                    since: time,
                });
            }
        }
    }

    /// Draws the names falling at `time`.
    pub fn draw(&self, painter: &Painter, time: f64) {
        let pal = crate::palette::of_painter(painter);
        for f in &self.falling {
            let t = time - f.since;
            if !(0.0..FALL).contains(&t) {
                continue;
            }
            painter.ctx().request_repaint();
            let (dx, dy, size, alpha) = motion(t);
            let colour = match f.outcome {
                Outcome::Hit => pal.good,
                Outcome::Retry => pal.fair,
                Outcome::Missed => pal.bad,
            };
            let name = crate::names::note(f.name);
            for (right, down) in [(-BOLD, 0.0), (BOLD, 0.0), (0.0, -BOLD), (0.0, BOLD)] {
                painter.text(
                    pos2(f.from.x + dx + right, f.from.y + dy + down),
                    Align2::CENTER_CENTER,
                    &name,
                    FontId::proportional(size),
                    colour.gamma_multiply(alpha),
                );
            }
        }
    }
}

/// A name `t` seconds into its fall: how far it is from its note's head (points, right and
/// down), its size, and how strong its colour is. It pops out below the head, hangs a moment
/// to be read, then drops, drifting right, the way the music is read.
fn motion(t: f64) -> (f32, f32, f32, f32) {
    #[expect(clippy::cast_possible_truncation, reason = "seconds of an animation")]
    #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
    let (t, all) = (t as f32, FALL as f32);
    let pop = (t / 0.12).clamp(0.0, 1.0);
    let down = 9.0f32.mul_add(t * t, 10.0f32.mul_add(t, 20.0 * pop));
    let size = 14.0f32.mul_add(pop, 14.0);
    let alpha = ((all - t) / 0.8).clamp(0.0, 1.0);
    (18.0 * t, down, size, alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use onezan_music::fingering::Hand;
    use onezan_music::song::{Note, Song};

    fn run() -> Run {
        // C4, F#4.
        let note = |key, letter, beat| Note {
            key,
            hand: Hand::Right,
            finger: None,
            beat,
            len: 1.0,
            velocity: 80,
            letter,
        };
        let mut run = Run::new(
            Song {
                notes: vec![note(60, 0, 0.0), note(66, 3, 1.0)],
                ..Song::default()
            },
            true,
        );
        run.ahead = true;
        run.start_now();
        run
    }

    fn frame(names: &mut NoteNames, run: &mut Run, keys: &[u8], time: f64) {
        names.drawn(vec![(0, pos2(10.0, 50.0)), (1, pos2(40.0, 45.0))]);
        run.look(time);
        names.before(run);
        for &k in keys {
            run.press(k, Some(80), 0.0, 60.0, time);
        }
        names.after(run, time);
    }

    #[test]
    fn a_note_got_past_drops_its_name_once_from_its_place() {
        let (mut names, mut run) = (NoteNames::default(), run());
        frame(&mut names, &mut run, &[], 1.0);
        assert!(names.falling.is_empty(), "nothing is given away before it is played");
        frame(&mut names, &mut run, &[60], 1.1);
        frame(&mut names, &mut run, &[], 1.2);
        let got: Vec<_> = names
            .falling
            .iter()
            .map(|f| (f.name.name(), f.outcome, f.from))
            .collect();
        assert_eq!(got, [("C".to_owned(), Outcome::Hit, pos2(10.0, 50.0))]);
        // A wrong key drops nothing; the right one after it, the name in the other colour.
        frame(&mut names, &mut run, &[64], 1.3);
        assert_eq!(names.falling.len(), 1);
        frame(&mut names, &mut run, &[66], 1.4);
        let last = names.falling.last().unwrap();
        assert_eq!((last.name.name(), last.outcome), ("F#".to_owned(), Outcome::Retry));
        // And they are gone once fallen.
        frame(&mut names, &mut run, &[], 1.5 + FALL);
        assert_eq!(names.falling, Vec::new());
    }

    #[test]
    fn notes_not_on_the_page_drop_nothing() {
        let (mut names, mut run) = (NoteNames::default(), run());
        names.drawn(vec![(0, pos2(10.0, 50.0))]);
        names.new_page();
        names.before(&run);
        run.press(60, Some(80), 0.0, 60.0, 1.0);
        names.after(&run, 1.0);
        assert_eq!(names.falling, Vec::new());
    }

    #[test]
    fn a_name_falls_and_fades() {
        let (start, middle, end) = (motion(0.0), motion(FALL / 2.0), motion(FALL));
        assert!(start.1 < middle.1 && middle.1 < end.1);
        assert!(middle.3 > 0.9, "still readable half way: {}", middle.3);
        assert!(end.3 < 0.01);
    }
}
