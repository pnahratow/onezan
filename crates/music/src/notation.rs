//! How a song is written on the staff: which staff and clef each note goes on, where on it,
//! with which accidental, and where the clef changes. The app's staff view draws it.
//!
//! Pitch only for now: every note is a black notehead without a stem, placed by its beat;
//! note lengths, beams and rests are not written. Bars are four beats, for the accidentals.

use crate::fingering::Hand;
use crate::song::Song;

/// The letters (0 = C) a key signature alters, in order: F C G D A E B; B E A D G C F.
const SHARP_LETTERS: [u8; 7] = [3, 0, 4, 1, 5, 2, 6];
const FLAT_LETTERS: [u8; 7] = [6, 2, 5, 1, 4, 0, 3];

/// The natural pitch class of each letter, C to B.
const NATURAL_PC: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Beats to a bar: accidentals hold until the bar's end.
pub const BEATS_PER_BAR: f64 = 4.0;

/// A staff's clef: the treble staff for the right hand, the bass staff for the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Clef {
    Treble,
    Bass,
}

impl Clef {
    const fn of(hand: Hand) -> Self {
        match hand {
            Hand::Right => Self::Treble,
            Hand::Left => Self::Bass,
        }
    }

    /// The staff's bottom line as a diatonic position ([`Pitch::diatonic`]): E4, or G2.
    const fn bottom(self) -> i32 {
        match self {
            Self::Treble => 30,
            Self::Bass => 18,
        }
    }

    /// The clef's own line, in steps above the bottom line: G4 for the G clef, F3 for the F
    /// clef.
    #[must_use]
    pub const fn line(self) -> i8 {
        match self {
            Self::Treble => 2,
            Self::Bass => 6,
        }
    }
}

/// Where a note is written: its diatonic position (letter plus seven per octave, so C4 is 28
/// and each line or space is one more) and its alteration (sharps positive, -2 to 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pitch {
    pub diatonic: i32,
    pub alter: i8,
}

impl Pitch {
    /// MIDI `key` written with `letter` (0 = C): B#3 is key 60 written on B3's place.
    #[must_use]
    pub fn new(key: u8, letter: u8) -> Self {
        let letter = letter % 7;
        let natural = NATURAL_PC.get(usize::from(letter)).copied().unwrap_or(0);
        // -6 to 5 semitones from the letter's natural; a spelled note is -2 to 2.
        let alter = i32::from(key % 12)
            .wrapping_sub(i32::from(natural))
            .wrapping_add(18)
            .rem_euclid(12)
            .wrapping_sub(6);
        let base = i32::from(key).wrapping_sub(alter);
        let octave = base.div_euclid(12).wrapping_sub(1);
        Self {
            diatonic: octave.wrapping_mul(7).wrapping_add(i32::from(letter)),
            alter: i8::try_from(alter).unwrap_or(0),
        }
    }

    /// The letter, 0 (C) to 6 (B).
    fn letter(self) -> u8 {
        u8::try_from(self.diatonic.rem_euclid(7)).unwrap_or(0)
    }

    /// Steps (lines and spaces) above `clef`'s bottom line; negative below it.
    #[must_use]
    pub const fn step(self, clef: Clef) -> i32 {
        self.diatonic.wrapping_sub(clef.bottom())
    }
}

/// How the key signature of `sig` sharps (positive) or flats (negative) alters `letter`.
#[must_use]
pub fn signature_alter(letter: u8, sig: i8) -> i8 {
    let n = usize::from(sig.unsigned_abs().min(7));
    if sig > 0 && SHARP_LETTERS.iter().take(n).any(|&l| l == letter) {
        1
    } else if sig < 0 && FLAT_LETTERS.iter().take(n).any(|&l| l == letter) {
        -1
    } else {
        0
    }
}

/// A notehead as it is written: on which staff, in which clef, where, with which accidental
/// if any, and whether it is moved right of its chord's stem side (the upper note of a second).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    /// The staff, named by its usual clef: the treble staff is the right hand's, the bass
    /// staff the left's.
    pub staff: Clef,
    /// The clef in force on the staff here: the left hand high up reads in the treble clef.
    pub clef: Clef,
    /// The clef changes on this note: a small clef is written before it.
    pub clef_change: bool,
    /// Steps above the staff's bottom line, in [`Head::clef`].
    pub step: i32,
    /// The accidental written before it: -2 to 2, 0 a natural sign.
    pub accidental: Option<i8>,
    pub shifted: bool,
}

