//! The sight-reading trainer.
//!
//! It decides what to read next, so the player never has to plan the order of learning and can
//! trust that practising makes progress (the one idea taken from keybr.com; ROADMAP.md,
//! "Notation and sight reading"; docs/research/sight-reading.md).
//!
//! - **Items** are what is tracked: a note on its staff, written the way the key writes it
//!   ([`Item`]: "treble F#4 key" is F#4 read from the key signature, a different thing to read
//!   than an F#4 with its own sharp), graded apart on each [`Layer`]: how it was come to (after a
//!   step, a 3rd, ... or as a line's first note). A step is passed on the layer it teaches
//!   ([`Trainer::gate`]): right after a step can be the direction followed, not the note known.
//! - **Phrases** are what is read: short lines generated to read like music (one key and hand
//!   position, mostly steps, some skips, a motif now and then, ending on the key note), never a
//!   lone note, never the same line twice ([`Trainer::next_phrase`]).
//! - **Lessons** bring new material in the order method books and exam boards use
//!   ([`LESSONS`]): right hand in C position, steps then skips; the left hand; G and F
//!   positions; 4ths and 5ths; the whole staff; ledger lines; keys. A lesson's notes come in
//!   one at a time ([`unlocks`]), each once every note so far is secure.
//! - **On the beat**: a lesson's last step plays its notes with the click ([`Beat`]), at a tempo
//!   from the player's own waiting times, stepping up as lines go cleanly (research section
//!   10.3: waiting for new material, the click once it is secure).
//! - **Choosing**: a phrase is mostly the current lesson, sometimes an earlier one with the most
//!   to review; within it, weak and due notes come up more often, secure ones fill in.
//!
//! Everything is worked out from the attempts ([`Attempt`]), replayed in order when the trainer
//! starts ([`Trainer::new`]), so a better rule later also applies to the past.

use crate::fingering::Hand;
use crate::ladder::MARKINGS;
use crate::notation::Clef;
use crate::song::{Note, Song};
use std::collections::{HashMap, VecDeque};

/// An item is secure when, over its last attempts (at least [`SECURE_MIN`], up to
/// [`RECENT`]), the first key was right at least this often (14 of 16)...
pub const SECURE_RIGHT: f64 = 14.0 / 16.0;
/// ... and the median time to it (waiting) was at most this many seconds (Note Rush's four
/// stars; research section 10.3).
pub const SECURE_SECS: f64 = 1.5;
pub const SECURE_MIN: usize = 6;
/// Old mistakes leave the count after this many newer tries.
///
/// At 20 (and 90%), a player who had mixed up F and E early on got F right after a 3rd 21 times in a row and still waited about
/// 60 lines for the early misses to drop out (seen 2026-12-06).
pub const RECENT: usize = 16;

/// Waiting, a note that took longer than this (in seconds) was a pause, not slow reading: it
/// counts as right or wrong, but its time does not.
pub const PAUSE_SECS: f64 = 10.0;

/// Notes in a phrase: two bars of four.
pub const PHRASE: usize = 8;

/// How often a phrase comes from the current lesson rather than one to review.
pub const CURRENT_SHARE: f64 = 0.7;

/// Spaced repetition: after a good answer an item is due again after the interval of its new
/// box (minutes); a wrong or slow one drops it two boxes.
pub const BOX_MINUTES: [i64; 7] = [0, 2, 10, 60, 24 * 60, 3 * 24 * 60, 7 * 24 * 60];

/// On the beat: a line is clean with at least this share of its notes on time (7 of 8).
pub const BEAT_CLEAN: f64 = 7.0 / 8.0;
/// Clean lines in a row that move the click up a step (and missed lines in a row, down one).
pub const BEAT_STREAK: u32 = 2;
/// Steps up from where the click starts; clean there, the lesson is done.
pub const BEAT_STEPS: usize = 2;
/// The first click's beat is this much longer than the median time a note took waiting.
///
/// Waiting, the player reads the next note while still on this one, so the waiting time
/// flatters; with the click there is no such slack. Half the waiting speed asks only for keeping
/// going (seen 2026-12-06: at 1.25 a player reading 0.5 s a note got a click of 96 and kept up
/// with half the notes).
pub const BEAT_ROOM: f64 = 2.0;
/// The click starts no faster than this.
pub const BEAT_START_MAX: u32 = 72;

/// A lesson: one hand, one key, a set of notes and how far the melody may move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lesson {
    pub name: &'static str,
    pub hand: Hand,
    /// The key signature: sharps positive, flats negative.
    pub sig: i8,
    /// The key note, as a diatonic position (C4 = 28): phrases end on it.
    pub tonic: i32,
    /// The notes in the order they come in, as (diatonic position, alteration).
    pub notes: &'static [(i32, i8)],
    /// How many come in together at the start (the rest one at a time).
    pub start: usize,
    /// The largest move in steps (1 a step, 2 a 3rd, 4 a 5th), in the order they come in after
    /// all the notes: `[1, 2]` is steps first, then skips.
    pub moves: &'static [u8],
    /// A five-finger position: the note under the thumb (the first note gets its finger).
    pub thumb: Option<i32>,
}

/// Diatonic positions, C4 = 28.
const C2: i32 = 14;
const C3: i32 = 21;
const C4: i32 = 28;
const C5: i32 = 35;
const C6: i32 = 42;

/// The order of learning (research section 10.3, from the method books and the boards).
pub const LESSONS: [Lesson; 15] = [
    Lesson {
        name: "Right hand, C position",
        hand: Hand::Right,
        sig: 0,
        tonic: C4,
        notes: &[(C4, 0), (C4 + 1, 0), (C4 + 2, 0), (C4 + 3, 0), (C4 + 4, 0)],
        start: 3,
        moves: &[1, 2],
        thumb: Some(C4),
    },
    Lesson {
        name: "Left hand, C position",
        hand: Hand::Left,
        sig: 0,
        tonic: C3,
        notes: &[(C3, 0), (C3 + 1, 0), (C3 + 2, 0), (C3 + 3, 0), (C3 + 4, 0)],
        start: 3,
        moves: &[1, 2],
        thumb: Some(C3 + 4),
    },
    Lesson {
        name: "Right hand, G position",
        hand: Hand::Right,
        sig: 1,
        tonic: C4 + 4,
        notes: &[(C4 + 4, 0), (C4 + 5, 0), (C4 + 6, 0), (C5, 0), (C5 + 1, 0)],
        start: 3,
        moves: &[2],
        thumb: Some(C4 + 4),
    },
    Lesson {
        name: "Left hand, G position",
        hand: Hand::Left,
        sig: 1,
        tonic: C2 + 4,
        notes: &[(C3, 0), (C3 + 1, 0), (C2 + 6, 0), (C2 + 5, 0), (C2 + 4, 0)],
        start: 3,
        moves: &[2],
        thumb: Some(C3 + 1),
    },
    Lesson {
        name: "Right hand, F position",
        hand: Hand::Right,
        sig: -1,
        tonic: C4 + 3,
        notes: &[(C4 + 3, 0), (C4 + 4, 0), (C4 + 5, 0), (C4 + 6, -1), (C5, 0)],
        start: 3,
        moves: &[2],
        thumb: Some(C4 + 3),
    },
    Lesson {
        name: "Left hand, F position",
        hand: Hand::Left,
        sig: -1,
        tonic: C3 + 3,
        notes: &[(C3 + 3, 0), (C3 + 4, 0), (C3 + 5, 0), (C3 + 6, -1), (C4, 0)],
        start: 3,
        moves: &[2],
        thumb: Some(C4),
    },
    Lesson {
        name: "Right hand, C position, 4ths and 5ths",
        hand: Hand::Right,
        sig: 0,
        tonic: C4,
        notes: &[(C4, 0), (C4 + 1, 0), (C4 + 2, 0), (C4 + 3, 0), (C4 + 4, 0)],
        start: 5,
        moves: &[3, 4],
        thumb: Some(C4),
    },
    Lesson {
        name: "Left hand, C position, 4ths and 5ths",
        hand: Hand::Left,
        sig: 0,
        tonic: C3,
        notes: &[(C3, 0), (C3 + 1, 0), (C3 + 2, 0), (C3 + 3, 0), (C3 + 4, 0)],
        start: 5,
        moves: &[3, 4],
        thumb: Some(C3 + 4),
    },
    Lesson {
        name: "Right hand, the treble staff",
        hand: Hand::Right,
        sig: 0,
        tonic: C5,
        notes: &[
            (C4 + 4, 0),
            (C4 + 5, 0),
            (C4 + 6, 0),
            (C5, 0),
            (C5 + 1, 0),
            (C5 + 2, 0),
            (C5 + 3, 0),
            (C5 + 4, 0),
        ],
        start: 6,
        moves: &[2, 4],
        thumb: None,
    },
    Lesson {
        name: "Left hand, the bass staff",
        hand: Hand::Left,
        sig: 0,
        tonic: C3,
        notes: &[
            (C3 + 3, 0),
            (C3 + 4, 0),
            (C3 + 5, 0),
            (C3 + 6, 0),
            (C3, 0),
            (C2 + 6, 0),
            (C2 + 5, 0),
            (C2 + 4, 0),
        ],
        start: 6,
        moves: &[2, 4],
        thumb: None,
    },
    Lesson {
        name: "Right hand, ledger lines",
        hand: Hand::Right,
        sig: 0,
        tonic: C5,
        notes: &[
            (C5, 0),
            (C5 + 2, 0),
            (C5 + 4, 0),
            (C5 + 5, 0),
            (C5 + 6, 0),
            (C6, 0),
            (C4 + 6, 0),
            (C4 + 5, 0),
        ],
        start: 4,
        moves: &[2, 4],
        thumb: None,
    },
    Lesson {
        name: "Left hand, ledger lines",
        hand: Hand::Left,
        sig: 0,
        tonic: C3,
        notes: &[
            (C3, 0),
            (C3 + 2, 0),
            (C3 + 4, 0),
            (C2 + 3, 0),
            (C2 + 2, 0),
            (C4 + 1, 0),
            (C4 + 2, 0),
        ],
        start: 3,
        moves: &[2, 4],
        thumb: None,
    },
    Lesson {
        name: "Right hand, D major",
        hand: Hand::Right,
        sig: 2,
        tonic: C4 + 1,
        notes: &[(C4 + 1, 0), (C4 + 2, 0), (C4 + 4, 0), (C4 + 5, 0), (C4 + 3, 1)],
        start: 4,
        moves: &[2],
        thumb: Some(C4 + 1),
    },
    Lesson {
        name: "Left hand, D major",
        hand: Hand::Left,
        sig: 2,
        tonic: C3 + 1,
        notes: &[(C3 + 1, 0), (C3 + 2, 0), (C3 + 4, 0), (C3 + 5, 0), (C3 + 3, 1)],
        start: 4,
        moves: &[2],
        thumb: Some(C3 + 5),
    },
    Lesson {
        name: "Right hand, A minor with G#",
        hand: Hand::Right,
        sig: 0,
        tonic: C4 + 5,
        notes: &[(C4 + 5, 0), (C4 + 6, 0), (C5, 0), (C5 + 1, 0), (C5 + 2, 0), (C4 + 4, 1)],
        start: 5,
        moves: &[2],
        thumb: None,
    },
];

/// A step on the way: the lesson, how many of its notes are in, the largest move, and whether
/// it is played on the beat (with the click) rather than waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unlock {
    pub lesson: usize,
    pub notes: usize,
    pub moves: u8,
    pub beat: bool,
}

/// Every step through [`LESSONS`] in order: a lesson's first notes together, then one note at
/// a time, then each larger move, then all of it on the beat.
#[must_use]
pub fn unlocks() -> Vec<Unlock> {
    let mut out = Vec::new();
    for (lesson, l) in LESSONS.iter().enumerate() {
        let first_move = l.moves.first().copied().unwrap_or(1);
        for notes in l.start.min(l.notes.len())..=l.notes.len() {
            out.push(Unlock {
                lesson,
                notes,
                moves: first_move,
                beat: false,
            });
        }
        for &moves in l.moves.iter().skip(1) {
            out.push(Unlock {
                lesson,
                notes: l.notes.len(),
                moves,
                beat: false,
            });
        }
        out.push(Unlock {
            lesson,
            notes: l.notes.len(),
            moves: l.moves.last().copied().unwrap_or(1),
            beat: true,
        });
    }
    out
}

