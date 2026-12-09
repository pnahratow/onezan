//! Free play: what is played, written down as it comes. Nothing is judged.
//!
//! A clock runs at the metronome's tempo. The falling-notes view shows the notes rising from
//! the keys, each as long as it was held, at that tempo's speed. The staff writes each note, or
//! each chord (notes struck within [`CHORD_SECS`] of each other), as a quarter note, one after
//! the other: no rests and no other lengths yet.

use crate::fingering::Hand;
use crate::song::{Note, Song};

/// Notes struck this close together are one chord on the staff.
const CHORD_SECS: f64 = 0.08;
/// Played notes kept for the rising view: far more beats than it ever shows.
const KEEP_BEATS: f64 = 120.0;
/// Quarters kept for the staff; past that the oldest half goes (whole bars of them).
const MOST_SLOTS: usize = 1024;
/// Middle C and up: the right hand, on the treble staff.
const MIDDLE_C: u8 = 60;
const VELOCITY: u8 = 80;

/// What has been played since free play started.
#[derive(Debug, Default)]
pub struct Take {
    /// The clock, in beats at the tempo of the moment.
    beat: f64,
    last_time: Option<f64>,
    /// Notes let go, as played: where they started and how long they were held, in beats.
    played: Vec<Note>,
    /// Keys down now, with the beat each went down.
    held: Vec<(u8, f64)>,
    /// The staff's quarters: when each began (in beats), and its keys.
    slots: Vec<(f64, Vec<u8>)>,
}

impl Take {
    /// The clock, in beats.
    #[must_use]
    pub const fn beat(&self) -> f64 {
        self.beat
    }

    /// Moves the clock on to `time` (seconds) at `bpm`.
    pub fn advance(&mut self, time: f64, bpm: f64) {
        // Real time, however long the frame: the notes keep their places.
        let dt = self.last_time.map_or(0.0, |t| (time - t).max(0.0));
        self.last_time = Some(time);
        self.beat += dt * bpm / 60.0;
        let gone = self.beat - KEEP_BEATS;
        self.played.retain(|n| n.beat + n.len >= gone);
    }

    /// `key` went down `ago` beats ago, at `bpm`.
    pub fn press(&mut self, key: u8, ago: f64, bpm: f64) {
        let at = self.beat - ago.max(0.0);
        // Struck again without a release between (a lost note-off): the first one ends here.
        self.release(key);
        self.held.push((key, at));
        let chord = CHORD_SECS * bpm / 60.0;
        match self.slots.last_mut() {
            Some((start, keys)) if at - *start <= chord => {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            _ => self.slots.push((at, vec![key])),
        }
        if self.slots.len() > MOST_SLOTS {
            self.slots.drain(..MOST_SLOTS / 2);
        }
    }

    /// Lets go of every key down that `down` no longer says is down.
    pub fn release_up(&mut self, down: impl Fn(u8) -> bool) {
        let up: Vec<u8> = self.held.iter().map(|&(k, _)| k).filter(|&k| !down(k)).collect();
        for key in up {
            self.release(key);
        }
    }

    fn release(&mut self, key: u8) {
        let Some(i) = self.held.iter().position(|&(k, _)| k == key) else {
            return;
        };
        let (_, at) = self.held.remove(i);
        self.played.push(note(key, at, self.beat - at));
    }

    /// The notes as played, the ones still down as long as they have been held so far: for
    /// the rising view at [`Take::beat`].
    #[must_use]
    pub fn rising(&self) -> Song {
        let mut notes = self.played.clone();
        notes.extend(self.held.iter().map(|&(key, at)| note(key, at, self.beat - at)));
        notes.sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.key.cmp(&b.key)));
        song(notes)
    }

    /// The notes as quarters, one beat each, on the grand staff.
    #[must_use]
    pub fn staff(&self) -> Song {
        let notes = self
            .slots
            .iter()
            .zip(0u32..)
            .flat_map(|((_, keys), i)| {
                let mut keys = keys.clone();
                keys.sort_unstable();
                keys.into_iter().map(move |k| note(k, f64::from(i), 1.0))
            })
            .collect();
        song(notes)
    }

    /// Where the next quarter goes on the staff, for its cursor.
    #[must_use]
    pub fn next_slot(&self) -> f64 {
        f64::from(u32::try_from(self.slots.len()).unwrap_or(u32::MAX))
    }

    /// Nothing played yet.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