/// Where a staff changes clef, as printed music does when a hand stays far from its staff: to
/// the treble clef from E4 up (two ledger lines above the bass staff), back to the bass clef
/// from A3 down (two ledger lines below the treble staff). Only when the next notes on the
/// staff stay on the new clef's side (from B3 up, from D4 down), so one note out of range
/// keeps its ledger lines instead of a clef there and back.
const TO_TREBLE: i32 = 30;
const STAYS_TREBLE: i32 = 27;
const TO_BASS: i32 = 26;
const STAYS_BASS: i32 = 29;
/// How many of the next notes on the staff must stay.
const LOOKAHEAD: usize = 3;

/// The clef each note of `song` is written in, and whether it changes there; the song's
/// order. A staff starts in the clef its first notes need.
fn clefs(song: &Song) -> Vec<(Clef, bool)> {
    let places: Vec<(Clef, i32, f64)> = song
        .notes
        .iter()
        .map(|n| (Clef::of(n.hand), Pitch::new(n.key, n.letter).diatonic, n.beat))
        .collect();
    let mut out = Vec::with_capacity(places.len());
    // Per staff (treble, bass): the clef in force, and the beat of its last note.
    let mut state: [(Option<Clef>, f64); 2] = [(None, f64::NEG_INFINITY); 2];
    for (i, &(staff, d, beat)) in places.iter().enumerate() {
        let slot = usize::from(staff == Clef::Bass);
        let (now, last_beat) = state.get(slot).copied().unwrap_or((None, 0.0));
        let next: Vec<i32> = places
            .iter()
            .skip(i.wrapping_add(1))
            .filter(|&&(st, _, b)| st == staff && b > beat + 1e-6)
            .take(LOOKAHEAD)
            .map(|&(_, d, _)| d)
            .collect();
        let current = now.unwrap_or(staff);
        // Not inside a chord: its notes share the clef.
        let new_beat = beat > last_beat + 1e-6;
        let wanted = match current {
            Clef::Bass if new_beat && d >= TO_TREBLE && next.iter().all(|&n| n >= STAYS_TREBLE) => Clef::Treble,
            Clef::Treble if new_beat && d <= TO_BASS && next.iter().all(|&n| n <= STAYS_BASS) => Clef::Bass,
            c => c,
        };
        // The first note sets the staff's clef without a change sign.
        out.push((wanted, now.is_some() && wanted != current));
        if let Some(st) = state.get_mut(slot) {
            *st = (Some(wanted), beat);
        }
    }
    out
}

/// How each note of `song` is written, in the song's order.
///
/// In the key of `sig` sharps (positive) or flats (negative) and the song's key changes after.
/// An accidental is written where a note differs from what its place on its staff reads as by
/// then: the key signature, or an accidental earlier in the same bar.
#[must_use]
pub fn heads(song: &Song, sig: i8) -> Vec<Head> {
    let mut heads: Vec<Head> = Vec::with_capacity(song.notes.len());
    // In force in the current bar: (staff, diatonic position, alteration).
    let mut in_force: Vec<(Clef, i32, i8)> = Vec::new();
    let mut bar = f64::NEG_INFINITY;
    for (n, (clef, clef_change)) in song.notes.iter().zip(clefs(song)) {
        let this_bar = (n.beat / BEATS_PER_BAR).floor();
        if this_bar > bar {
            bar = this_bar;
            in_force.clear();
        }
        let staff = Clef::of(n.hand);
        let p = Pitch::new(n.key, n.letter);
        let reads = in_force
            .iter()
            .rev()
            .find(|&&(c, d, _)| c == staff && d == p.diatonic)
            .map_or_else(
                || signature_alter(p.letter(), key_at(song, sig, n.beat)),
                |&(_, _, a)| a,
            );
        let accidental = (reads != p.alter).then_some(p.alter);
        if accidental.is_some() {
            in_force.push((staff, p.diatonic, p.alter));
        }
        heads.push(Head {
            staff,
            clef,
            clef_change,
            step: p.step(clef),
            accidental,
            shifted: false,
        });
    }
    // Seconds in a chord: the upper note goes right of the lower (the song is sorted by beat,
    // then key, so a chord's notes on a staff come up from the lowest).
    for i in 1..heads.len() {
        let (Some(a), Some(b), Some(na), Some(nb)) = (
            heads.get(i.wrapping_sub(1)).copied(),
            heads.get(i).copied(),
            song.notes.get(i.wrapping_sub(1)),
            song.notes.get(i),
        ) else {
            continue;
        };
        let second = (na.beat - nb.beat).abs() < 1e-6 && a.staff == b.staff && b.step.wrapping_sub(a.step) == 1;
        if second
            && !a.shifted
            && let Some(h) = heads.get_mut(i)
        {
            h.shifted = true;
        }
    }
    heads
}