/// Where a lesson's step on the beat is: the click's tempo, as a step of the metronome
/// markings, and how the last lines went there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat {
    /// The tempo now and the one to finish at, as indices into [`MARKINGS`].
    rung: usize,
    goal: usize,
    /// Clean lines in a row, and missed lines in a row, at this tempo.
    pub clean: u32,
    pub missed: u32,
}

impl Beat {
    /// Starting from `median_secs`, the median time a note took waiting.
    fn start(median_secs: f64) -> Self {
        let want = 60.0 / (median_secs.max(0.1) * BEAT_ROOM);
        let top = MARKINGS.iter().rposition(|&m| m <= BEAT_START_MAX).unwrap_or(0);
        let rung = MARKINGS
            .iter()
            .rposition(|&m| f64::from(m) <= want)
            .unwrap_or(0)
            .min(top);
        Self {
            rung,
            goal: rung.saturating_add(BEAT_STEPS).min(MARKINGS.len().saturating_sub(1)),
            clean: 0,
            missed: 0,
        }
    }

    /// The click's tempo now.
    #[must_use]
    pub fn bpm(self) -> u32 {
        MARKINGS.get(self.rung).copied().unwrap_or(60)
    }

    /// The tempo that finishes the lesson, clean.
    #[must_use]
    pub fn goal_bpm(self) -> u32 {
        MARKINGS.get(self.goal).copied().unwrap_or(60)
    }

    /// Takes in a line: whether it was clean. Returns whether the lesson is done, and what
    /// changed, to say.
    fn line(&mut self, clean: bool) -> (bool, Option<News>) {
        if clean {
            self.missed = 0;
            self.clean = self.clean.saturating_add(1);
            if self.clean < BEAT_STREAK {
                return (false, None);
            }
            self.clean = 0;
            if self.rung >= self.goal {
                return (true, None);
            }
            self.rung = self.rung.saturating_add(1);
            return (false, Some(News::Faster(self.bpm())));
        }
        self.clean = 0;
        self.missed = self.missed.saturating_add(1);
        if self.missed < BEAT_STREAK || self.rung == 0 {
            return (false, None);
        }
        self.missed = 0;
        self.rung = self.rung.saturating_sub(1);
        (false, Some(News::Slower(self.bpm())))
    }
}

/// A step on, or a change of tempo, to tell the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// A new lesson begun (its index in [`LESSONS`]).
    Lesson(usize),
    /// A new note in the lesson.
    Note(Item),
    /// A larger move in the lesson: the largest now, in steps (2 a 3rd).
    Moves {
        moves: u8,
        lesson: usize,
    },
    /// The lesson now on the beat, the click at this tempo.
    Beat(u32),
    Faster(u32),
    Slower(u32),
}

/// How a line went: notes right (waiting: the first key; playing along: on time) of all, and
/// waiting, the median time a note took.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub right: usize,
    pub notes: usize,
    pub paced: bool,
    pub median_secs: Option<f64>,
}

impl Summary {
    #[must_use]
    pub fn of(attempts: &[Attempt]) -> Self {
        let paced = attempts.iter().any(|a| a.paced);
        Self {
            right: attempts.iter().filter(|a| a.correct).count(),
            notes: attempts.len(),
            paced,
            median_secs: (!paced)
                .then(|| median(attempts.iter().filter_map(|a| a.ms).collect()))
                .flatten()
                .map(|ms| ms / 1000.0),
        }
    }
}

/// What a step brings in, for the progress window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adds {
    /// A lesson's first notes, moving at most `moves`.
    Start { notes: Vec<Item>, moves: u8 },
    /// Notes coming in.
    Notes(Vec<Item>),
    /// A larger move: the largest now, in steps.
    Moves(u8),
    /// The lesson on the beat, with the click.
    Beat,
}

/// The index of `lesson` in [`LESSONS`].
#[must_use]
pub fn lesson_index(lesson: &Lesson) -> usize {
    LESSONS.iter().position(|l| l.name == lesson.name).unwrap_or(0)
}

/// What is tracked: a note on a staff, and how it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Item {
    pub clef: Clef,
    pub diatonic: i32,
    pub alter: i8,
    /// The alteration comes from the key signature (not from a sign before the note).
    pub from_key: bool,
}

/// A note's name, from its diatonic position (C4 = 28) and alteration: "F#4", "Bb3".
fn note_name(diatonic: i32, alter: i8) -> String {
    let letter = usize::try_from(diatonic.rem_euclid(7))
        .ok()
        .and_then(|l| LETTERS.get(l))
        .copied()
        .unwrap_or("?");
    let sign = match alter {
        1 => "#",
        -1 => "b",
        2 => "##",
        -2 => "bb",
        _ => "",
    };
    format!("{letter}{sign}{}", diatonic.div_euclid(7))
}

impl Lesson {
    /// The five-finger position the hand stays in for the lesson (assumed: the music never
    /// says), as the notes under the thumb and the little finger; none when the hand moves with
    /// the music and the fingering is the player's.
    #[must_use]
    pub fn position(&self) -> Option<(Item, Item)> {
        let thumb = self.thumb?;
        let little = match self.hand {
            Hand::Right => thumb.saturating_add(4),
            Hand::Left => thumb.saturating_sub(4),
        };
        // A note as the lesson plays it (with its alteration, if it has one).
        let at = |d: i32| {
            let alter = self.notes.iter().find(|n| n.0 == d).map_or(0, |n| n.1);
            item(self, d, alter)
        };
        Some((at(thumb), at(little)))
    }
}

/// The natural pitch class of each letter, C to B.
const NATURAL_PC: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const LETTERS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];

impl Item {
    /// Its id in the history: "treble C4", "treble F#4 key", "treble G#4 sign".
    #[must_use]
    pub fn id(self) -> String {
        let clef = match self.clef {
            Clef::Treble => "treble",
            Clef::Bass => "bass",
        };
        let how = match (self.alter, self.from_key) {
            (0, _) => "",
            (_, true) => " key",
            (_, false) => " sign",
        };
        format!("{clef} {}{how}", self.name())
    }

    /// Its name: "F#4", "Bb3".
    #[must_use]
    pub fn name(self) -> String {
        note_name(self.diatonic, self.alter)
    }

    fn letter(self) -> usize {
        usize::try_from(self.diatonic.rem_euclid(7)).unwrap_or(0)
    }

    /// The MIDI key.
    #[must_use]
    pub fn key(self) -> u8 {
        let natural = NATURAL_PC.get(self.letter()).copied().unwrap_or(0);
        let octave = self.diatonic.div_euclid(7).wrapping_add(1);
        let key = octave
            .wrapping_mul(12)
            .wrapping_add(natural)
            .wrapping_add(i32::from(self.alter));
        u8::try_from(key.clamp(0, 127)).unwrap_or(60)
    }
}

/// How a note was come to: the move into it by size (up and down alike), or from no note.
///
/// A note read right after a step may only be the direction followed (one up, one down); a
/// larger move asks which note it is, and from no note before it there is nothing to go by. So
/// a note is graded apart for each, and a step is passed on the layer it teaches
/// ([`Trainer::gate`]): every note secure after a 3rd for skips, after a 5th for 5ths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    /// After a step, or the same note again.
    Step,
    Third,
    Fourth,
    Fifth,
    /// After a 6th or more.
    Wide,
    /// With no note before it: a line's first note.
    First,
}

/// Every layer, easiest first.
pub const LAYERS: [Layer; 6] = [
    Layer::Step,
    Layer::Third,
    Layer::Fourth,
    Layer::Fifth,
    Layer::Wide,
    Layer::First,
];

impl Layer {
    /// The layer of a move of `size` diatonic steps (0 the same note, 1 a step, 2 a 3rd).
    #[must_use]
    pub const fn of_move(size: u32) -> Self {
        match size {
            0 | 1 => Self::Step,
            2 => Self::Third,
            3 => Self::Fourth,
            4 => Self::Fifth,
            _ => Self::Wide,
        }
    }

    /// Its place in [`LAYERS`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Step => 0,
            Self::Third => 1,
            Self::Fourth => 2,
            Self::Fifth => 3,
            Self::Wide => 4,
            Self::First => 5,
        }
    }
}

/// The diatonic position (C4 = 28) of the note an item id names ("treble F#4 key" is F4's).
fn diatonic_of(id: &str) -> Option<i32> {
    let name = id.split(' ').nth(1)?;
    let letter = LETTERS.iter().position(|l| name.starts_with(l))?;
    let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit() && c != '-');
    let octave: i32 = digits.parse().ok()?;
    octave.checked_mul(7)?.checked_add(i32::try_from(letter).ok()?)
}

/// The layer of each of `attempts` (one phrase's, in order): by the move from the note before.
fn layers_of(attempts: &[Attempt]) -> Vec<Layer> {
    let pos: Vec<Option<i32>> = attempts.iter().map(|a| diatonic_of(&a.item)).collect();
    (0..pos.len())
        .map(|i| {
            let before = i.checked_sub(1).and_then(|j| pos.get(j).copied().flatten());
            match (before, pos.get(i).copied().flatten()) {
                (Some(b), Some(p)) => Layer::of_move(p.abs_diff(b)),
                _ => Layer::First,
            }
        })
        .collect()
}

/// One attempt at a note, as kept in the history.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    /// When, in ms since 1970.
    pub t_ms: i64,
    /// The item's id ([`Item::id`]).
    pub item: String,
    /// The phrase it was in (its number, from 1, in the trainer's count).
    pub phrase: i64,
    /// Played along with the metronome (not waiting).
    pub paced: bool,
    /// The first key was right (waiting), or it was played on time (paced).
    pub correct: bool,
    /// Waiting: the time to the first key, in ms. Paced: how far from the beat, in ms.
    pub ms: Option<f64>,
    /// The first key played, when it was a wrong one.
    pub wrong_key: Option<u8>,
}

/// How an item has gone.
#[derive(Debug, Clone, Default, PartialEq)]
struct Stats {
    /// The last attempts: right or not, and the time to the first key (waiting).
    recent: VecDeque<(bool, Option<f64>)>,
    attempts: u32,
    /// The spaced-repetition box (see [`BOX_MINUTES`]) and when it is due again.
    level: usize,
    due_ms: i64,
}

impl Stats {
    fn add(&mut self, a: &Attempt) {
        // A pause is not slow reading: its time is left out.
        let secs = (!a.paced)
            .then_some(())
            .and(a.ms)
            .map(|ms| ms / 1000.0)
            .filter(|s| *s <= PAUSE_SECS);
        self.recent.push_back((a.correct, secs));
        while self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        self.attempts = self.attempts.saturating_add(1);
        let good = a.correct && secs.is_none_or(|s| s <= SECURE_SECS);
        // Up a box only for a good answer once due (many in a row in one sitting are one
        // review, not a week's); a wrong or slow one drops it at any time.
        self.level = match (good, a.t_ms >= self.due_ms) {
            (true, true) => self.level.saturating_add(1).min(BOX_MINUTES.len().saturating_sub(1)),
            (true, false) => return,
            (false, _) => self.level.saturating_sub(2),
        };
        let minutes = BOX_MINUTES.get(self.level).copied().unwrap_or(0);
        self.due_ms = a.t_ms.saturating_add(minutes.saturating_mul(60_000));
    }

    /// How often the first key was right lately, 0 to 1.
    fn right(&self) -> f64 {
        let n = self.recent.len();
        if n == 0 {
            return 0.0;
        }
        let right = self.recent.iter().filter(|(c, _)| *c).count();
        ratio(right, n)
    }

    /// The median time to the first key lately, in seconds (waiting attempts).
    fn median_secs(&self) -> Option<f64> {
        median(self.recent.iter().filter_map(|&(_, t)| t).collect())
    }

    fn secure(&self) -> bool {
        self.recent.len() >= SECURE_MIN
            && self.right() >= SECURE_RIGHT
            && self.median_secs().is_none_or(|s| s <= SECURE_SECS)
    }

    /// Due for review, or no longer secure.
    fn wants_review(&self, now_ms: i64) -> bool {
        now_ms >= self.due_ms || !self.secure()
    }

