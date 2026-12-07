//! Musical things as words, the user's way: notes by the chosen naming (ABC, AHC or Do Re Mi),
//! keys, scales, chords, intervals, the sight-reading lessons, in the UI's language.
//!
//! The music crate hands over values ([`Spelled`] notes, a chord's parts, a lesson's index);
//! the English names it keeps are ids (the history stores them) and test output, never shown.

use crate::i18n::{Lang, tr};
use onezan_music::chords::{Chord, Spelled};
use onezan_music::fingering::{Hand, Hands, Kind, Scale};
use onezan_music::reading::{Item, LESSONS, Layer, Lesson, lesson_index};
use onezan_music::song::Key;
use std::sync::atomic::{AtomicU8, Ordering};

/// How notes are named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    /// C D E F G A B, sharps and flats as # and b (English).
    Abc,
    /// C D E F G A H, Cis, Es, B for B flat (German).
    Ahc,
    /// Do Re Mi Fa Sol La Si, fixed do (Romance languages, Russian).
    DoReMi,
}

impl Naming {
    pub const ALL: [Self; 3] = [Self::Abc, Self::Ahc, Self::DoReMi];

    /// Its id in the settings file.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Abc => "abc",
            Self::Ahc => "ahc",
            Self::DoReMi => "doremi",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|n| n.id() == id)
    }

    /// The naming the learners of `lang` are taught.
    #[must_use]
    pub const fn of(lang: Lang) -> Self {
        match lang {
            Lang::English => Self::Abc,
            Lang::German => Self::Ahc,
        }
    }

    /// For the menu: "C D E … B", with an example of the difference.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Abc => tr!("naming-abc"),
            Self::Ahc => tr!("naming-ahc"),
            Self::DoReMi => tr!("naming-doremi"),
        }
    }

    const fn index(self) -> u8 {
        match self {
            Self::Abc => 0,
            Self::Ahc => 1,
            Self::DoReMi => 2,
        }
    }
}

/// The choice, by index. Each test thread has its own, so tests can switch it.
#[cfg(not(test))]
static NAMING: AtomicU8 = AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    static NAMING: AtomicU8 = const { AtomicU8::new(0) };
}

fn store_naming(i: u8) {
    #[cfg(not(test))]
    NAMING.store(i, Ordering::Relaxed);
    #[cfg(test)]
    NAMING.with(|c| c.store(i, Ordering::Relaxed));
}

fn load_naming() -> u8 {
    let i;
    #[cfg(not(test))]
    {
        i = NAMING.load(Ordering::Relaxed);
    }
    #[cfg(test)]
    {
        i = NAMING.with(|c| c.load(Ordering::Relaxed));
    }
    i
}

/// Names notes `naming`'s way from now on.
pub fn set(naming: Naming) {
    store_naming(naming.index());
}

/// The naming in use.
#[must_use]
pub fn naming() -> Naming {
    let i = load_naming();
    Naming::ALL.into_iter().find(|n| n.index() == i).unwrap_or(Naming::Abc)
}

/// A note as written, without its octave: "F#", "Fis", "Fa#".
#[must_use]
pub fn note(s: Spelled) -> String {
    note_in(naming(), s)
}

fn note_in(naming: Naming, s: Spelled) -> String {
    match naming {
        Naming::Abc => s.name(),
        Naming::Ahc => german(s),
        Naming::DoReMi => {
            const SYLLABLES: [&str; 7] = ["Do", "Re", "Mi", "Fa", "Sol", "La", "Si"];
            let syllable = SYLLABLES.get(usize::from(s.letter % 7)).copied().unwrap_or("?");
            format!("{syllable}{}", signs(s.alter))
        }
    }
}

/// The accidentals as signs: "#", "b", "##", "bb".
const fn signs(alter: i8) -> &'static str {
    match alter {
        1 => "#",
        2 => "##",
        -1 => "b",
        -2 => "bb",
        _ => "",
    }
}

/// The German name: a syllable for each accidental (Fis, Fisis, Des, Deses), with the vowels'
/// short forms (Es, As, Eses, Ases) and B for B flat, H for B.
fn german(s: Spelled) -> String {
    match (s.letter % 7, s.alter) {
        (6, 0) => "H".to_owned(),
        (6, -1) => "B".to_owned(),
        (6, -2) => "Heses".to_owned(),
        (2, -1) => "Es".to_owned(),
        (2, -2) => "Eses".to_owned(),
        (5, -1) => "As".to_owned(),
        (5, -2) => "Asas".to_owned(),
        (letter, alter) => {
            let base = ["C", "D", "E", "F", "G", "A", "H"]
                .get(usize::from(letter))
                .copied()
                .unwrap_or("?");
            let syllables = match alter {
                1 => "is",
                2 => "isis",
                -1 => "es",
                -2 => "eses",
                _ => "",
            };
            format!("{base}{syllables}")
        }
    }
}