fn note(key: u8, beat: f64, len: f64) -> Note {
    Note {
        key,
        hand: if key < MIDDLE_C { Hand::Left } else { Hand::Right },
        finger: None,
        beat,
        len,
        velocity: VELOCITY,
        letter: crate::chords::letter_of(key % 12, Some(0)),
    }
}

fn song(notes: Vec<Note>) -> Song {
    Song {
        name: "Free play".to_owned(),
        notes,
        bpm: None,
        key: None,
        per_beat: 1,
        breaks: Vec::new(),
        keys: Vec::new(),
        endless: true,
        grand: true,
        only: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays at 60 BPM (a beat a second): `key` down at `down`, up at `up` (seconds).
    fn play(take: &mut Take, events: &[(f64, u8, bool)]) {
        for &(time, key, down) in events {
            take.advance(time, 60.0);
            if down {
                take.press(key, 0.0, 60.0);
            } else {
                take.release_up(|k| k != key);
            }
        }
    }

    #[test]
    fn notes_rise_as_long_as_they_were_held() {
        let mut t = Take::default();
        play(&mut t, &[(0.0, 60, true), (1.5, 60, false), (2.0, 64, true)]);
        t.advance(3.0, 60.0);
        let s = t.rising();
        let got: Vec<(u8, f64, f64)> = s.notes.iter().map(|n| (n.key, n.beat, n.len)).collect();
        assert_eq!(
            got,
            vec![(60, 0.0, 1.5), (64, 2.0, 1.0)],
            "E4 still down: held a beat so far"
        );
        assert!((t.beat() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_staff_gets_a_quarter_for_each_note_or_chord() {
        let mut t = Take::default();
        // C4, then a C major chord struck within 50 ms, then G3 (left hand) much later.
        play(
            &mut t,
            &[
                (0.0, 60, true),
                (0.5, 64, true),
                (0.53, 67, true),
                (0.55, 60, true),
                (9.0, 55, true),
            ],
        );
        let s = t.staff();
        let got: Vec<(u8, f64, Hand)> = s.notes.iter().map(|n| (n.key, n.beat, n.hand)).collect();
        assert_eq!(
            got,
            vec![
                (60, 0.0, Hand::Right),
                (60, 1.0, Hand::Right),
                (64, 1.0, Hand::Right),
                (67, 1.0, Hand::Right),
                (55, 2.0, Hand::Left),
            ],
            "the long pause is not written"
        );
        assert!(s.notes.iter().all(|n| (n.len - 1.0).abs() < 1e-9));
        assert!((t.next_slot() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_note_struck_before_the_frame_starts_when_it_was_struck() {
        let mut t = Take::default();
        t.advance(0.0, 120.0);
        t.advance(1.0, 120.0);
        // Half a beat ago at 120 BPM: a quarter second.
        t.press(60, 0.5, 120.0);
        assert!((t.rising().notes[0].beat - 1.5).abs() < 1e-9);
    }

    #[test]
    fn a_long_take_keeps_what_is_shown() {
        let mut t = Take::default();
        for i in 0..3000u32 {
            let time = f64::from(i) * 0.5;
            t.advance(time, 60.0);
            t.press(60, 0.0, 60.0);
        }
        t.release_up(|_| false);
        assert!(t.staff().notes.len() <= MOST_SLOTS);
        assert!(t.rising().notes.iter().all(|n| n.beat >= t.beat() - KEEP_BEATS - 1.0));
    }
}