    /// How much it needs practice, 0 (secure and not due) to about 2.
    fn need(&self, now_ms: i64) -> f64 {
        if self.recent.is_empty() {
            return 1.5;
        }
        // As weak as its bar is empty: wrong, slow, or tried too few times to tell.
        let weak = 1.0 - self.strength();
        let due = if now_ms >= self.due_ms { 0.5 } else { 0.0 };
        weak + due
    }

    /// How strong it is, 0 to 1, for the progress strip.
    fn strength(&self) -> f64 {
        // No times (played along, where on time is fast enough): speed is not in question.
        let speed = self.median_secs().map_or(1.0, |s| (SECURE_SECS / s).min(1.0));
        let filled = ratio(self.recent.len().min(SECURE_MIN), SECURE_MIN);
        self.right() * speed * filled
    }
}

/// The middle value (the upper one of an even count), if any.
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// `a / b` as a float.
fn ratio(a: usize, b: usize) -> f64 {
    let a = f64::from(u32::try_from(a).unwrap_or(u32::MAX));
    let b = f64::from(u32::try_from(b).unwrap_or(u32::MAX).max(1));
    a / b
}

/// A small random number generator (`SplitMix64`): phrases need variety, not cryptography.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to 1.
    fn unit(&mut self) -> f64 {
        let bits = u32::try_from(self.next() >> 40).unwrap_or(0);
        f64::from(bits) / f64::from(1u32 << 24)
    }

    /// An index picked with the given weights (none positive: the first).
    fn pick(&mut self, weights: &[f64]) -> usize {
        let total: f64 = weights.iter().filter(|w| **w > 0.0).sum();
        if total <= 0.0 {
            return 0;
        }
        let mut r = self.unit() * total;
        for (i, &w) in weights.iter().enumerate() {
            if w <= 0.0 {
                continue;
            }
            if r < w {
                return i;
            }
            r -= w;
        }
        weights.iter().rposition(|w| *w > 0.0).unwrap_or(0)
    }
}

/// A phrase to read: its lesson, its notes as items, and the song notes to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Phrase {
    /// Its number, from 1.
    pub number: i64,
    pub lesson: usize,
    pub items: Vec<Item>,
    pub notes: Vec<Note>,
    pub sig: i8,
    /// An item that is new in it (it comes in now), if any.
    pub new: Option<Item>,
}

/// The trainer: where the player is, and how every item has gone.
pub struct Trainer {
    stats: HashMap<String, Stats>,
    unlocks: Vec<Unlock>,
    /// How far through [`unlocks`] the player is.
    level: usize,
    /// When each step after the first was reached (ms since 1970), and the phrase that did it,
    /// in order.
    reached: Vec<(i64, i64)>,
    phrases: i64,
    /// The last phrases' notes, so none comes twice.
    recent: VecDeque<Vec<i32>>,
    rng: Rng,
    /// Notes read, all told and since `today_from` (ms since 1970).
    pub total_notes: u64,
    pub today_notes: u64,
    today_from: i64,
    /// Phrases read (judged), all told.
    read_phrases: u64,
    /// At a lesson's step on the beat: where it is.
    beat: Option<Beat>,
    /// How each note has gone on each layer ([`Layer`]): what the steps are passed on and the
    /// review times kept by. (`stats` is the note on all layers together.)
    layers: HashMap<(String, Layer), Stats>,
}

impl Trainer {
    /// The trainer after the history `attempts` (in the order played), with `today_from` the
    /// start of today (ms since 1970).
    #[must_use]
    pub fn new(attempts: &[Attempt], today_from: i64, seed: u64) -> Self {
        let mut t = Self {
            stats: HashMap::new(),
            unlocks: unlocks(),
            level: 0,
            reached: Vec::new(),
            phrases: 0,
            recent: VecDeque::new(),
            rng: Rng::new(seed),
            total_notes: 0,
            today_notes: 0,
            today_from,
            read_phrases: 0,
            beat: None,
            layers: HashMap::new(),
        };
        for phrase in attempts.chunk_by(|a, b| a.phrase == b.phrase) {
            t.record(phrase);
            t.phrases = phrase.iter().fold(t.phrases, |n, a| n.max(a.phrase));
        }
        t
    }

    /// The step the player is at.
    #[must_use]
    pub fn unlock(&self) -> Unlock {
        self.unlocks.get(self.level).copied().unwrap_or(Unlock {
            lesson: 0,
            notes: 3,
            moves: 1,
            beat: false,
        })
    }

    /// At a lesson's step on the beat: the click's tempo and how the lines go.
    #[must_use]
    pub const fn beat(&self) -> Option<Beat> {
        self.beat
    }

    /// The median time a note of the current step took, waiting (its items' recent attempts).
    fn waiting_median(&self) -> Option<f64> {
        let u = self.unlock();
        median(
            Self::items(self.lesson(), u.notes)
                .iter()
                .filter_map(|it| self.stats.get(&it.id()))
                .flat_map(|s| s.recent.iter().filter_map(|&(_, t)| t))
                .collect(),
        )
    }

    #[must_use]
    pub fn lesson(&self) -> &'static Lesson {
        LESSONS.get(self.unlock().lesson).unwrap_or(&LESSONS[0])
    }

    /// The items of `lesson` (its first `notes` notes).
    fn items(lesson: &Lesson, notes: usize) -> Vec<Item> {
        lesson
            .notes
            .iter()
            .take(notes)
            .map(|&(diatonic, alter)| item(lesson, diatonic, alter))
            .collect()
    }

    /// The items of the step the player is at, each on the layer the step is passed on, with how
    /// strong it is there (0 to 1) and whether it is secure.
    #[must_use]
    pub fn current_items(&self) -> Vec<(Item, Layer, f64, bool)> {
        Self::gate(self.unlock())
            .into_iter()
            .map(|(it, layer)| {
                let s = self.on_layer(it, layer);
                (it, layer, s.map_or(0.0, Stats::strength), s.is_some_and(Stats::secure))
            })
            .collect()
    }

    /// How `it` has gone on `layer`.
    fn on_layer(&self, it: Item, layer: Layer) -> Option<&Stats> {
        self.layers.get(&(it.id(), layer))
    }

    /// What step `u` is passed on: each of its notes on the largest layer the step teaches that
    /// the note can be come to by from the step's other notes (in C position only C and G are
    /// a 5th apart, so at 5ths D and F are passed on 4ths, E on 3rds).
    #[must_use]
    pub fn gate(u: Unlock) -> Vec<(Item, Layer)> {
        let lesson = LESSONS.get(u.lesson).unwrap_or(&LESSONS[0]);
        let items = Self::items(lesson, u.notes);
        let most = u32::from(u.moves.max(1));
        items
            .iter()
            .map(|it| {
                let reach = items
                    .iter()
                    .map(|o| o.diatonic.abs_diff(it.diatonic))
                    .filter(|d| *d <= most)
                    .max()
                    .unwrap_or(1);
                (*it, Layer::of_move(reach))
            })
            .collect()
    }

    /// Takes in a phrase's attempts: each item's stats, the count of notes read, and the next
    /// step once every item of this one is secure. Returns the step's lesson name and the new
    /// note when the player moved on.
    pub fn record(&mut self, attempts: &[Attempt]) -> Option<News> {
        if !attempts.is_empty() {
            self.read_phrases = self.read_phrases.saturating_add(1);
        }
        for (a, layer) in attempts.iter().zip(layers_of(attempts)) {
            self.stats.entry(a.item.clone()).or_default().add(a);
            self.layers.entry((a.item.clone(), layer)).or_default().add(a);
            self.total_notes = self.total_notes.saturating_add(1);
            if a.t_ms >= self.today_from {
                self.today_notes = self.today_notes.saturating_add(1);
            }
        }
        let u = self.unlock();
        let items = Self::items(self.lesson(), u.notes);
        // A history from before a rule existed (lessons ending on the beat, steps passed on
        // their layer) went on to later lessons' notes, which the trainer does not offer before
        // the step is passed: the step stays passed.
        let known = Self::known(u.lesson);
        if attempts.iter().any(|a| !known.contains(&a.item)) {
            return self.advance(u, attempts);
        }
        let advance = if u.beat {
            // On the beat: lines of this lesson played with the click count, nothing else.
            let ids: Vec<String> = items.iter().map(|it| it.id()).collect();
            let counts = !attempts.is_empty() && attempts.iter().all(|a| a.paced && ids.contains(&a.item));
            let beat = self.beat.get_or_insert_with(|| Beat::start(SECURE_SECS));
            if !counts {
                return None;
            }
            let on_time = attempts.iter().filter(|a| a.correct).count();
            let clean = ratio(on_time, attempts.len()) >= BEAT_CLEAN;
            let (done, say) = beat.line(clean);
            if !done {
                return say;
            }
            true
        } else {
            Self::gate(u)
                .into_iter()
                .all(|(it, layer)| self.on_layer(it, layer).is_some_and(Stats::secure))
        };
        if !advance {
            return None;
        }
        self.advance(u, attempts)
    }

    /// Every note of the lessons up to `lesson`, as ids.
    fn known(lesson: usize) -> Vec<String> {
        LESSONS
            .iter()
            .take(lesson.saturating_add(1))
            .flat_map(|l| Self::items(l, l.notes.len()))
            .map(Item::id)
            .collect()
    }

    /// Moves on from step `u` after `attempts` (the last step stays). Returns what to say.
    fn advance(&mut self, u: Unlock, attempts: &[Attempt]) -> Option<News> {
        if self.level.saturating_add(1) >= self.unlocks.len() {
            return None;
        }
        self.level = self.level.saturating_add(1);
        self.reached
            .push(attempts.last().map_or((0, 0), |a| (a.t_ms, a.phrase)));
        let next = self.unlock();
        let lesson = self.lesson();
        self.beat = next
            .beat
            .then(|| Beat::start(self.waiting_median().unwrap_or(SECURE_SECS)));
        if let Some(b) = self.beat {
            return Some(News::Beat(b.bpm()));
        }
        Some(if next.lesson != u.lesson {
            News::Lesson(next.lesson)
        } else if next.notes > u.notes {
            let n = lesson.notes.get(next.notes.saturating_sub(1)).copied();
            n.map_or(News::Lesson(next.lesson), |(d, a)| News::Note(item(lesson, d, a)))
        } else {
            News::Moves {
                moves: next.moves,
                lesson: next.lesson,
            }
        })
    }

    /// The last phrase read before `lesson` (an index into [`LESSONS`]) began: a history without
    /// the phrases after it is back at the lesson's beginning. 0 for the first lesson (phrases
    /// count from 1); `None` when the lesson was not reached.
    #[must_use]
    pub fn last_phrase_before(&self, lesson: usize) -> Option<i64> {
        let step = self.unlocks.iter().position(|u| u.lesson == lesson)?;
        step.checked_sub(1)
            .map_or(Some(0), |before| self.reached.get(before).map(|r| r.1))
    }

    /// Where the player is and why, for the progress window, at `now_ms`.
    #[must_use]
    pub fn report(&self, now_ms: i64) -> Report {
        let gate = Self::gate(self.unlock());
        let row = |it: &Item, layer: Layer, lesson: &'static Lesson| {
            let s = self.on_layer(*it, layer);
            ItemRow {
                name: it.name(),
                item: *it,
                clef: it.clef,
                layer,
                lesson: lesson_index(lesson),
                in_step: gate.contains(&(*it, layer)),
                tries: s.map_or(0, |s| s.attempts),
                counted: s.map_or(0, |s| s.recent.len()),
                right: s.map(Stats::right),
                median_secs: s.and_then(Stats::median_secs),
                strength: s.map_or(0.0, Stats::strength),
                secure: s.is_some_and(Stats::secure),
                level: s.map_or(0, |s| s.level),
                due_in_ms: s.map(|s| s.due_ms.saturating_sub(now_ms)),
                weight: pick_weight(s.map_or(1.5, |s| s.need(now_ms))),
            }
        };
        // What the step is passed on first, then every note tried on every layer, in the order
        // of learning.
        let mut items: Vec<ItemRow> = gate.iter().map(|&(it, layer)| row(&it, layer, self.lesson())).collect();
        let mut seen = gate.clone();
        for lesson in &LESSONS {
            for it in Self::items(lesson, lesson.notes.len()) {
                for layer in LAYERS {
                    if !seen.contains(&(it, layer)) && self.on_layer(it, layer).is_some() {
                        items.push(row(&it, layer, lesson));
                        seen.push((it, layer));
                    }
                }
            }
        }
        let steps = self
            .unlocks
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let lesson = LESSONS.get(step.lesson).unwrap_or(&LESSONS[0]);
                let before = i.checked_sub(1).and_then(|j| self.unlocks.get(j));
                StepRow {
                    lesson: lesson_index(lesson),
                    adds: adds(before, step),
                    reached_ms: i.checked_sub(1).and_then(|j| self.reached.get(j)).map(|r| r.0),
                }
            })
            .collect();
        Report {
            level: self.level,
            steps,
            items,
            total_notes: self.total_notes,
            today_notes: self.today_notes,
            phrases: self.read_phrases,
            beat: self.beat,
        }
    }

    /// Picks the lesson for the next phrase: mostly the current one; sometimes an earlier one,
    /// the one most in need of practice.
    fn pick_lesson(&mut self, now_ms: i64) -> Unlock {
        let current = self.unlock();
        // A lesson just begun is read without interruption until its first new note comes in.
        let first_step = self
            .level
            .checked_sub(1)
            .and_then(|l| self.unlocks.get(l))
            .is_none_or(|before| before.lesson != current.lesson);
        // On the beat, the lesson's own notes only.
        if first_step || current.beat || self.rng.unit() < CURRENT_SHARE {
            return current;
        }
        // Earlier lessons, as far as they went: the last step reached in each.
        let mut earlier: Vec<Unlock> = Vec::new();
        for u in self.unlocks.iter().take(self.level) {
            if u.lesson == current.lesson {
                continue;
            }
            if let Some(e) = earlier.iter_mut().find(|e| e.lesson == u.lesson) {
                *e = *u;
            } else {
                earlier.push(*u);
            }
        }
        // Only those with a note due for review or gone weak: a lesson known well stays away
        // until its review time comes round.
        // Each on the layers it was passed on.
        earlier.retain(|u| {
            Self::gate(*u)
                .into_iter()
                .any(|(it, layer)| self.on_layer(it, layer).is_some_and(|s| s.wants_review(now_ms)))
        });
        let needs: Vec<f64> = earlier
            .iter()
            .map(|u| {
                Self::gate(*u)
                    .into_iter()
                    .map(|(it, layer)| self.on_layer(it, layer).map_or(1.5, |s| s.need(now_ms)))
                    .sum::<f64>()
            })
            .collect();
        if earlier.is_empty() {
            return current;
        }
        let i = self.rng.pick(&needs);
        earlier.get(i).copied().unwrap_or(current)
    }

    /// The next phrase to read, starting at song beat `beat`, at `now_ms`.
    pub fn next_phrase(&mut self, beat: f64, now_ms: i64) -> Phrase {
        let u = self.pick_lesson(now_ms);
        let lesson = LESSONS.get(u.lesson).unwrap_or(&LESSONS[0]);
        let items = Self::items(lesson, u.notes);
        // How much each note needs practice on each layer: a note weak after a 3rd is picked
        // more after a 3rd, not just more.
        let needs: Vec<[f64; LAYERS.len()]> = items
            .iter()
            .map(|&it| LAYERS.map(|layer| self.on_layer(it, layer).map_or(1.5, |s| s.need(now_ms))))
            .collect();
        // What the step waits for, at the step itself: each note not yet secure on the layer the
        // step is passed on, by how weak it is there.
        let gate = if u == self.unlock() { Self::gate(u) } else { Vec::new() };
        let waits: Vec<[f64; LAYERS.len()]> = items
            .iter()
            .map(|&it| {
                LAYERS.map(|layer| {
                    let waited = gate.contains(&(it, layer));
                    let s = self.on_layer(it, layer);
                    if !waited || s.is_some_and(Stats::secure) {
                        return 0.0;
                    }
                    1.0 - s.map_or(0.0, Stats::strength)
                })
            })
            .collect();
        // A note that is new now (barely tried) comes up at least twice.
        let new = items
            .iter()
            .position(|it| self.stats.get(&it.id()).is_none_or(|s| s.attempts < 3))
            .filter(|_| u.notes > lesson.start.min(lesson.notes.len()) || u.lesson > 0);
        let mut chosen: Option<Vec<usize>> = None;
        for _ in 0..30 {
            let line = generate(lesson, &items, &needs, &waits, u.moves, &mut self.rng);
            let pitches: Vec<i32> = line
                .iter()
                .filter_map(|&i| items.get(i))
                .map(|it| it.diatonic)
                .collect();
            let fresh = !self.recent.contains(&pitches);
            let has_new = new.is_none_or(|n| line.iter().filter(|&&i| i == n).count() >= 2);
            if fresh && has_new {
                chosen = Some(line);
                break;
            }
            if chosen.is_none() && fresh {
                chosen = Some(line);
            }
        }
        let line = chosen.unwrap_or_else(|| generate(lesson, &items, &needs, &waits, u.moves, &mut self.rng));
        let phrase_items: Vec<Item> = line.iter().filter_map(|&i| items.get(i).copied()).collect();
        self.recent
            .push_back(phrase_items.iter().map(|it| it.diatonic).collect());
        while self.recent.len() > 50 {
            self.recent.pop_front();
        }
        self.phrases = self.phrases.saturating_add(1);
        let notes = phrase_items
            .iter()
            .enumerate()
            .map(|(i, it)| Note {
                key: it.key(),
                hand: lesson.hand,
                // The first note's finger, until the note is known.
                finger: (i == 0 && self.stats.get(&it.id()).is_none_or(|s| !s.secure()))
                    .then(|| finger(lesson, it.diatonic))
                    .flatten(),
                beat: beat + f64::from(u32::try_from(i).unwrap_or(0)),
                len: 1.0,
                velocity: 80,
                letter: u8::try_from(it.diatonic.rem_euclid(7)).unwrap_or(0),
            })
            .collect();
        Phrase {
            number: self.phrases,
            lesson: u.lesson,
            new: new.and_then(|n| items.get(n).copied()),
            items: phrase_items,
            notes,
            sig: lesson.sig,
        }
    }
}