/// A note with its octave (scientific: middle C is C4): "F#4", "Fis4", "Fa#4".
#[must_use]
pub fn note_at(s: Spelled, octave: i32) -> String {
    format!("{}{octave}", note(s))
}

/// A note read in sight reading: "Bb3", "B3", "Sib3".
#[must_use]
pub fn item(it: Item) -> String {
    let letter = u8::try_from(it.diatonic.rem_euclid(7)).unwrap_or(0);
    note_at(
        Spelled {
            letter,
            alter: it.alter,
        },
        it.diatonic.div_euclid(7),
    )
}

/// The tonic for a key's name: the note, and the same in lower case (German writes minor keys
/// in lower case: fis-Moll).
fn tonic_args(s: Spelled) -> (String, String) {
    let n = note(s);
    let lower = n.to_lowercase();
    (n, lower)
}

/// A key: "Bb major", "B-Dur"; "F# minor", "fis-Moll".
#[must_use]
pub fn key(k: Key) -> String {
    let (tonic, lower) = tonic_args(k.tonic());
    if k.minor {
        tr!("key-minor", tonic = tonic, lower = lower)
    } else {
        tr!("key-major", tonic = tonic)
    }
}

/// A scale: "D major", "D-Dur"; "F# harmonic minor", "fis-Moll harmonisch".
#[must_use]
pub fn scale(s: Scale) -> String {
    let (tonic, lower) = tonic_args(s.root_spelled());
    match s.kind {
        Kind::Major => tr!("scale-major", tonic = tonic),
        Kind::NaturalMinor => tr!("scale-natural-minor", tonic = tonic, lower = lower),
        Kind::HarmonicMinor => tr!("scale-harmonic-minor", tonic = tonic, lower = lower),
        Kind::MelodicMinor => tr!("scale-melodic-minor", tonic = tonic, lower = lower),
    }
}

/// A scale's I chord: "C major", "fis-Moll".
#[must_use]
pub fn tonic_chord(s: Scale) -> String {
    let (tonic, lower) = tonic_args(s.root_spelled());
    if s.kind == Kind::Major {
        tr!("chord-major", root = tonic)
    } else {
        tr!("chord-minor", root = tonic, lower = lower)
    }
}

/// Which hands play a scale: "hands together", "beide Hände".
#[must_use]
pub fn hands(h: Hands) -> String {
    match h {
        Hands::Together => tr!("hands-together"),
        Hands::Right => tr!("hands-right"),
        Hands::Left => tr!("hands-left"),
        Hands::Contrary => tr!("hands-contrary"),
    }
}

/// A hand, to start a sentence: "Right hand", "Rechte Hand".
#[must_use]
pub fn hand(h: Hand) -> String {
    match h {
        Hand::Right => tr!("hand-right"),
        Hand::Left => tr!("hand-left"),
    }
}

/// A chord's symbol: "C/E", "Hm7", "Rem7".
#[must_use]
pub fn chord_symbol(c: &Chord) -> String {
    let bass = c.bass.map_or_else(String::new, |b| format!("/{}", note(b)));
    format!("{}{}{bass}", note(c.root), c.quality)
}

