//! The music onezan teaches, as plain values: what is played, how it is written and fingered,
//! and how a play through it is judged. The app draws it and stores it; nothing here knows
//! about the window, audio or MIDI devices, or files, so all of it is tested without them.
//!
//! - `fingering`: scales, the hand and finger for each note, from published sources.
//! - `chords`: naming the keys held, and fingering a chord.
//! - `hands`: which hand plays each note, for music that does not say.
//! - `song`: a song in beats (from a scale or a MIDI file) and a play through it ([`song::Run`]),
//!   judged in time with the metronome or waiting for each note.
//! - `notation`: how a song is written: clefs, accidentals, ledger lines.
//! - `ladder`: the scale trainer's steps of speed, and when to move up.
//! - `reading`: the sight-reading trainer: what to read next, and how reading went.
//! - `free_play`: what is played freely, written down as a song.

pub mod chords;
pub mod fingering;
pub mod free_play;
pub mod hands;
pub mod ladder;
pub mod notation;
pub mod reading;
pub mod song;

/// Whether MIDI `key` is a black key.
#[must_use]
pub const fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}