/// What a step brings in after `before`: a lesson's first notes and moves, notes, or a larger
/// move.
fn adds(before: Option<&Unlock>, step: &Unlock) -> Adds {
    let lesson = LESSONS.get(step.lesson).unwrap_or(&LESSONS[0]);
    let notes = |from: usize| -> Vec<Item> {
        lesson
            .notes
            .iter()
            .take(step.notes)
            .skip(from)
            .map(|&(d, a)| item(lesson, d, a))
            .collect()
    };
    if step.beat {
        return Adds::Beat;
    }
    match before {
        Some(b) if b.lesson == step.lesson && step.notes > b.notes => Adds::Notes(notes(b.notes)),
        Some(b) if b.lesson == step.lesson => Adds::Moves(step.moves),
        _ => Adds::Start {
            notes: notes(0),
            moves: step.moves,
        },
    }
}

/// What the progress window shows: where the player is, how each note stands against the
/// rules that decide what comes next, and the way through the lessons.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The step the player is at, an index into `steps`.
    pub level: usize,
    pub steps: Vec<StepRow>,
    /// What the current step is passed on first, then every note tried on every layer.
    pub items: Vec<ItemRow>,
    pub total_notes: u64,
    pub today_notes: u64,
    /// Phrases read.
    pub phrases: u64,
    /// At a step on the beat: where it is.
    pub beat: Option<Beat>,
}

/// A step on the way through the lessons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRow {
    /// Its lesson's index in [`LESSONS`].
    pub lesson: usize,
    /// What it brings in.
    pub adds: Adds,
    /// When it was reached (none: the first step, or not yet).
    pub reached_ms: Option<i64>,
}

/// A note on a layer, and how it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemRow {
    /// Its English name ("F#4"), the same for the same note.
    pub name: String,
    pub item: Item,
    pub clef: Clef,
    pub layer: Layer,
    /// Its lesson's index in [`LESSONS`].
    pub lesson: usize,
    /// The current step is passed on it: the next step waits for it to be secure.
    pub in_step: bool,
    /// Attempts all told, and how many of the last count ([`RECENT`] at most).
    pub tries: u32,
    pub counted: usize,
    /// First key right (or on time), over the counted attempts.
    pub right: Option<f64>,
    /// The median time to the first key, waiting.
    pub median_secs: Option<f64>,
    pub strength: f64,
    pub secure: bool,
    /// The spaced-repetition box ([`BOX_MINUTES`]), and when it is due (negative: overdue).
    pub level: usize,
    pub due_in_ms: Option<i64>,
    /// How much phrases pick it, against other notes ([`pick_weight`]).
    pub weight: f64,
}

/// A day of sight reading, for the progress window.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// The local date, "2026-12-02".
    pub date: String,
    /// Notes read waiting, and how many of them with the first key right; their median time.
    pub waiting: u32,
    pub right: u32,
    pub median_secs: Option<f64>,
    /// Notes played along, and how many on time.
    pub paced: u32,
    pub on_time: u32,
}

/// One note read, as the history gives it for [`days`].
pub struct DayNote {
    pub date: String,
    pub paced: bool,
    pub correct: bool,
    /// Waiting: the time to the first key.
    pub ms: Option<f64>,
}

/// The notes read, a day each, newest first (`notes` in any order).
pub fn days(notes: impl IntoIterator<Item = DayNote>) -> Vec<Day> {
    let mut by_date: std::collections::BTreeMap<String, (Day, Vec<f64>)> = std::collections::BTreeMap::new();
    for n in notes {
        let (day, times) = by_date.entry(n.date.clone()).or_insert_with(|| {
            (
                Day {
                    date: n.date,
                    waiting: 0,
                    right: 0,
                    median_secs: None,
                    paced: 0,
                    on_time: 0,
                },
                Vec::new(),
            )
        });
        if n.paced {
            day.paced = day.paced.saturating_add(1);
            day.on_time = day.on_time.saturating_add(u32::from(n.correct));
        } else {
            day.waiting = day.waiting.saturating_add(1);
            day.right = day.right.saturating_add(u32::from(n.correct));
            times.extend(n.ms.map(|ms| ms / 1000.0));
        }
    }
    by_date
        .into_values()
        .rev()
        .map(|(mut day, times)| {
            day.median_secs = median(times);
            day
        })
        .collect()
}

/// How much a note with this `need` (0 to about 2) is picked for a phrase, against others: a
/// secure note still comes up, the weakest about seven times as often.
const fn pick_weight(need: f64) -> f64 {
    need.mul_add(3.0, 1.0)
}

/// How much more a note is picked for leading into a weak move, against [`pick_weight`]'s 3:
/// enough to bring the move up more often, not so much that lines circle round it.
const LEAD_IN: f64 = 3.0;

/// The item for a note of `lesson`.
fn item(lesson: &Lesson, diatonic: i32, alter: i8) -> Item {
    let clef = match lesson.hand {
        Hand::Right => Clef::Treble,
        Hand::Left => Clef::Bass,
    };
    let letter = u8::try_from(diatonic.rem_euclid(7)).unwrap_or(0);
    Item {
        clef,
        diatonic,
        alter,
        from_key: alter != 0 && crate::notation::signature_alter(letter, lesson.sig) == alter,
    }
}

/// The finger for `diatonic` in a five-finger position.
fn finger(lesson: &Lesson, diatonic: i32) -> Option<u8> {
    let thumb = lesson.thumb?;
    let f = match lesson.hand {
        Hand::Right => diatonic.wrapping_sub(thumb).wrapping_add(1),
        Hand::Left => thumb.wrapping_sub(diatonic).wrapping_add(1),
    };
    u8::try_from(f).ok().filter(|f| (1..=5).contains(f))
}