/// A chord's name: "C major, first inversion", "C-Dur, 1. Umkehrung".
#[must_use]
pub fn chord_name(c: &Chord) -> String {
    let (root, lower) = tonic_args(c.root);
    let name = match c.quality {
        "" => tr!("chord-major", root = root),
        "m" => tr!("chord-minor", root = root, lower = lower),
        "dim" => tr!("chord-dim", root = root),
        "aug" => tr!("chord-aug", root = root),
        "sus4" => tr!("chord-sus4", root = root),
        "sus2" => tr!("chord-sus2", root = root),
        "7" => tr!("chord-7", root = root),
        "maj7" => tr!("chord-maj7", root = root),
        "m7" => tr!("chord-m7", root = root, lower = lower),
        "m7b5" => tr!("chord-m7b5", root = root),
        "dim7" => tr!("chord-dim7", root = root),
        "6" => tr!("chord-6", root = root),
        "m6" => tr!("chord-m6", root = root, lower = lower),
        "mMaj7" => tr!("chord-mmaj7", root = root, lower = lower),
        "7sus4" => tr!("chord-7sus4", root = root),
        "add9" => tr!("chord-add9", root = root),
        "madd9" => tr!("chord-madd9", root = root, lower = lower),
        "9" => tr!("chord-9", root = root),
        "maj9" => tr!("chord-maj9", root = root),
        "m9" => tr!("chord-m9", root = root, lower = lower),
        other => format!("{} {other}", note(c.root)),
    };
    match (c.bass, c.inversion) {
        (Some(_), Some(n)) => tr!("chord-inversion", chord = name, n = n),
        (Some(b), None) => tr!("chord-bass", chord = name, bass = note(b)),
        (None, _) => name,
    }
}

/// Notes in a row: "E G C".
#[must_use]
pub fn notes(tones: &[Spelled]) -> String {
    tones.iter().map(|&t| note(t)).collect::<Vec<_>>().join(" ")
}

/// An interval of `semitones` (1 to 11; 12 the octave): "major third", "große Terz".
#[must_use]
pub fn interval(semitones: u8) -> String {
    match semitones {
        0 => tr!("interval-unison"),
        1 => tr!("interval-minor-second"),
        2 => tr!("interval-major-second"),
        3 => tr!("interval-minor-third"),
        4 => tr!("interval-major-third"),
        5 => tr!("interval-fourth"),
        6 => tr!("interval-tritone"),
        7 => tr!("interval-fifth"),
        8 => tr!("interval-minor-sixth"),
        9 => tr!("interval-major-sixth"),
        10 => tr!("interval-minor-seventh"),
        11 => tr!("interval-major-seventh"),
        _ => tr!("interval-octave"),
    }
}

/// A sight-reading lesson's name: "Right hand, C position", "Rechte Hand, C-Lage".
#[must_use]
pub fn lesson(l: &Lesson) -> String {
    let hand = hand(l.hand);
    let at = |diatonic: i32, alter: i8| {
        note(Spelled {
            letter: u8::try_from(diatonic.rem_euclid(7)).unwrap_or(0),
            alter,
        })
    };
    let position = || at(l.tonic, 0);
    let key = |minor: bool| key(Key { sharps: l.sig, minor });
    match lesson_index(l) {
        0..=5 => tr!("lesson-position", hand = hand, note = position()),
        6 | 7 => tr!("lesson-position-wide", hand = hand, note = position()),
        8 => tr!("lesson-treble-staff", hand = hand),
        9 => tr!("lesson-bass-staff", hand = hand),
        10 | 11 => tr!("lesson-ledger-lines", hand = hand),
        12 | 13 => tr!("lesson-key", hand = hand, key = key(false)),
        _ => {
            // A minor with its raised seventh: the note with a sign.
            let raised = l
                .notes
                .iter()
                .find(|n| n.1 != 0)
                .map_or_else(String::new, |n| at(n.0, n.1));
            tr!("lesson-key-with", hand = hand, key = key(true), note = raised)
        }
    }
}

/// The lesson at `index` in [`LESSONS`].
#[must_use]
pub fn lesson_at(index: usize) -> String {
    LESSONS.get(index).map_or_else(String::new, lesson)
}

/// A layer, short, for a column: "3rd", "Terz".
#[must_use]
pub fn layer(l: Layer) -> String {
    match l {
        Layer::Step => tr!("layer-step"),
        Layer::Third => tr!("layer-third"),
        Layer::Fourth => tr!("layer-fourth"),
        Layer::Fifth => tr!("layer-fifth"),
        Layer::Wide => tr!("layer-wide"),
        Layer::First => tr!("layer-first"),
    }
}

/// After a note's name: "after a 3rd", "nach einer Terz".
#[must_use]
pub fn layer_after(l: Layer) -> String {
    match l {
        Layer::Step => tr!("layer-after-step"),
        Layer::Third => tr!("layer-after-third"),
        Layer::Fourth => tr!("layer-after-fourth"),
        Layer::Fifth => tr!("layer-after-fifth"),
        Layer::Wide => tr!("layer-after-wide"),
        Layer::First => tr!("layer-after-first"),
    }
}