/// The key in force at `beat`: `sig` sharps or flats, or the song's last key change by then.
#[must_use]
pub fn key_at(song: &Song, sig: i8, beat: f64) -> i8 {
    song.keys
        .iter()
        .rfind(|&&(b, _)| b <= beat + 1e-6)
        .map_or(sig, |&(_, k)| k)
}

/// The ledger lines a note `step`s above its staff's bottom line needs, as steps.
#[must_use]
pub fn ledger_lines(step: i32) -> Vec<i32> {
    if step <= -2 {
        (step.wrapping_div(2)..=-1).map(|i| i.wrapping_mul(2)).collect()
    } else if step >= 10 {
        (5..=step.wrapping_div(2)).map(|i| i.wrapping_mul(2)).collect()
    } else {
        Vec::new()
    }
}

/// The staves `song` needs: the grand staff, or the one staff when only one hand plays (and
/// the song does not ask for both).
#[must_use]
pub fn staves(song: &Song) -> Vec<Clef> {
    let right = song.notes.iter().any(|n| n.hand == Hand::Right);
    let left = song.notes.iter().any(|n| n.hand == Hand::Left);
    match (right, left) {
        _ if song.grand => vec![Clef::Treble, Clef::Bass],
        (true, false) => vec![Clef::Treble],
        (false, true) => vec![Clef::Bass],
        _ => vec![Clef::Treble, Clef::Bass],
    }
}