/// A phrase of [`PHRASE`] notes from `items` (indices into it), moving at most `moves` steps:
/// starting on the key note or a note of its chord, mostly steps, some skips, back by step after
/// a leap, now and then the first bar's shape again a step away, ending on the key note. Items
/// with more `needs` on a layer ([`Layer`], by index) come up more that way: as the first note,
/// or after a move of that size.
fn generate(
    lesson: &Lesson,
    items: &[Item],
    needs: &[[f64; LAYERS.len()]],
    waits: &[[f64; LAYERS.len()]],
    moves: u8,
    rng: &mut Rng,
) -> Vec<usize> {
    let max = i32::from(moves.max(1));
    let pos = |i: usize| items.get(i).map_or(0, |it| it.diatonic);
    let need = |i: usize, layer: Layer| needs.get(i).and_then(|n| n.get(layer.index())).copied().unwrap_or(1.0);
    let tonic = items.iter().position(|it| it.diatonic == lesson.tonic);
    // The start: mostly the key note, its 3rd or 5th; a note weak as a line's first note more.
    let starts: Vec<f64> = (0..items.len())
        .map(|i| {
            let from_tonic = pos(i).wrapping_sub(lesson.tonic).rem_euclid(7);
            let chord = if [0, 2, 4].contains(&from_tonic) { 1.0 } else { 0.25 };
            chord * pick_weight(need(i, Layer::First))
        })
        .collect();
    let start = rng.pick(&starts);
    // Whether note `i`, as the `n`th, leaves the key note in reach in the notes left.
    let ends_well = |i: usize, n: usize| {
        let left = u32::try_from(PHRASE.saturating_sub(1).saturating_sub(n)).unwrap_or(0);
        let reach = max.unsigned_abs().saturating_mul(left);
        tonic.is_none_or(|t| pos(i).abs_diff(pos(t)) <= reach)
    };
    // A note the step waits for after one move (F after a 3rd, from D) comes up that way only
    // when the line happens to be on the note before. So a note that leads into such a move is
    // picked a little more too: the move turns up more often in the course of a line, never as
    // a drill the player would spot. (Steps come up plenty as it is.)
    let lead_in = |i: usize| {
        let ahead = (0..items.len())
            .filter_map(|j| {
                let size = pos(j).abs_diff(pos(i));
                let layer = Layer::of_move(size);
                (size <= max.unsigned_abs() && layer != Layer::Step)
                    .then(|| waits.get(j).and_then(|w| w.get(layer.index())).copied().unwrap_or(0.0))
            })
            .fold(0.0, f64::max);
        ahead.mul_add(LEAD_IN, 1.0)
    };
    let mut line = vec![start];
    let sequence = rng.unit() < 0.35;
    for n in 1..PHRASE {
        let Some(&prev) = line.last() else { break };
        // The last note: the key note when it can be reached.
        if n == PHRASE.saturating_sub(1)
            && let Some(t) = tonic
            && pos(t).abs_diff(pos(prev)) <= max.unsigned_abs()
        {
            line.push(t);
            continue;
        }
        // The second bar now and then repeats the first bar's shape from its first note.
        if sequence && (5..PHRASE.saturating_sub(1)).contains(&n) {
            let a = line.get(n.wrapping_sub(4)).copied().map(pos);
            let b = line.get(n.wrapping_sub(5)).copied().map(pos);
            if let (Some(a), Some(b)) = (a, b) {
                let want = pos(prev).wrapping_add(a.wrapping_sub(b));
                if let Some(i) = items.iter().position(|it| it.diatonic == want)
                    && ends_well(i, n)
                {
                    line.push(i);
                    continue;
                }
            }
        }
        let last_move = line
            .len()
            .checked_sub(2)
            .and_then(|i| line.get(i))
            .map(|&p| pos(prev).wrapping_sub(pos(p)));
        let run = run_length(&line, &pos);
        let weights: Vec<f64> = (0..items.len())
            .map(|i| {
                let step = pos(i).wrapping_sub(pos(prev));
                let size = step.unsigned_abs();
                if size > max.unsigned_abs() {
                    return 0.0;
                }
                let mut w = match size {
                    0 if last_move == Some(0) => 0.0,
                    0 => 0.3,
                    1 => 6.0,
                    2 => 3.0,
                    3 => 1.3,
                    _ => 1.0,
                };
                // After a leap, back by step or skip.
                if let Some(m) = last_move
                    && m.unsigned_abs() >= 3
                    && size <= 2
                    && size > 0
                    && (m > 0) != (step > 0)
                {
                    w *= 3.0;
                }
                // Not too long in one direction.
                if run >= 4 && size > 0 && last_move.is_some_and(|m| (m > 0) == (step > 0)) {
                    w *= 0.2;
                }
                w * pick_weight(need(i, Layer::of_move(size))) * lead_in(i)
            })
            .collect();
        // Only notes from which the key note can still be reached in the notes left.
        let kept: Vec<f64> = weights
            .iter()
            .enumerate()
            .map(|(i, &w)| if ends_well(i, n) { w } else { 0.0 })
            .collect();
        let weights = if kept.iter().any(|w| *w > 0.0) { kept } else { weights };
        line.push(rng.pick(&weights));
    }
    line
}

/// How many moves in a row went the same way at the end of `line`.
fn run_length(line: &[usize], pos: &dyn Fn(usize) -> i32) -> usize {
    let moves: Vec<i32> = line
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some(pos(*b).wrapping_sub(pos(*a)).signum()),
            _ => None,
        })
        .collect();
    let Some(&last) = moves.last() else { return 0 };
    if last == 0 {
        return 0;
    }
    moves.iter().rev().take_while(|&&m| m == last).count()
}

/// How one note of a phrase went in the run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judged {
    /// Waiting: the first key was right. Paced: played on time.
    pub correct: bool,
    /// Waiting: the time to the first key (none for a run's first note). Paced: how far from
    /// the beat. In ms.
    pub ms: Option<f64>,
    /// Waiting: the first key played.
    pub key: Option<u8>,
}

impl Judged {
    /// Note `n` of `run`; `timed`: whether its time to the first key counts.
    fn of(run: &crate::song::Run, n: usize, timed: bool) -> Self {
        let hit = run.status(n) == crate::song::Status::Hit;
        if !run.wait {
            let ms = run.hits.iter().find(|h| h.note == n).and_then(|h| h.offset_ms);
            return Self {
                correct: hit,
                ms,
                key: None,
            };
        }
        run.attempts.iter().find(|a| a.note == n).map_or(
            Self {
                correct: hit,
                ms: None,
                key: None,
            },
            |a| Self {
                correct: a.correct,
                ms: timed.then_some(a.secs * 1000.0),
                key: Some(a.key),
            },
        )
    }
}

/// The attempts of `phrase` from how its notes went (`judged`, in order; notes past its end
/// are left out).
#[must_use]
pub fn attempts_of(phrase: &Phrase, judged: &[Judged], paced: bool, t_ms: i64) -> Vec<Attempt> {
    phrase
        .items
        .iter()
        .zip(judged)
        .map(|(it, j)| Attempt {
            t_ms,
            item: it.id(),
            phrase: phrase.number,
            paced,
            correct: j.correct,
            ms: j.ms,
            wrong_key: j.key.filter(|_| !j.correct),
        })
        .collect()
}

/// A song of phrases: each starts a line on the staff, in its key.
#[must_use]
pub fn song_of(phrases: &[Phrase]) -> Song {
    let mut notes = Vec::new();
    let mut breaks = Vec::new();
    let mut keys = Vec::new();
    for p in phrases {
        if let Some(first) = p.notes.first() {
            breaks.push(first.beat);
            keys.push((first.beat, p.sig));
        }
        notes.extend(p.notes.iter().copied());
    }
    Song {
        name: NAME.to_owned(),
        notes,
        bpm: None,
        key: None,
        per_beat: 1,
        breaks,
        keys,
        endless: true,
        grand: false,
        only: None,
    }
}

/// The trainer's song's name.
pub const NAME: &str = "Sight reading";

/// A lesson finished: every step of it secure, the next lesson begun.
#[derive(Debug, Clone, Copy)]
pub struct LessonDone {
    pub done: &'static Lesson,
    pub next: &'static Lesson,
}

/// The trainer at work: the phrases in the run's song, judged as they are played, the next one
/// added as the one before starts, so a line is always there to read ahead.
pub struct Session {
    pub trainer: Trainer,
    /// The lesson just finished, once: the run stops there, and the page holds the next
    /// lesson's first phrases.
    pub lesson_done: Option<LessonDone>,
    /// The lesson's step on the beat just began, once: the run (waiting) stops there, to be
    /// started again with the click.
    pub beat_begins: Option<Beat>,
    /// The phrases of the run's song, in order; the first `judged` are done.
    phrases: Vec<Phrase>,
    judged: usize,
    /// How the last phrase went, and the last step on (shown above the music).
    pub message: Option<Summary>,
    pub news: Option<News>,
    /// The run has had no note judged yet: waiting, its first note's time is the time spent
    /// getting ready, not reading, so it is left out.
    fresh: bool,
    /// The run's key count when the last phrase was judged.
    presses: usize,
    /// Playing along, a whole phrase went by with no key struck: it is not recorded (the
    /// player is away, not wrong) and the run should stop.
    pub idle: bool,
}

impl Session {
    /// A session with the first two phrases ready.
    #[must_use]
    pub fn new(mut trainer: Trainer, now_ms: i64) -> Self {
        Self {
            phrases: first_phrases(&mut trainer, now_ms),
            trainer,
            lesson_done: None,
            beat_begins: None,
            judged: 0,
            message: None,
            news: None,
            fresh: true,
            presses: 0,
            idle: false,
        }
    }

    /// The lesson of the phrase being read (the first not yet judged), and whether it is a
    /// review of an earlier one.
    #[must_use]
    pub fn reading(&self) -> (&'static Lesson, bool) {
        let current = self.trainer.unlock().lesson;
        let lesson = self.phrases.get(self.judged).map_or(current, |p| p.lesson);
        (LESSONS.get(lesson).unwrap_or(&LESSONS[0]), lesson != current)
    }

    /// Each line on the page (a phrase, starting [`PHRASE`] beats after the one before): its
    /// lesson, and whether it reviews an earlier one.
    #[must_use]
    pub fn lines(&self) -> Vec<(&'static Lesson, bool)> {
        let current = self.trainer.unlock().lesson;
        self.phrases
            .iter()
            .map(|p| (LESSONS.get(p.lesson).unwrap_or(&LESSONS[0]), p.lesson != current))
            .collect()
    }

    /// The song of the phrases ready: what the page shows.
    #[must_use]
    pub fn song(&self) -> Song {
        song_of(&self.phrases)
    }

    /// A run through the phrases ready; waiting, it starts at the first note at once. A run
    /// after one stopped part-way starts on two new phrases (the judged ones are done with).
    pub fn run(&mut self, wait: bool, now_ms: i64) -> crate::song::Run {
        if self.judged > 0 {
            self.phrases = first_phrases(&mut self.trainer, now_ms);
            self.judged = 0;
        }
        self.fresh = true;
        self.presses = 0;
        self.idle = false;
        let mut run = crate::song::Run::new(self.song(), wait);
        run.start_now();
        run
    }

    /// After the keys of a frame (at `now_ms`): judges the phrases played through, adds the
    /// next phrase once the one before it is being read, and drops finished phrases (two at a
    /// time, so the page's lines keep their places). Returns the attempts to record.
    pub fn step(&mut self, run: &mut crate::song::Run, now_ms: i64) -> Vec<Attempt> {
        let next = run.next_note().unwrap_or(run.song.notes.len());
        let mut out = Vec::new();
        while self.judged < self.phrases.len() && next >= self.judged.saturating_add(1).saturating_mul(PHRASE) {
            let Some(phrase) = self.phrases.get(self.judged) else {
                break;
            };
            let first = self.judged.saturating_mul(PHRASE);
            let fresh = std::mem::take(&mut self.fresh);
            let judged: Vec<Judged> = (0..PHRASE)
                .map(|i| Judged::of(run, first.saturating_add(i), !(fresh && i == 0)))
                .collect();
            self.judged = self.judged.saturating_add(1);
            let struck = std::mem::replace(&mut self.presses, run.presses) != run.presses;
            if !run.wait && !struck {
                self.idle = true;
                continue;
            }
            let attempts = attempts_of(phrase, &judged, !run.wait, now_ms);
            self.message = Some(Summary::of(&attempts));
            let before = self.trainer.lesson();
            let was_beat = self.trainer.beat().is_some();
            if let Some(news) = self.trainer.record(&attempts) {
                self.news = Some(news);
            }
            out.extend(attempts);
            if let Some(b) = self.trainer.beat().filter(|_| !was_beat) {
                // The same notes now with the click: a fresh page, in a run of its own.
                self.beat_begins = Some(b);
                self.phrases = first_phrases(&mut self.trainer, now_ms);
                self.judged = 0;
                return out;
            }
            let next = self.trainer.lesson();
            if next.name != before.name {
                // The lesson ends here: the page turns to the next one's first phrases, read in
                // a run of their own.
                self.lesson_done = Some(LessonDone { done: before, next });
                self.phrases = first_phrases(&mut self.trainer, now_ms);
                self.judged = 0;
                return out;
            }
        }
        // The phrase after the one being read is always there.
        let current = next / PHRASE;
        while self.phrases.len() < current.saturating_add(2) {
            let beat = beats(self.phrases.len().saturating_mul(PHRASE));
            let p = self.trainer.next_phrase(beat, now_ms);
            run.song.breaks.push(beat);
            run.song.keys.push((beat, p.sig));
            run.extend(p.notes.iter().copied());
            self.phrases.push(p);
        }
        // Two finished phrases go together: the lines on the page keep their places.
        if current >= 2 && self.judged >= 2 {
            run.rebase(PHRASE.saturating_mul(2), beats(PHRASE.saturating_mul(2)));
            self.phrases.drain(..2);
            self.judged = self.judged.saturating_sub(2);
        }
        out
    }
}