/// The largest move of a step: "steps", "skips (3rds)".
#[must_use]
pub fn moves(m: u8) -> String {
    match m {
        0 | 1 => tr!("moves-steps"),
        2 => tr!("moves-skips"),
        3 => tr!("moves-fourths"),
        _ => tr!("moves-fifths"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(letter: u8, alter: i8) -> Spelled {
        Spelled { letter, alter }
    }

    #[test]
    fn notes_are_named_each_way() {
        let all = |n: Naming| {
            [
                sp(0, 0),
                sp(3, 1),
                sp(6, -1),
                sp(6, 0),
                sp(2, -1),
                sp(5, -1),
                sp(1, -1),
                sp(4, 2),
            ]
            .map(|s| note_in(n, s))
        };
        assert_eq!(all(Naming::Abc), ["C", "F#", "Bb", "B", "Eb", "Ab", "Db", "G##"]);
        assert_eq!(all(Naming::Ahc), ["C", "Fis", "B", "H", "Es", "As", "Des", "Gisis"]);
        assert_eq!(
            all(Naming::DoReMi),
            ["Do", "Fa#", "Sib", "Si", "Mib", "Lab", "Reb", "Sol##"]
        );
        assert_eq!(german(sp(6, -2)), "Heses");
        assert_eq!(german(sp(2, -2)), "Eses");
        assert_eq!(german(sp(6, 1)), "His");
    }

    /// Runs `f` with the language and naming set, and puts them back.
    fn with<T>(lang: Lang, naming: Naming, f: impl FnOnce() -> T) -> T {
        crate::i18n::set(lang);
        set(naming);
        let out = f();
        crate::i18n::set(Lang::English);
        set(Naming::Abc);
        out
    }

    #[test]
    fn the_lessons_read_in_english_as_the_music_crate_names_them() {
        with(Lang::English, Naming::Abc, || {
            for l in &LESSONS {
                assert_eq!(lesson(l), l.name);
            }
            // Scales read as their ids do (the history's keys).
            for s in Scale::all() {
                assert_eq!(scale(s), s.name());
            }
            assert_eq!(
                tonic_chord(Scale {
                    root: 9,
                    kind: Kind::HarmonicMinor
                }),
                "A minor"
            );
            assert_eq!(
                tonic_chord(Scale {
                    root: 6,
                    kind: Kind::Major
                }),
                "F# major"
            );
        });
    }

    #[test]
    fn keys_scales_and_lessons_in_german() {
        with(Lang::German, Naming::Ahc, || {
            let s = |root, kind| scale(Scale { root, kind });
            assert_eq!(s(2, Kind::Major), "D-Dur");
            assert_eq!(s(6, Kind::HarmonicMinor), "fis-Moll harmonisch");
            assert_eq!(s(10, Kind::Major), "B-Dur");
            assert_eq!(s(3, Kind::NaturalMinor), "es-Moll natürlich");
            assert_eq!(lesson_at(0), "Rechte Hand, C-Lage");
            assert_eq!(
                tonic_chord(Scale {
                    root: 9,
                    kind: Kind::HarmonicMinor
                }),
                "a-Moll"
            );
            assert_eq!(
                tonic_chord(Scale {
                    root: 6,
                    kind: Kind::Major
                }),
                "Fis-Dur"
            );
            assert_eq!(lesson_at(14), "Rechte Hand, a-Moll mit Gis");
        });
    }

    #[test]
    fn chords_are_named_the_users_way() {
        use onezan_music::chords::{Reading, read};
        let chord = |keys: &[u8]| match read(keys) {
            Some(Reading::Chord(c)) => c,
            other => panic!("{other:?}"),
        };
        // B, D#, F#, A over D#: B7 in its first inversion.
        let b7 = chord(&[63, 66, 69, 71]);
        with(Lang::English, Naming::Abc, || {
            assert_eq!(chord_symbol(&b7), b7.symbol);
            assert_eq!(chord_name(&b7), b7.name);
            assert_eq!(notes(&b7.tones), b7.notes);
        });
        with(Lang::German, Naming::Ahc, || {
            assert_eq!(chord_symbol(&b7), "H7/Dis");
            assert_eq!(notes(&b7.tones), "Dis Fis A H");
            assert_eq!(chord_name(&b7), "H-Dominantseptakkord, 1. Umkehrung");
        });
        with(Lang::English, Naming::DoReMi, || {
            assert_eq!(chord_symbol(&b7), "Si7/Re#");
        });
    }
}