/// The smallest gap between two notes' beats, one after the other (a beat with none).
#[must_use]
pub fn closest_beats(song: &Song) -> f64 {
    song.notes
        .windows(2)
        .filter_map(|w| match w {
            [a, b] if b.beat - a.beat > 1e-3 => Some(b.beat - a.beat),
            _ => None,
        })
        .fold(1.0, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingering::{Exercise, Kind, Scale};
    use crate::song::Note;

    #[test]
    fn pitches_are_placed_by_their_spelling() {
        // Middle C, C4: 28; B#3 on B3's place; Cb4 on C4's.
        assert_eq!(Pitch::new(60, 0), Pitch { diatonic: 28, alter: 0 });
        assert_eq!(Pitch::new(60, 6), Pitch { diatonic: 27, alter: 1 });
        assert_eq!(
            Pitch::new(59, 0),
            Pitch {
                diatonic: 28,
                alter: -1
            }
        );
        assert_eq!(
            Pitch::new(61, 1),
            Pitch {
                diatonic: 29,
                alter: -1
            }
        );
        assert_eq!(Pitch::new(67, 3), Pitch { diatonic: 31, alter: 2 }); // F##4
        // On the staves: E4 the treble's bottom line, G2 the bass's, middle C a ledger line
        // below the one and above the other.
        assert_eq!(Pitch::new(64, 2).step(Clef::Treble), 0);
        assert_eq!(Pitch::new(43, 4).step(Clef::Bass), 0);
        assert_eq!(Pitch::new(60, 0).step(Clef::Treble), -2);
        assert_eq!(Pitch::new(60, 0).step(Clef::Bass), 10);
    }

    #[test]
    fn ledger_lines_for_notes_off_the_staff() {
        assert_eq!(ledger_lines(-2), vec![-2]); // middle C on the treble staff
        assert_eq!(ledger_lines(-1), Vec::<i32>::new()); // D4, below the bottom line
        assert_eq!(ledger_lines(-5), vec![-4, -2]);
        assert_eq!(ledger_lines(9), Vec::<i32>::new()); // G5, above the top line
        assert_eq!(ledger_lines(10), vec![10]);
        assert_eq!(ledger_lines(13), vec![10, 12]);
        assert_eq!(ledger_lines(4), Vec::<i32>::new());
    }

    fn song(notes: &[(f64, u8, u8, Hand)]) -> Song {
        Song {
            name: String::new(),
            notes: notes
                .iter()
                .map(|&(beat, key, letter, hand)| Note {
                    key,
                    hand,
                    finger: None,
                    beat,
                    len: 1.0,
                    velocity: 80,
                    letter,
                })
                .collect(),
            bpm: None,
            key: None,
            per_beat: 1,
            breaks: Vec::new(),
            endless: false,
            grand: false,
            only: None,
            keys: Vec::new(),
        }
    }

    fn accidentals(s: &Song, sig: i8) -> Vec<Option<i8>> {
        heads(s, sig).iter().map(|h| h.accidental).collect()
    }

    #[test]
    fn the_key_signature_needs_no_accidentals() {
        // D major: F# and C# are in the signature.
        let d = Scale {
            root: 2,
            kind: Kind::Major,
        };
        let s = Song::scale(d, Exercise::default());
        assert!(accidentals(&s, d.key_signature()).iter().all(Option::is_none));
        // Without a signature, each F# and C# gets its sharp (once a bar).
        assert!(accidentals(&s, 0).contains(&Some(1)));
    }

    #[test]
    fn accidentals_hold_to_the_bar_line() {
        use Hand::Right;
        // A minor: G#, G#, then a new bar, G#; then G natural in the same bar.
        let s = song(&[
            (0.0, 68, 4, Right),
            (1.0, 68, 4, Right),
            (4.0, 68, 4, Right),
            (5.0, 67, 4, Right),
        ]);
        assert_eq!(accidentals(&s, 0), vec![Some(1), None, Some(1), Some(0)]);
        // In F major (one flat) a B natural needs its sign, a Bb none.
        let s = song(&[(0.0, 71, 6, Right), (4.0, 70, 6, Right)]);
        assert_eq!(accidentals(&s, -1), vec![Some(0), None]);
    }

    #[test]
    fn accidentals_are_per_staff_and_octave() {
        use Hand::{Left, Right};
        // F#4 then F#5 in G major... none; in C major each its own sharp, and each hand its own.
        let s = song(&[
            (0.0, 66, 3, Right),
            (1.0, 78, 3, Right),
            (2.0, 54, 3, Left),
            (3.0, 66, 3, Right),
        ]);
        assert_eq!(accidentals(&s, 1), vec![None, None, None, None]);
        assert_eq!(accidentals(&s, 0), vec![Some(1), Some(1), Some(1), None]);
    }

    #[test]
    fn the_upper_note_of_a_second_moves_right() {
        use Hand::Right;
        let s = song(&[
            (0.0, 60, 0, Right),
            (0.0, 62, 1, Right),
            (0.0, 64, 2, Right),
            (1.0, 65, 3, Right),
        ]);
        let shifted: Vec<bool> = heads(&s, 0).iter().map(|h| h.shifted).collect();
        // C D E: D moves right; E is a second above D but D already moved, so E stays.
        assert_eq!(shifted, vec![false, true, false, false]);
    }

    #[test]
    fn the_left_hand_reads_treble_clef_high_up() {
        // D major, two octaves hands together: the left hand climbs D3 to D5 and back.
        let d = Scale {
            root: 2,
            kind: Kind::Major,
        };
        let s = Song::scale(
            d,
            Exercise {
                octaves: 2,
                ..Exercise::default()
            },
        );
        let left: Vec<(u8, Head)> = s
            .notes
            .iter()
            .zip(heads(&s, d.key_signature()))
            .filter(|(n, _)| n.hand == Hand::Left)
            .map(|(n, h)| (n.key, h))
            .collect();
        let changes: Vec<(u8, Clef)> = left
            .iter()
            .filter(|(_, h)| h.clef_change)
            .map(|&(k, h)| (k, h.clef))
            .collect();
        // Up at E4 (64) into the treble clef, down at A3 (57) back into the bass clef.
        assert_eq!(changes, vec![(64, Clef::Treble), (57, Clef::Bass)]);
        // In the treble clef the top D5 sits on the staff, not on ledger lines.
        let top = left.iter().find(|(k, _)| *k == 74).unwrap().1;
        assert_eq!((top.staff, top.clef, top.step), (Clef::Bass, Clef::Treble, 6));
        // The right hand stays in the treble clef.
        assert!(
            s.notes
                .iter()
                .zip(heads(&s, 2))
                .filter(|(n, _)| n.hand == Hand::Right)
                .all(|(_, h)| h.clef == Clef::Treble)
        );
    }

    #[test]
    fn one_note_out_of_range_keeps_its_ledger_lines() {
        use Hand::Left;
        // C3 E3 G3, one E4, then back down: no clef there and back.
        let s = song(&[
            (0.0, 48, 0, Left),
            (1.0, 52, 2, Left),
            (2.0, 55, 4, Left),
            (3.0, 64, 2, Left),
            (4.0, 55, 4, Left),
        ]);
        assert!(heads(&s, 0).iter().all(|h| h.clef == Clef::Bass && !h.clef_change));
        // A left hand that starts high starts in the treble clef, without a change sign.
        let s = song(&[(0.0, 64, 2, Left), (1.0, 65, 3, Left), (2.0, 67, 4, Left)]);
        assert!(heads(&s, 0).iter().all(|h| h.clef == Clef::Treble && !h.clef_change));
    }

    #[test]
    fn one_hand_gets_one_staff() {
        use Hand::{Left, Right};
        assert_eq!(staves(&song(&[(0.0, 60, 0, Right)])), vec![Clef::Treble]);
        assert_eq!(staves(&song(&[(0.0, 48, 0, Left)])), vec![Clef::Bass]);
        assert_eq!(
            staves(&song(&[(0.0, 48, 0, Left), (0.0, 60, 0, Right)])),
            vec![Clef::Treble, Clef::Bass]
        );
    }
}