/// `n` beats, one note a beat.
fn beats(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// The two phrases a run starts with: one to read, one to read ahead.
fn first_phrases(trainer: &mut Trainer, now_ms: i64) -> Vec<Phrase> {
    let first = trainer.next_phrase(0.0, now_ms);
    let second = trainer.next_phrase(beats(PHRASE), now_ms);
    vec![first, second]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_says_where_the_hand_stays() {
        let about = |name: &str| {
            let l = LESSONS.iter().find(|l| l.name == name).unwrap();
            l.position().map(|(thumb, little)| (thumb.name(), little.name()))
        };
        let names = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(about("Right hand, C position"), names("C4", "G4"));
        assert_eq!(about("Left hand, C position"), names("G3", "C3"));
        assert_eq!(about("Left hand, F position"), names("C4", "F3"));
        assert_eq!(about("Right hand, the treble staff"), None);
        // Every lesson with a position: the thumb's and little finger's notes are in it.
        for l in &LESSONS {
            if let Some(ends) = l.position() {
                for it in <[Item; 2]>::from(ends) {
                    assert!(l.notes.iter().any(|n| n.0 == it.diatonic), "{}", l.name);
                }
            }
        }
    }

    fn attempt(item: Item, phrase: i64, correct: bool, ms: f64) -> Attempt {
        Attempt {
            t_ms: 1_000,
            item: item.id(),
            phrase,
            paced: false,
            correct,
            ms: Some(ms),
            wrong_key: None,
        }
    }

    #[test]
    fn items_are_named_and_keyed() {
        let c4 = item(&LESSONS[0], C4, 0);
        assert_eq!((c4.id(), c4.key()), ("treble C4".to_owned(), 60));
        // Bb3 in F major comes from the key signature; G#4 in A minor has its own sign.
        let bb = item(&LESSONS[5], C3 + 6, -1);
        assert_eq!((bb.id(), bb.key()), ("bass Bb3 key".to_owned(), 58));
        let gs = item(&LESSONS[14], C4 + 4, 1);
        assert_eq!((gs.id(), gs.key()), ("treble G#4 sign".to_owned(), 68));
        // The left hand's G position: G2 is key 43.
        assert_eq!(item(&LESSONS[3], C2 + 4, 0).key(), 43);
    }

    #[test]
    fn the_steps_go_note_by_note_then_moves() {
        let u = unlocks();
        // C position: C D E together, then F, then G (steps), then skips.
        assert_eq!(
            u.get(..4).unwrap(),
            &[
                Unlock {
                    lesson: 0,
                    notes: 3,
                    moves: 1,
                    beat: false
                },
                Unlock {
                    lesson: 0,
                    notes: 4,
                    moves: 1,
                    beat: false
                },
                Unlock {
                    lesson: 0,
                    notes: 5,
                    moves: 1,
                    beat: false
                },
                Unlock {
                    lesson: 0,
                    notes: 5,
                    moves: 2,
                    beat: false
                },
            ]
        );
        // Then the lesson on the beat, then the next lesson.
        assert_eq!(
            u.get(4).unwrap(),
            &Unlock {
                lesson: 0,
                notes: 5,
                moves: 2,
                beat: true
            }
        );
        assert_eq!(u.get(5).unwrap().lesson, 1);
        assert!(LESSONS.iter().enumerate().all(|(l, _)| {
            let last = u.iter().rposition(|s| s.lesson == l).unwrap();
            u.iter().filter(|s| s.lesson == l && s.beat).count() == 1 && u[last].beat
        }));
        // Every lesson's notes are spelled within two of their letter and keyed sensibly.
        for l in &LESSONS {
            for &(d, a) in l.notes {
                let it = item(l, d, a);
                assert!((24..=96).contains(&it.key()), "{}", it.id());
            }
            assert!(
                l.notes.iter().any(|&(d, _)| d == l.tonic),
                "{} has its key note",
                l.name
            );
        }
    }

    #[test]
    fn a_history_cut_where_a_lesson_began_is_back_at_its_beginning() {
        // Every line read right and fast, on the beat too, until the third lesson.
        let mut trainer = Trainer::new(&[], 0, 1);
        let mut history: Vec<Attempt> = Vec::new();
        while trainer.unlock().lesson < 2 {
            let paced = trainer.beat().is_some();
            let phrase = trainer.next_phrase(0.0, 1_000);
            let line: Vec<Attempt> = phrase
                .items
                .iter()
                .map(|&it| Attempt {
                    paced,
                    ..attempt(it, phrase.number, true, 500.0)
                })
                .collect();
            trainer.record(&line);
            history.extend(line);
            assert!(phrase.number < 2_000, "stuck at step {}", trainer.level);
        }
        assert_eq!(trainer.last_phrase_before(0), Some(0));
        assert_eq!(trainer.last_phrase_before(3), None, "not reached");
        for lesson in [1, 2] {
            let cut = trainer.last_phrase_before(lesson).unwrap();
            let kept: Vec<Attempt> = history.iter().filter(|a| a.phrase <= cut).cloned().collect();
            let back = Trainer::new(&kept, 0, 1);
            let first = unlocks().iter().position(|u| u.lesson == lesson).unwrap();
            assert_eq!(back.level, first);
            // One line less and the lesson has not begun.
            let less: Vec<Attempt> = kept.iter().filter(|a| a.phrase < cut).cloned().collect();
            assert_eq!(Trainer::new(&less, 0, 1).level, first - 1);
        }
    }

    #[test]
    fn the_report_says_where_the_player_is_and_why() {
        let lesson = &LESSONS[0];
        let (c, d, e) = (item(lesson, C4, 0), item(lesson, C4 + 1, 0), item(lesson, C4 + 2, 0));
        // C and D secure after steps; E right but slow (2 s): F4 waits for E.
        let mut history: Vec<Attempt> = (0..6)
            .flat_map(|p| {
                [
                    attempt(c, p, true, 600.0),
                    attempt(d, p, true, 700.0),
                    attempt(e, p, true, 2000.0),
                    attempt(d, p, true, 700.0),
                    attempt(c, p, true, 600.0),
                ]
            })
            .collect();
        let report = Trainer::new(&history, 0, 1).report(1_000);
        assert_eq!(report.level, 0);
        let names = |a: &Adds| match a {
            Adds::Start { notes, moves } => (notes.iter().map(|i| i.name()).collect::<Vec<_>>(), *moves),
            Adds::Notes(notes) => (notes.iter().map(|i| i.name()).collect(), 0),
            Adds::Moves(m) => (Vec::new(), *m),
            Adds::Beat => (Vec::new(), 0),
        };
        assert_eq!(
            names(&report.steps[0].adds),
            (vec!["C4".into(), "D4".into(), "E4".into()], 1)
        );
        assert_eq!(names(&report.steps[1].adds), (vec!["F4".into()], 0));
        assert_eq!(report.steps[3].adds, Adds::Moves(2));
        assert_eq!(report.steps[0].reached_ms, None);
        // The step's notes after a step, then C4 as a line's first note (not what F4 waits for).
        let names: Vec<(&str, Layer, bool)> = report
            .items
            .iter()
            .map(|i| (i.name.as_str(), i.layer, i.in_step))
            .collect();
        assert_eq!(
            names,
            [
                ("C4", Layer::Step, true),
                ("D4", Layer::Step, true),
                ("E4", Layer::Step, true),
                ("C4", Layer::First, false)
            ]
        );
        let row = &report.items[2];
        assert!(row.in_step && !row.secure);
        assert_eq!((row.tries, row.counted, row.right), (6, 6, Some(1.0)));
        assert_eq!(row.median_secs, Some(2.0));
        assert!(row.weight > report.items[0].weight, "the slow note is wanted more");
        // E quick now (after D): F4 comes in, dated by the phrase that did it.
        history.extend([
            attempt(d, 7, true, 500.0),
            Attempt {
                t_ms: 5_000,
                ..attempt(e, 7, true, 500.0)
            },
        ]);
        history.extend((8..14).flat_map(|p| [attempt(d, p, true, 500.0), attempt(e, p, true, 500.0)]));
        let report = Trainer::new(&history, 0, 1).report(9_000);
        assert_eq!(report.level, 1);
        assert_eq!(report.steps[1].reached_ms, Some(1_000));
        assert_eq!(
            report.items.iter().filter(|i| i.in_step).count(),
            4,
            "F4 is listed, untried"
        );
        assert_eq!((report.items[3].name.as_str(), report.items[3].tries), ("F4", 0));
    }

    #[test]
    fn a_box_goes_up_only_when_due() {
        let at = |t_ms, correct| Attempt {
            t_ms,
            item: "treble C4".to_owned(),
            phrase: 1,
            paced: false,
            correct,
            ms: Some(500.0),
            wrong_key: None,
        };
        let mut s = Stats::default();
        // Six right in a few seconds: box 1 (2 minutes), not a week.
        for t in 0..6 {
            s.add(&at(t * 1_000, true));
        }
        assert_eq!((s.level, s.due_ms), (1, 120_000));
        // Right again once due: box 2 (10 minutes from then).
        s.add(&at(130_000, true));
        assert_eq!((s.level, s.due_ms), (2, 730_000));
        // Wrong at any time: down two, due at once.
        s.add(&at(131_000, false));
        assert_eq!((s.level, s.due_ms), (0, 131_000));
    }

    #[test]
    fn days_add_up_newest_first() {
        let note = |date: &str, paced, correct, ms| DayNote {
            date: date.to_owned(),
            paced,
            correct,
            ms,
        };
        let d = days([
            note("2026-12-01", false, true, Some(800.0)),
            note("2026-12-02", false, false, Some(3000.0)),
            note("2026-12-01", false, true, Some(1200.0)),
            note("2026-12-01", true, true, Some(20.0)),
            note("2026-12-01", true, false, None),
        ]);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].date, "2026-12-02");
        let first = &d[1];
        assert_eq!((first.waiting, first.right, first.paced, first.on_time), (2, 2, 2, 1));
        assert_eq!(first.median_secs, Some(1.2));
    }

    #[test]
    fn a_phrase_reads_like_music() {
        let mut t = Trainer::new(&[], 0, 7);
        for _ in 0..200 {
            let p = t.next_phrase(0.0, 0);
            assert_eq!(p.items.len(), PHRASE);
            let lesson = &LESSONS[p.lesson];
            // Within the lesson's notes; steps only at the start; ends on the key note.
            for w in p.items.windows(2) {
                assert!(w[0].diatonic.abs_diff(w[1].diatonic) <= 1, "{p:?}");
            }
            assert_eq!(p.items.last().unwrap().diatonic, lesson.tonic);
            assert!(p.items.iter().all(|it| [C4, C4 + 1, C4 + 2].contains(&it.diatonic)));
            // The first note has its finger in the five-finger position.
            assert_eq!(p.notes[0].finger, finger(lesson, p.items[0].diatonic));
            assert!(p.notes[0].finger.is_some());
        }
    }

    #[test]
    fn no_phrase_comes_twice_in_a_row() {
        let mut t = Trainer::new(&[], 0, 3);
        let mut last: Vec<i32> = Vec::new();
        for _ in 0..100 {
            let p: Vec<i32> = t.next_phrase(0.0, 0).items.iter().map(|it| it.diatonic).collect();
            assert_ne!(p, last);
            last = p;
        }
    }

    #[test]
    fn a_move_the_step_waits_for_comes_up_more_but_not_every_line() {
        // At skips in C position, only F after a 3rd still weak (seen 2026-12-06: it came from
        // D in about a quarter of the lines, and the step waited on it for 50 lines).
        let lesson = &LESSONS[0];
        let items = Trainer::items(lesson, 5);
        let needs = vec![[0.0; LAYERS.len()]; items.len()];
        let share = |waits: &[[f64; LAYERS.len()]]| {
            let mut rng = Rng::new(11);
            let lines = 2000;
            let with = (0..lines)
                .filter(|_| {
                    let line = generate(lesson, &items, &needs, waits, 2, &mut rng);
                    line.windows(2).any(|w| w == [1, 3])
                })
                .count();
            ratio(with, lines)
        };
        let mut waits = vec![[0.0; LAYERS.len()]; items.len()];
        let before = share(&waits);
        waits[3][Layer::Third.index()] = 0.4;
        let after = share(&waits);
        assert!(after > before * 1.25, "{before} -> {after}");
        // A natural part of the lines, not a drill.
        assert!(after < 0.6, "{before} -> {after}");
    }

    #[test]
    fn a_known_note_starts_a_phrase_without_its_finger() {
        let lesson = &LESSONS[0];
        let known: Vec<Item> = Trainer::items(lesson, 3);
        let mut history = Vec::new();
        for phrase in 1..=6 {
            for it in &known {
                history.push(attempt(*it, phrase, true, 700.0));
            }
        }
        let mut t = Trainer::new(&history, 0, 1);
        let mut without = 0;
        for _ in 0..100 {
            let p = t.next_phrase(0.0, 0);
            let first = p.items[0];
            if known.contains(&first) {
                assert_eq!(p.notes[0].finger, None, "{} is known", first.name());
                without += 1;
            } else {
                assert!(p.notes[0].finger.is_some(), "{} is new", first.name());
            }
        }
        assert!(without > 0, "phrases start on a known note");
    }

    #[test]
    fn secure_notes_bring_the_next_one() {
        let lesson = &LESSONS[0];
        let notes: Vec<Item> = Trainer::items(lesson, 3);
        // D C D E: each note after a step (the first D is a line's first note).
        let line = [notes[1], notes[0], notes[1], notes[2]];
        let mut history = Vec::new();
        // Five phrases with every note right and quick: not yet (six attempts each needed)...
        for phrase in 1..=5 {
            for it in &line {
                history.push(attempt(*it, phrase, true, 700.0));
            }
        }
        let t = Trainer::new(&history, 0, 1);
        assert_eq!(
            t.unlock(),
            Unlock {
                lesson: 0,
                notes: 3,
                moves: 1,
                beat: false
            }
        );
        // ... a sixth: F4 comes in.
        for it in &line {
            history.push(attempt(*it, 6, true, 700.0));
        }
        let mut t = Trainer::new(&history, 0, 1);
        assert_eq!(
            t.unlock(),
            Unlock {
                lesson: 0,
                notes: 4,
                moves: 1,
                beat: false
            }
        );
        assert_eq!(t.total_notes, 24);
        // The new note comes up at least twice in the next phrase, and is named as new.
        let p = t.next_phrase(0.0, 0);
        if p.lesson == 0 {
            assert_eq!(p.new.map(Item::id), Some("treble F4".to_owned()));
            assert!(p.items.iter().filter(|it| it.diatonic == C4 + 3).count() >= 2);
        }
    }

    #[test]
    fn slow_or_wrong_notes_hold_the_step() {
        let notes: Vec<Item> = Trainer::items(&LESSONS[0], 3);
        let mut history = Vec::new();
        for phrase in 1..=10 {
            // D C D E, each after a step; E4 always takes 3 seconds.
            for (i, it) in [notes[1], notes[0], notes[1], notes[2]].iter().enumerate() {
                history.push(attempt(*it, phrase, true, if i == 3 { 3000.0 } else { 600.0 }));
            }
        }
        let t = Trainer::new(&history, 0, 1);
        assert_eq!(t.unlock().notes, 3);
        let strong: Vec<bool> = t.current_items().iter().map(|&(_, _, _, secure)| secure).collect();
        assert_eq!(strong, vec![true, true, false]);
        // A weak note comes up more than when it is secure.
        let share = |mut t: Trainer| {
            let (mut e, mut all) = (0, 0);
            for _ in 0..300 {
                let p = t.next_phrase(0.0, 1_000);
                e += p.items.iter().filter(|it| it.diatonic == C4 + 2).count();
                all += p.items.len();
            }
            ratio(e, all)
        };
        let fast: Vec<Attempt> = history
            .iter()
            .map(|a| Attempt {
                ms: Some(600.0),
                ..a.clone()
            })
            // The fast history moves on to F4: compare at the same step, so leave the last phrase.
            .filter(|a| a.phrase <= 5)
            .collect();
        let (weak, secure) = (share(t), share(Trainer::new(&fast, 0, 1)));
        assert!(weak > secure * 1.2, "E4 weak {weak:.2}, secure {secure:.2}");
    }

    #[test]
    fn phrases_make_a_song_a_line_each() {
        let mut t = Trainer::new(&[], 0, 5);
        let a = t.next_phrase(0.0, 0);
        let b = t.next_phrase(8.0, 0);
        let s = song_of(&[a, b]);
        assert_eq!(s.notes.len(), 16);
        assert_eq!(s.breaks, vec![0.0, 8.0]);
        assert_eq!(s.keys, vec![(0.0, 0), (8.0, 0)]);
        assert_eq!(s.name, NAME);
    }

    #[test]
    fn a_session_keeps_a_line_ahead() {
        let t = Trainer::new(&[], 0, 9);
        let mut session = Session::new(t, 0);
        let mut run = session.run(true, 0);
        assert_eq!(run.song.notes.len(), 2 * PHRASE);
        assert_eq!(run.song.breaks, vec![0.0, 8.0]);
        let mut time = 0.0;
        let mut recorded = Vec::new();
        // Play four phrases, the first note of each wrong first.
        for _ in 0..4 * PHRASE {
            run.look(time);
            let i = run.next_note().unwrap();
            let key = run.song.notes[i].key;
            if i.is_multiple_of(PHRASE) {
                run.press(key.wrapping_add(1), Some(80), 0.0, 60.0, time + 0.5);
            }
            time += 0.8;
            run.advance(None, 1.0, 60.0);
            assert!(run.press(key, Some(80), 0.0, 60.0, time));
            recorded.extend(session.step(&mut run, 1_000));
            // Never more than four phrases in the song, always one ahead of the current.
            assert!(run.song.notes.len() <= 4 * PHRASE);
            let next = run.next_note().unwrap();
            assert!(run.song.notes.len() >= (next / PHRASE + 2) * PHRASE);
        }
        assert_eq!(recorded.len(), 4 * PHRASE);
        let wrong: Vec<bool> = recorded.iter().map(|a| a.correct).collect();
        assert_eq!(wrong.iter().filter(|c| !**c).count(), 4);
        // The run's first note is untimed (getting ready), every other one timed.
        assert!(recorded[0].ms.is_none());
        assert!(recorded[1..].iter().all(|a| a.ms.is_some()));
        assert!(recorded[0].wrong_key.is_some() && recorded[1].wrong_key.is_none());
        let m = session.message.unwrap();
        assert_eq!((m.right, m.notes, m.paced), (7, 8, false));
        assert!(m.median_secs.is_some());
        assert_eq!(session.trainer.total_notes, 32);
    }

    /// A trainer `level` steps on, every note of each step read right and quickly at `t_ms`.
    fn trained_to(level: usize, t_ms: i64) -> Trainer {
        let mut t = Trainer::new(&[], 0, 11);
        let mut phrase: i64 = 0;
        while t.level < level {
            assert!(phrase < 10_000, "stuck at {:?}", t.unlock());
            let u = t.unlock();
            let lesson = &LESSONS[u.lesson];
            phrase = phrase.saturating_add(1);
            // Each note come to by the move its step is passed on: the note that far away, then it.
            let items = Trainer::items(lesson, u.notes);
            let fed: Vec<Item> = Trainer::gate(u)
                .into_iter()
                .flat_map(|(it, layer)| {
                    let from = items
                        .iter()
                        .find(|o| **o != it && Layer::of_move(o.diatonic.abs_diff(it.diatonic)) == layer)
                        .copied()
                        .unwrap_or(it);
                    [from, it]
                })
                .collect();
            let attempts: Vec<Attempt> = fed
                .iter()
                .map(|it| Attempt {
                    t_ms,
                    paced: u.beat,
                    ..attempt(*it, phrase, true, 700.0)
                })
                .collect();
            t.record(&attempts);
        }
        t
    }

    /// A clean or missed line on the beat in `lesson`.
    fn beat_line(lesson: &Lesson, phrase: i64, on_time: usize) -> Vec<Attempt> {
        let items = Trainer::items(lesson, lesson.notes.len());
        items
            .iter()
            .cycle()
            .take(PHRASE)
            .enumerate()
            .map(|(i, it)| Attempt {
                paced: true,
                ms: Some(20.0),
                ..attempt(*it, phrase, i < on_time, 0.0)
            })
            .collect()
    }

    #[test]
    fn a_lesson_ends_on_the_beat_at_a_tempo_from_the_waiting_times() {
        let beat_step = unlocks().iter().position(|u| u.beat).unwrap();
        // Waiting at 0.7 s a note: one beat of 1.4 s, 42.9 a minute: the click starts at 42.
        let mut t = trained_to(beat_step, 1_000);
        let lesson = t.lesson();
        let b = t.beat().expect("on the beat");
        assert_eq!((b.bpm(), b.goal_bpm()), (42, 46));
        // Waiting lines do not count there; a line of another lesson neither.
        let waiting: Vec<Attempt> = beat_line(lesson, 100, 8)
            .into_iter()
            .map(|a| Attempt { paced: false, ..a })
            .collect();
        assert_eq!(t.record(&waiting), None);
        assert_eq!(t.beat().unwrap().clean, 0);
        // 6 of 8 on time is not clean; two such lines in a row slow the click down a step.
        assert_eq!(t.record(&beat_line(lesson, 101, 6)), None);
        assert_eq!(t.record(&beat_line(lesson, 102, 6)), Some(News::Slower(40)));
        // Two clean lines (7 of 8) in a row speed it up a step, until the goal is played clean.
        assert_eq!(t.record(&beat_line(lesson, 103, 7)), None);
        assert_eq!(t.record(&beat_line(lesson, 104, 8)), Some(News::Faster(42)));
        let mut phrase = 105;
        for bpm in [44, 46] {
            assert_eq!(t.record(&beat_line(lesson, phrase, 8)), None);
            assert_eq!(t.record(&beat_line(lesson, phrase + 1, 8)), Some(News::Faster(bpm)));
            phrase += 2;
        }
        assert_eq!(t.record(&beat_line(lesson, phrase, 8)), None);
        let news = t.record(&beat_line(lesson, phrase + 1, 8));
        assert_eq!(news, Some(News::Lesson(1)));
        assert_eq!((t.unlock().lesson, t.beat()), (1, None));
    }

    /// A line of `pairs` read waiting: each the first note, then the second, the second right
    /// or not, all at `ms`.
    fn pairs_line(pairs: &[(Item, Item, bool)], phrase: i64, ms: f64) -> Vec<Attempt> {
        pairs
            .iter()
            .flat_map(|&(from, to, right)| [attempt(from, phrase, true, ms), attempt(to, phrase, right, ms)])
            .collect()
    }

    #[test]
    fn a_note_is_come_to_by_a_move_or_from_nothing() {
        let lesson = &LESSONS[0];
        let [c4, d4, e4, _f4, g4] = [0, 1, 2, 3, 4].map(|i| Trainer::items(lesson, 5)[i]);
        let line: Vec<Attempt> = [c4, c4, d4, g4, e4, c4]
            .iter()
            .map(|it| attempt(*it, 1, true, 500.0))
            .collect();
        assert_eq!(
            layers_of(&line),
            vec![
                Layer::First,
                Layer::Step,
                Layer::Step,
                Layer::Fourth,
                Layer::Third,
                Layer::Third
            ]
        );
        assert_eq!(diatonic_of("bass F#3 key"), Some(C3 + 3));
        assert_eq!(diatonic_of("treble C4"), Some(C4));
    }

    #[test]
    fn a_step_is_passed_on_the_layer_it_teaches() {
        let at = |pred: &dyn Fn(&Unlock) -> bool| *unlocks().iter().find(|u| pred(u)).unwrap();
        let layer_of = |u: Unlock| -> Vec<(String, Layer)> {
            Trainer::gate(u).into_iter().map(|(it, l)| (it.name(), l)).collect()
        };
        // Steps: every note after a step.
        let first = at(&|u| u.lesson == 0);
        assert!(Trainer::gate(first).iter().all(|g| g.1 == Layer::Step));
        // Skips: every note after a 3rd.
        let skips = at(&|u| u.lesson == 0 && u.moves == 2 && !u.beat);
        assert!(Trainer::gate(skips).iter().all(|g| g.1 == Layer::Third));
        // 5ths in C position: only C and G are a 5th apart; D and F a 4th from something.
        let fifths = at(&|u| u.lesson == 6 && u.moves == 4 && !u.beat);
        let names = |l: Layer| {
            layer_of(fifths)
                .into_iter()
                .filter(|g| g.1 == l)
                .map(|g| g.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Layer::Fifth), ["C4", "G4"]);
        assert_eq!(names(Layer::Fourth), ["D4", "F4"]);
        assert_eq!(names(Layer::Third), ["E4"]);
    }

    #[test]
    fn notes_secure_after_steps_are_tried_again_after_skips() {
        let skips = unlocks().iter().position(|u| u.moves == 2).unwrap();
        let mut t = trained_to(skips, 1_000);
        let lesson = t.lesson();
        let [c4, d4, e4, f4, g4] = [0, 1, 2, 3, 4].map(|i| Trainer::items(lesson, 5)[i]);
        // Secure after a step, not yet tried after a 3rd: the strip shows them unknown.
        assert!(t.current_items().iter().all(|i| i.1 == Layer::Third && !i.3));
        // Lines of steps only, read perfectly, do not pass the step.
        for phrase in 100..110 {
            let steps = pairs_line(
                &[(c4, d4, true), (e4, f4, true), (g4, f4, true), (e4, d4, true)],
                phrase,
                500.0,
            );
            assert_eq!(t.record(&steps), None);
        }
        assert!(!t.unlock().beat);
        // After skips E4 is guessed wrong, the rest right: the step waits for E4 alone.
        let skip_line = |phrase, e_right| {
            pairs_line(
                &[
                    (e4, c4, true),
                    (f4, d4, true),
                    (c4, e4, e_right),
                    (d4, f4, true),
                    (e4, g4, true),
                ],
                phrase,
                500.0,
            )
        };
        for phrase in 110..120 {
            assert_eq!(t.record(&skip_line(phrase, false)), None);
        }
        let weak: Vec<String> = t.current_items().iter().filter(|i| !i.3).map(|i| i.0.name()).collect();
        assert_eq!(weak, ["E4"]);
        assert!(!t.unlock().beat);
        // The phrases now bring E4 after a 3rd more than they would with it secure.
        let into_e_by_3rd = |t: &mut Trainer| -> usize {
            (0..300)
                .map(|_| {
                    let p = t.next_phrase(0.0, 1_000);
                    p.items
                        .windows(2)
                        .filter(|w| w[1] == e4 && w[1].diatonic.abs_diff(w[0].diatonic) == 2)
                        .count()
                })
                .sum()
        };
        let weak_count = into_e_by_3rd(&mut t);
        // E4 right after skips now: on to the beat once it is secure there too.
        let mut phrase = 120;
        while !t.unlock().beat && phrase < 140 {
            t.record(&skip_line(phrase, true));
            phrase += 1;
        }
        assert!(t.unlock().beat, "{:?}", t.current_items());
        let mut secure = trained_to(skips, 1_000);
        for phrase in 100..110 {
            secure.record(&skip_line(phrase, true));
        }
        let secure_count = into_e_by_3rd(&mut secure);
        assert!(weak_count > secure_count * 3 / 2, "{weak_count} against {secure_count}");
    }

    #[test]
    fn a_pause_is_not_slow_reading() {
        let c4 = item(&LESSONS[0], C4, 0);
        let mut s = Stats::default();
        for (i, ms) in [500.0, 32_000.0, 500.0, 500.0, 500.0, 500.0].into_iter().enumerate() {
            s.add(&attempt(c4, i64::try_from(i).unwrap(), true, ms));
        }
        assert_eq!(s.median_secs(), Some(0.5));
        assert!(s.secure());
    }

    #[test]
    fn a_lesson_passed_before_the_beat_step_existed_stays_done() {
        // A history from before: lesson 1 learnt waiting, then the left hand's first notes.
        let beat_step = unlocks().iter().position(|u| u.beat).unwrap();
        let mut history = Vec::new();
        let mut t = trained_to(beat_step, 1_000);
        for phrase in 1..=6 {
            for &(d, a) in LESSONS[0].notes {
                history.push(attempt(item(&LESSONS[0], d, a), phrase, true, 700.0));
            }
        }
        let left = Trainer::items(&LESSONS[1], LESSONS[1].start);
        for phrase in 7..=12 {
            for it in &left {
                history.push(attempt(*it, phrase, true, 700.0));
            }
        }
        let replayed = Trainer::new(&history, 0, 1);
        assert_eq!(replayed.unlock().lesson, 1, "{:?}", replayed.unlock());
        assert_eq!(replayed.beat(), None);
        // Today, at the beat step, the next lesson's notes are not offered: it holds.
        assert!(t.beat().is_some());
        assert!((0..50).all(|_| t.next_phrase(0.0, 1_000).lesson == 0));
    }

    #[test]
    fn the_click_starts_where_the_waiting_times_allow() {
        assert_eq!(
            Beat::start(1.5).bpm(),
            40,
            "slow reading: the slowest marking (20 wanted)"
        );
        assert_eq!(
            Beat::start(0.2).bpm(),
            BEAT_START_MAX,
            "fast reading: no faster than 72"
        );
        assert_eq!(Beat::start(0.5).bpm(), 60);
    }

    /// The lessons of 200 phrases from `t` at `now_ms`.
    fn lessons_read(t: &mut Trainer, now_ms: i64) -> Vec<usize> {
        (0..200).map(|_| t.next_phrase(0.0, now_ms).lesson).collect()
    }

    #[test]
    fn an_earlier_lesson_comes_back_only_when_due_or_weak() {
        let start = 1_000;
        // Into the left hand's lesson, past its first step.
        let second_step = unlocks().iter().position(|u| u.lesson == 1).unwrap() + 1;
        let mut t = trained_to(second_step, start);
        assert_eq!((t.unlock().lesson, t.lesson().name), (1, LESSONS[1].name));
        // A minute later the right hand's notes are secure and not due: no review.
        let soon = lessons_read(&mut t, start + 60_000);
        assert!(soon.iter().all(|&l| l == 1), "{soon:?}");
        // A month later they are due: some phrases review them, most stay in the lesson.
        let later = lessons_read(&mut t, start + 30 * 24 * 3_600_000);
        let review = later.iter().filter(|&&l| l == 0).count();
        assert!((20..100).contains(&review), "{review} of 200");
        // A right-hand note gone weak (after a 3rd, as the lesson was passed) comes back without
        // waiting to be due.
        let (c4, e4) = (item(&LESSONS[0], C4, 0), item(&LESSONS[0], C4 + 2, 0));
        let wrong = pairs_line(&[(e4, c4, false); 6], 1_000, 600.0);
        t.record(&wrong);
        let weak = lessons_read(&mut t, start + 60_000);
        assert!(weak.contains(&0), "{weak:?}");
    }

    #[test]
    fn a_new_lesson_is_not_interrupted_before_its_first_new_note() {
        let start = 1_000;
        let first_step = unlocks().iter().position(|u| u.lesson == 1).unwrap();
        let mut t = trained_to(first_step, start);
        assert_eq!(t.unlock().lesson, 1);
        // Even with the right hand's notes long due.
        let read = lessons_read(&mut t, start + 30 * 24 * 3_600_000);
        assert!(read.iter().all(|&l| l == 1), "{read:?}");
    }

    #[test]
    fn a_lesson_ends_and_the_next_starts_on_a_fresh_page() {
        let mut session = Session::new(Trainer::new(&[], 0, 3), 0);
        let mut run = session.run(true, 0);
        let mut time = 0.0;
        let mut begins = None;
        // Every note right and quick, waiting, until the lesson goes on the beat.
        for _ in 0..4000 {
            run.look(time);
            let i = run.next_note().unwrap();
            let key = run.song.notes[i].key;
            time += 0.8;
            run.advance(None, 1.0, 60.0);
            run.press(key, Some(80), 0.0, 60.0, time);
            let _ = session.step(&mut run, 1_000);
            if let Some(b) = session.beat_begins.take() {
                begins = Some(b);
                break;
            }
        }
        let begins = begins.expect("the lesson goes on the beat");
        assert_eq!(session.trainer.lesson().name, LESSONS[0].name);
        assert_eq!(
            begins.bpm(),
            40,
            "0.8 s a note waiting: a beat of 1.6 s, the slowest marking"
        );
        // Then every note on its beat, with the click, until the lesson is done.
        let mut run = session.run(false, 0);
        let mut done = None;
        for tick in 0..40_000u32 {
            let m = f64::from(tick) * 0.05;
            run.advance(Some(m), 0.0, 60.0);
            if let Some(i) = run.next_note()
                && (run.song.notes[i].beat - run.beat()).abs() < 0.03
            {
                let key = run.song.notes[i].key;
                run.press(key, Some(80), 0.0, 60.0, m);
            }
            let _ = session.step(&mut run, 1_000);
            if let Some(d) = session.lesson_done.take() {
                done = Some(d);
                break;
            }
        }
        let done = done.expect("the first lesson ends");
        assert_eq!(done.done.name, LESSONS[0].name);
        assert_eq!(done.next.name, LESSONS[1].name);
        assert_eq!(session.trainer.lesson().name, LESSONS[1].name);
        // The page is the new lesson's: no phrase of the old one, no review yet.
        let page = session.song();
        assert!(page.notes.iter().all(|n| n.hand == LESSONS[1].hand), "{page:?}");
        // The next run reads that page.
        let run = session.run(true, 0);
        assert_eq!(run.song.notes, page.notes);
    }

    #[test]
    fn a_line_gone_by_unplayed_is_not_held_against_the_player() {
        let mut session = Session::new(Trainer::new(&[], 0, 9), 0);
        let mut run = session.run(false, 0);
        let mut recorded = Vec::new();
        // Playing along: one key in the first phrase (wrong), then nothing.
        let mut m = 0.0;
        while m < 30.0 && !session.idle {
            run.advance(Some(m), 0.0, 60.0);
            if (run.beat() - 2.0).abs() < 0.05 {
                run.press(30, Some(80), 0.0, 60.0, m);
            }
            recorded.extend(session.step(&mut run, 1_000));
            m += 0.1;
        }
        assert!(session.idle, "the run is to stop");
        assert_eq!(recorded.len(), PHRASE, "the played phrase counts, the unplayed one not");
        assert_eq!(session.trainer.total_notes, 8);
        // A new run starts afresh.
        let _ = session.run(false, 0);
        assert!(!session.idle);
    }

    #[test]
    fn attempts_come_from_the_run() {
        let mut t = Trainer::new(&[], 0, 5);
        let p = t.next_phrase(0.0, 0);
        let judged = [
            Judged {
                correct: true,
                ms: Some(800.0),
                key: Some(60),
            },
            Judged {
                correct: false,
                ms: Some(2000.0),
                key: Some(65),
            },
        ];
        let a = attempts_of(&p, &judged, false, 5);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].wrong_key, None);
        assert_eq!(a[1].wrong_key, Some(65));
        assert_eq!(a[1].item, p.items[1].id());
        assert_eq!(a[1].phrase, p.number);
    }
}
