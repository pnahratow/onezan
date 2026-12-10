//! Songs and playing them: what the app shows as falling notes or on the staff.
//!
//! - [`Song`]: the notes, in beats, with the hand that plays each and its finger if known. Made
//!   from a scale ([`Song::scale`]) or read from a Standard MIDI File ([`Song::from_midi`]).
//! - [`Run`]: one play through a song. It keeps the clock and judges the keys pressed: in time
//!   with the metronome (a note counts when played within a short window of its beat), or
//!   waiting (the notes stop at the keys until they are played).

use crate::fingering::{Exercise, Hand, Kind, Scale};
use std::collections::BTreeMap;

/// Beats counted in before the first note.
pub const COUNT_IN: f64 = 4.0;

/// A note counts as on time within this much of its beat (or less at fast tempos).
const ON_TIME_SECS: f64 = 0.15;

/// A note of a song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub key: u8,
    pub hand: Hand,
    pub finger: Option<u8>,
    /// When it starts, in beats from the song's start.
    pub beat: f64,
    /// How long it is held, in beats.
    pub len: f64,
    /// How hard it is struck (1 to 127), when the app plays it.
    pub velocity: u8,
    /// The letter it is written with (0 = C), for its name: [`Note::name`].
    pub letter: u8,
}

impl Note {
    /// Its name as written: "F#", "Bb", "E#".
    #[must_use]
    pub fn name(&self) -> String {
        self.spelled().name()
    }

    /// How it is written, as a value.
    #[must_use]
    pub fn spelled(&self) -> crate::chords::Spelled {
        crate::chords::Spelled::of(self.letter, self.key % 12)
    }
}

/// Why a MIDI file could not be read as a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiError {
    /// Not a Standard MIDI File: the parser's reason (English, from midly).
    NotMidi(String),
    /// A MIDI file with no notes in it.
    NoNotes,
}

impl std::fmt::Display for MidiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotMidi(why) => write!(f, "not a MIDI file: {why}"),
            Self::NoNotes => write!(f, "the file has no notes"),
        }
    }
}

/// What falls: notes sorted by their beat.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Song {
    pub name: String,
    pub notes: Vec<Note>,
    /// The tempo the song was written at, if it says (a MIDI file does).
    pub bpm: Option<u32>,
    /// Its key, if the file says (notation programs write it; recordings often do not).
    pub key: Option<Key>,
    /// Notes to a beat at the most (a scale exercise's; 1 for a file): the judging window
    /// narrows with it, so a note is never taken for its neighbour.
    pub per_beat: u8,
    /// Beats where a new line of music starts on the staff, whatever room is left (bar
    /// starts): the sight-reading trainer's phrases each take a line.
    pub breaks: Vec<f64>,
    /// Key changes on the staff: from this beat (a line's start) on, this many sharps
    /// (positive) or flats (negative).
    pub keys: Vec<(f64, i8)>,
    /// More is added as it is played (the sight-reading trainer): no end on the staff.
    pub endless: bool,
    /// Both staves, even while only one hand has notes (free play: the other may come in).
    pub grand: bool,
    /// The hand practised, `None`: both. The other hand's notes are not waited for or judged:
    /// they go by (and the app may play them).
    pub only: Option<Hand>,
}

/// A key as a MIDI file gives it: its signature's sharps (positive) or flats (negative), and
/// major or minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub sharps: i8,
    pub minor: bool,
}

impl Key {
    /// Every key a signature can give: major, then minor, each from seven flats to seven
    /// sharps.
    pub fn all() -> impl Iterator<Item = Self> {
        [false, true]
            .into_iter()
            .flat_map(|minor| (-7..=7).map(move |sharps| Self { sharps, minor }))
    }

    /// The key named `name` ([`Key::name`]).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().find(|k| k.name() == name)
    }

    /// The key with this tonic (pitch class) and mode, in the signature with fewer
    /// accidentals (Db major, not C# major).
    fn of_tonic(pc: u8, minor: bool) -> Option<Self> {
        Self::all()
            .filter(|k| k.minor == minor && k.scale().root == pc % 12)
            .min_by_key(|k| k.sharps.unsigned_abs())
    }

    /// Its place round the circle of fifths, 0 (seven flats) to 14 (seven sharps).
    fn fifths(self) -> usize {
        usize::try_from(self.sharps.clamp(-7, 7).saturating_add(7)).unwrap_or(7)
    }

    /// The scale of this key: major, or natural minor for a minor key.
    #[must_use]
    pub fn scale(self) -> Scale {
        // The tonic's pitch class round the circle of fifths, from seven flats to seven sharps.
        const MAJOR: [u8; 15] = [11, 6, 1, 8, 3, 10, 5, 0, 7, 2, 9, 4, 11, 6, 1];
        const MINOR: [u8; 15] = [8, 3, 10, 5, 0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10];
        let i = self.fifths();
        let (roots, kind) = if self.minor {
            (MINOR, Kind::NaturalMinor)
        } else {
            (MAJOR, Kind::Major)
        };
        Scale {
            root: roots.get(i).copied().unwrap_or(0),
            kind,
        }
    }

    /// The tonic as the key writes it (Bb, F#), as a value.
    #[must_use]
    pub fn tonic(self) -> crate::chords::Spelled {
        let name = self.name();
        let letter = crate::chords::LETTERS
            .iter()
            .position(|l| name.starts_with(l))
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(0);
        crate::chords::Spelled::of(letter, self.scale().root % 12)
    }

    /// "Bb major", "F# minor".
    #[must_use]
    pub fn name(self) -> String {
        // Round the circle of fifths from seven flats to seven sharps.
        const MAJOR: [&str; 15] = [
            "Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#",
        ];
        const MINOR: [&str; 15] = [
            "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#",
        ];
        let i = self.fifths();
        let (names, kind) = if self.minor { (MINOR, "minor") } else { (MAJOR, "major") };
        format!("{} {kind}", names.get(i).copied().unwrap_or("C"))
    }
}

impl Song {
    /// The scale played as `exercise` (see [`Exercise::lines`]), a note per beat, with its
    /// fingering, as the keyboard shows it.
    #[must_use]
    pub fn scale(s: Scale, exercise: Exercise) -> Self {
        let per_beat = exercise.per_beat.clamp(1, 4);
        let mut notes = Vec::new();
        for (hand, line) in exercise.lines(s) {
            let last = line.len().saturating_sub(1);
            for (i, (key, finger)) in line.into_iter().enumerate() {
                notes.push(Note {
                    key,
                    hand,
                    finger: Some(finger),
                    velocity: 80,
                    letter: s.letter(key),
                    beat: f64::from(u32::try_from(i).unwrap_or(u32::MAX)) / f64::from(per_beat),
                    len: if i == last { 2.0 } else { 1.0 / f64::from(per_beat) },
                });
            }
        }
        notes.sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.key.cmp(&b.key)));
        Self {
            name: exercise_name(s, exercise),
            notes,
            bpm: None,
            key: None,
            per_beat,
            breaks: Vec::new(),
            endless: false,
            grand: false,
            only: None,
            keys: Vec::new(),
        }
    }

    /// Reads a Standard MIDI File. Every channel but the drums (10) counts. Hands: a file with
    /// a part per hand (a track or a channel each, as notation programs write piano music) gets
    /// them from the parts' names ("left", "LH", "bass", ...) or else from the pitch, each part
    /// the hand of the highest or the lowest part, whichever it is closer to; with one part,
    /// the hands are followed through the notes ([`crate::hands::split`]). Tempo changes are not
    /// followed: the notes stay on their beats, and the first tempo is the song's.
    ///
    /// # Errors
    ///
    /// When the file is not a MIDI file, or has no notes.
    pub fn from_midi(bytes: &[u8], name: &str) -> Result<Self, MidiError> {
        use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
        let smf = Smf::parse(bytes).map_err(|e| MidiError::NotMidi(e.to_string()))?;
        // Beats per tick (a quarter note is a beat). Timecode files: at 120 BPM, two beats a second.
        let per_tick = match smf.header.timing {
            Timing::Metrical(ppq) => 1.0 / f64::from(ppq.as_int().max(1)),
            Timing::Timecode(fps, sub) => 2.0 / (f64::from(fps.as_f32()) * f64::from(sub.max(1))),
        };
        // The first tempo, in microseconds a beat.
        let mut tempo: Option<u32> = None;
        // The first key signature.
        let mut key: Option<Key> = None;
        // Per part: the notes of a channel of a track.
        let mut parts: BTreeMap<(usize, u8), Part> = BTreeMap::new();
        for (t, track) in smf.tracks.iter().enumerate() {
            // u32 ticks: 4e9 is far beyond any song.
            let mut tick: u32 = 0;
            let mut name_of_track = String::new();
            // Sounding notes: (channel, the note so far).
            let mut open: Vec<(u8, Played)> = Vec::new();
            for ev in track {
                tick = tick.saturating_add(ev.delta.as_int());
                let beat = f64::from(tick) * per_tick;
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                        tempo.get_or_insert_with(|| us.as_int().max(1));
                    }
                    TrackEventKind::Meta(MetaMessage::KeySignature(sharps, minor)) => {
                        key.get_or_insert(Key { sharps, minor });
                    }
                    TrackEventKind::Meta(MetaMessage::TrackName(n) | MetaMessage::InstrumentName(n)) => {
                        if !name_of_track.is_empty() {
                            name_of_track.push(' ');
                        }
                        name_of_track.push_str(&String::from_utf8_lossy(n));
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let ch = channel.as_int();
                        if ch == 9 {
                            continue;
                        }
                        let (key, vel) = match message {
                            MidiMessage::NoteOn { key, vel } => (key.as_int(), vel.as_int()),
                            MidiMessage::NoteOff { key, .. } => (key.as_int(), 0),
                            _ => continue,
                        };
                        if let Some(i) = open.iter().position(|(c, n)| *c == ch && n.key == key) {
                            // A note on for a sounding key ends it first.
                            let (_, note) = open.swap_remove(i);
                            let p = parts.entry((t, ch)).or_default();
                            if p.name.is_empty() {
                                p.name.clone_from(&name_of_track);
                            }
                            p.notes.push(Played {
                                len: beat - note.beat,
                                ..note
                            });
                        }
                        if vel > 0 {
                            let note = Played {
                                key,
                                beat,
                                len: 0.0,
                                velocity: vel,
                            };
                            open.push((ch, note));
                        }
                    }
                    _ => {}
                }
            }
        }
        let parts: Vec<Part> = parts.into_values().filter(|p| !p.notes.is_empty()).collect();
        if parts.is_empty() {
            return Err(MidiError::NoNotes);
        }
        let hands = hands_of(&parts);
        let signature = key.map(|k| k.sharps);
        let first = parts
            .iter()
            .flat_map(|p| p.notes.iter().map(|n| n.beat))
            .fold(f64::INFINITY, f64::min);
        // Start on the beat the first note is in, keeping the notes' place in the beat.
        let shift = first.floor();
        let mut notes: Vec<Note> = parts
            .iter()
            .zip(hands)
            .flat_map(|(p, hands)| {
                p.notes.iter().zip(hands).map(move |(n, hand)| Note {
                    key: n.key,
                    hand,
                    finger: None,
                    velocity: n.velocity,
                    letter: crate::chords::letter_of(n.key % 12, signature),
                    beat: n.beat - shift,
                    len: n.len.max(0.05),
                })
            })
            .collect();
        notes.sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.key.cmp(&b.key)));
        Ok(Self {
            name: name.to_owned(),
            notes,
            key,
            per_beat: 1,
            bpm: tempo.and_then(bpm_of),
            ..Self::default()
        })
    }

    /// The key the notes sound in, for a file that does not say: the major or minor key whose
    /// profile (Krumhansl and Kessler's ratings of how well each note fits a key) matches best
    /// how long each pitch class sounds. `None` without notes.
    #[must_use]
    pub fn guess_key(&self) -> Option<Key> {
        // How well each degree fits, from the tonic up by semitones (Krumhansl 1990).
        const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
        const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
        let mut sounding = [0.0f64; 12];
        for n in &self.notes {
            if let Some(d) = sounding.get_mut(usize::from(n.key % 12)) {
                *d += n.len;
            }
        }
        if sounding.iter().all(|&d| d <= 0.0) {
            return None;
        }
        let fit = |profile: &[f64; 12], tonic: usize| {
            let mut rotated = *profile;
            rotated.rotate_right(tonic % 12);
            correlation(&sounding, &rotated)
        };
        (0u8..12)
            .flat_map(|t| [(t, false), (t, true)])
            .map(|(t, minor)| {
                let profile = if minor { &MINOR } else { &MAJOR };
                (t, minor, fit(profile, usize::from(t)))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .and_then(|(t, minor, _)| Key::of_tonic(t, minor))
    }

    /// Writes the song in `key` (`None`: none known): its signature, and each note spelled by
    /// it.
    pub fn set_key(&mut self, key: Option<Key>) {
        self.key = key;
        let signature = key.map(|k| k.sharps);
        for n in &mut self.notes {
            n.letter = crate::chords::letter_of(n.key % 12, signature);
        }
    }

    /// The notes that start, and those that end, after `from` and up to `to` (beats): what to
    /// play as the song moves on. Each as (key, velocity).
    #[must_use]
    pub fn between(&self, from: f64, to: f64, keep: impl Fn(&Note) -> bool) -> (Vec<(u8, u8)>, Vec<u8>) {
        let within = |b: f64| from < b && b <= to;
        let starts = self
            .notes
            .iter()
            .filter(|n| keep(n) && within(n.beat))
            .map(|n| (n.key, n.velocity))
            .collect();
        let ends = self
            .notes
            .iter()
            .filter(|n| keep(n) && within(n.beat + n.len))
            .map(|n| n.key)
            .collect();
        (starts, ends)
    }

    /// When the last note ends, in beats.
    pub fn end(&self) -> f64 {
        self.notes.iter().map(|n| n.beat + n.len).fold(0.0, f64::max)
    }
}

/// Pearson's correlation of `a` and `b` (0 when either is flat).
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let n = f64::from(u32::try_from(a.len().min(b.len())).unwrap_or(u32::MAX)).max(1.0);
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (dx, dy) = (x - ma, y - mb);
        ab = dx.mul_add(dy, ab);
        aa = dx.mul_add(dx, aa);
        bb = dy.mul_add(dy, bb);
    }
    let d = (aa * bb).sqrt();
    if d > 0.0 { ab / d } else { 0.0 }
}

/// Beats a minute from a MIDI tempo (microseconds a beat), rounded, 1 to 1000.
fn bpm_of(us: u32) -> Option<u32> {
    60_000_000u32
        .checked_add(us.checked_div(2)?)?
        .checked_div(us)
        .map(|b| b.clamp(1, 1000))
}

/// A note as read from a MIDI file, in beats from the file's start.
#[derive(Clone, Copy)]
struct Played {
    key: u8,
    beat: f64,
    len: f64,
    velocity: u8,
}

/// "C major", or with the exercise when it is not the usual one: "C major, contrary motion,
/// 2 octaves".
#[must_use]
pub fn exercise_name(s: Scale, exercise: Exercise) -> String {
    if exercise == Exercise::default() {
        return s.name();
    }
    let per_beat = match exercise.per_beat {
        0 | 1 => String::new(),
        n => format!(", {n} a beat"),
    };
    let n = exercise.octaves();
    let octaves = if n == 1 {
        "1 octave".to_owned()
    } else {
        format!("{n} octaves")
    };
    format!("{}, {}, {octaves}{per_beat}", s.name(), exercise.hands.name())
}

/// The hand of each note of each part: the part's ([`assign_hands`]), or for a part holding
/// both, followed through its notes.
fn hands_of(parts: &[Part]) -> Vec<Vec<Hand>> {
    assign_hands(parts)
        .into_iter()
        .zip(parts)
        .map(|(hand, p)| {
            hand.map_or_else(
                || {
                    let notes: Vec<crate::hands::Struck> = p
                        .notes
                        .iter()
                        .map(|n| crate::hands::Struck {
                            key: n.key,
                            beat: n.beat,
                            len: n.len,
                        })
                        .collect();
                    crate::hands::split(&notes)
                },
                |h| vec![h; p.notes.len()],
            )
        })
        .collect()
}

/// The notes of one channel of a track of a MIDI file, and the track's name.
#[derive(Default)]
struct Part {
    name: String,
    notes: Vec<Played>,
}

/// Which hand plays each part: by its name, else the hand of the highest or the lowest part,
/// whichever it is closer to in pitch; `None` (both, each note its own hand) when there is only
/// one part.
fn assign_hands(parts: &[Part]) -> Vec<Option<Hand>> {
    let named = |p: &Part| {
        let n = p.name.to_lowercase();
        let has = |w: &[&str]| {
            w.iter()
                .any(|w| n.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w))
        };
        if has(&["left", "lh", "bass", "links", "l"]) {
            Some(Hand::Left)
        } else if has(&["right", "rh", "treble", "melody", "rechts", "r"]) {
            Some(Hand::Right)
        } else {
            None
        }
    };
    if parts.len() == 1 {
        return parts.iter().map(named).collect();
    }
    let mean = |p: &Part| {
        let sum: f64 = p.notes.iter().map(|n| f64::from(n.key)).sum();
        sum / f64::from(u32::try_from(p.notes.len().max(1)).unwrap_or(u32::MAX))
    };
    let means: Vec<f64> = parts.iter().map(mean).collect();
    let high = means.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let low = means.iter().copied().fold(f64::INFINITY, f64::min);
    parts
        .iter()
        .zip(&means)
        .map(|(p, &m)| {
            // Ties (the same middle) to the right hand: the highest part is the right hand's.
            named(p).or(Some(if high - m <= m - low { Hand::Right } else { Hand::Left }))
        })
        .collect()
}

/// How a note went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Coming,
    Hit,
    Missed,
}

/// One play through a song.
pub struct Run {
    pub song: Song,
    /// When the song's last note ends ([`Song::end`]), worked out once.
    end: f64,
    status: Vec<Status>,
    /// The notes wait at the keys until played; otherwise they keep the metronome's time.
    pub wait: bool,
    /// The song's beat now (negative while counting in).
    beat: f64,
    /// Play along: the metronome beat at the song's beat 0, once the metronome has clicked.
    origin: Option<f64>,
    pub streak: u32,
    pub best_streak: u32,
    /// Keys played right and wrong, with when (seconds, the window's clock), for a flash.
    pub flashes: Vec<(u8, bool, f64)>,
    /// The notes played, with how far from their beat and how hard: for [`Run::evenness`].
    pub hits: Vec<Hit>,
    /// Once played through and judged: what the tempo ladder says (empty: nothing).
    pub verdict: Option<String>,
    /// Waiting: the first key played for each note while it was next, for the sight-reading
    /// trainer.
    pub attempts: Vec<Attempt>,
    /// Waiting: the note that is next, and since when (the window's clock, seconds).
    next_since: Option<(usize, f64)>,
    /// Waiting, with the whole line in view (the staff): the next note may be played however
    /// far ahead of the music, which jumps to it. Falling notes must come within a beat.
    pub ahead: bool,
    /// Keys struck in the run, right or wrong.
    pub presses: usize,
    /// How late the player's keys arrive after the click heard, in seconds (negative: early):
    /// the timing calibration. Taken off every key's time when judging play-along, and the
    /// time a note may still be played waits for it.
    pub delay_secs: f64,
}

/// Waiting: the first key played for a note while it was the next to play, and how long after
/// it became next (seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attempt {
    pub note: usize,
    pub key: u8,
    pub secs: f64,
    pub correct: bool,
}

/// A note played: by which hand, how far from its beat (milliseconds, late positive; `None`
/// when waiting, which has no beat to keep), and how hard (`None`: the mouse).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub note: usize,
    pub hand: Hand,
    pub offset_ms: Option<f64>,
    pub velocity: Option<u8>,
}

/// How even a run was: what a teacher listens for in a scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Evenness {
    pub played: usize,
    pub notes: usize,
    /// How far the notes are from their beats, spread around their average: the timing's
    /// standard deviation, in milliseconds (two notes or more played in time).
    pub spread_ms: Option<f64>,
    /// Their average offset: late positive, early negative, in milliseconds.
    pub lean_ms: Option<f64>,
    /// The loudness's standard deviation, in MIDI velocity (1 to 127).
    pub loudness: Option<f64>,
    /// How far apart the hands strike the notes they play together, on average, in
    /// milliseconds.
    pub hands_apart_ms: Option<f64>,
}

/// The mean and standard deviation of `values`, with two or more.
fn mean_and_spread(values: &[f64]) -> Option<(f64, f64)> {
    let n = f64::from(u32::try_from(values.len()).ok()?);
    if n < 2.0 {
        return None;
    }
    let mean = values.iter().sum::<f64>() / n;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    Some((mean, var.sqrt()))
}

/// How a measure of a run rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Good,
    Fair,
    Poor,
}

/// What a gauge measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// The timing's spread, ± ms.
    Timing,
    /// How early (negative) or late the notes were on average, ms; within [`LEAN_MS`] on the
    /// beat.
    Lean,
    /// The velocity's spread.
    Loudness,
    /// How far apart the hands' notes were, ms.
    HandsApart,
}

/// One measure of a run, for a gauge: its value on a scale and how it rates.
#[derive(Debug, Clone, PartialEq)]
pub struct Gauge {
    pub measure: Measure,
    pub value: f64,
    /// The scale: 0 to `max`, or `-max` to `max` when `centred` (early to late).
    pub max: f64,
    pub centred: bool,
    /// Up to here (from 0, either way when centred) good; up to `fair` fair; beyond poor.
    pub good: f64,
    pub fair: f64,
}

impl Gauge {
    #[must_use]
    pub fn grade(&self) -> Grade {
        let v = self.value.abs();
        if v <= self.good {
            Grade::Good
        } else if v <= self.fair {
            Grade::Fair
        } else {
            Grade::Poor
        }
    }
}

/// An offset leaning less than this either way is not mentioned.
pub const LEAN_MS: f64 = 10.0;

impl Evenness {
    /// Its measures as gauges, those it knows: timing evenness, early or late, loudness
    /// evenness, the hands together. The timing's fair edge is the tempo ladder's clean limit.
    #[must_use]
    pub fn gauges(&self) -> Vec<Gauge> {
        let mut out = Vec::new();
        if let Some(s) = self.spread_ms {
            out.push(Gauge {
                measure: Measure::Timing,
                value: s,
                max: 60.0,
                centred: false,
                good: 20.0,
                fair: crate::ladder::CLEAN_SPREAD_MS,
            });
        }
        if let Some(l) = self.lean_ms {
            out.push(Gauge {
                measure: Measure::Lean,
                value: l,
                max: 60.0,
                centred: true,
                good: LEAN_MS,
                fair: 25.0,
            });
        }
        if let Some(v) = self.loudness {
            out.push(Gauge {
                measure: Measure::Loudness,
                value: v,
                max: 20.0,
                centred: false,
                good: 6.0,
                fair: 10.0,
            });
        }
        if let Some(h) = self.hands_apart_ms {
            out.push(Gauge {
                measure: Measure::HandsApart,
                value: h,
                max: 60.0,
                centred: false,
                good: 15.0,
                fair: 30.0,
            });
        }
        out
    }
}

impl Run {
    #[must_use]
    pub fn new(song: Song, wait: bool) -> Self {
        Self {
            status: vec![Status::Coming; song.notes.len()],
            end: song.end(),
            song,
            wait,
            beat: -COUNT_IN,
            origin: None,
            streak: 0,
            best_streak: 0,
            flashes: Vec::new(),
            hits: Vec::new(),
            verdict: None,
            attempts: Vec::new(),
            next_since: None,
            ahead: false,
            presses: 0,
            delay_secs: 0.0,
        }
    }

    /// Waiting: starts at the first note at once, without the count-in's lead.
    pub fn start_now(&mut self) {
        if self.wait {
            self.beat = self.song.notes.first().map_or(0.0, |n| n.beat);
        }
    }

    /// Adds notes after the song's last (the trainer's next phrase).
    pub fn extend(&mut self, notes: impl IntoIterator<Item = Note>) {
        for n in notes {
            self.song.notes.push(n);
            self.status.push(Status::Coming);
        }
        self.end = self.song.end();
    }

    /// Drops the first `notes` notes and moves the rest `beats` earlier, the clock with them:
    /// the trainer's finished phrases go, so the song stays short.
    pub fn rebase(&mut self, notes: usize, beats: f64) {
        let notes = notes.min(self.song.notes.len());
        self.song.notes.drain(..notes);
        for n in &mut self.song.notes {
            n.beat -= beats;
        }
        self.song.breaks.retain(|&b| b > beats);
        for b in &mut self.song.breaks {
            *b -= beats;
        }
        // The key in force at the new start stays, from beat 0.
        let at_start = self.song.keys.iter().rfind(|&&(b, _)| b <= beats + 1e-6).copied();
        self.song.keys.retain(|&(b, _)| b > beats + 1e-6);
        for k in &mut self.song.keys {
            k.0 -= beats;
        }
        if let Some((_, sig)) = at_start {
            self.song.keys.insert(0, (0.0, sig));
        }
        self.status.drain(..notes);
        self.beat -= beats;
        self.origin = self.origin.map(|o| o + beats);
        self.end = self.song.end();
        self.hits.retain(|h| h.note >= notes);
        for h in &mut self.hits {
            h.note = h.note.wrapping_sub(notes);
        }
        self.attempts.retain(|a| a.note >= notes);
        for a in &mut self.attempts {
            a.note = a.note.wrapping_sub(notes);
        }
        self.next_since = self
            .next_since
            .filter(|&(i, _)| i >= notes)
            .map(|(i, t)| (i.wrapping_sub(notes), t));
    }

    /// Waiting: notes which note is next from now (`time`: the window's clock, seconds), so
    /// the time to its first key can be measured. Call every frame, before the keys.
    pub fn look(&mut self, time: f64) {
        if !self.wait {
            return;
        }
        let next = self.next_note();
        match (next, self.next_since) {
            (Some(i), Some((j, _))) if i == j => {}
            (Some(i), _) => self.next_since = Some((i, time)),
            (None, _) => self.next_since = None,
        }
    }

    /// Whether the first key played for note `i` was a wrong one.
    #[must_use]
    pub fn first_try_wrong(&self, i: usize) -> bool {
        self.attempts.iter().any(|a| a.note == i && !a.correct)
    }

    /// The note that is next to play (waiting) or the first not yet judged.
    #[must_use]
    pub fn next_note(&self) -> Option<usize> {
        (0..self.status.len()).find(|&i| self.status(i) == Status::Coming && self.yours(i))
    }

    /// Whether note `i` is the player's: in the hand practised ([`Song::only`]).
    #[must_use]
    pub fn yours(&self, i: usize) -> bool {
        self.song
            .notes
            .get(i)
            .is_some_and(|n| self.song.only.is_none_or(|h| h == n.hand))
    }

    #[must_use]
    pub const fn beat(&self) -> f64 {
        self.beat
    }

    #[must_use]
    pub fn status(&self, i: usize) -> Status {
        self.status.get(i).copied().unwrap_or(Status::Coming)
    }

    /// The player's notes played on time, and all the player's notes.
    #[must_use]
    pub fn score(&self) -> (usize, usize) {
        let yours: Vec<usize> = (0..self.status.len()).filter(|&i| self.yours(i)).collect();
        let hit = yours.iter().filter(|&&i| self.status(i) == Status::Hit).count();
        (hit, yours.len())
    }

    /// How even the notes played so far were.
    pub fn evenness(&self) -> Evenness {
        let offsets: Vec<f64> = self.hits.iter().filter_map(|h| h.offset_ms).collect();
        let velocities: Vec<f64> = self.hits.iter().filter_map(|h| h.velocity).map(f64::from).collect();
        let timing = mean_and_spread(&offsets);
        // The hands' offsets on the beats both play.
        let mut by_beat: BTreeMap<i64, (Option<f64>, Option<f64>)> = BTreeMap::new();
        for h in &self.hits {
            let (Some(o), Some(n)) = (h.offset_ms, self.song.notes.get(h.note)) else {
                continue;
            };
            #[expect(clippy::cast_possible_truncation, reason = "beats of a song, small")]
            #[expect(clippy::as_conversions, reason = "no as-free f64 to i64 conversion")]
            let slot = by_beat.entry((n.beat * 1000.0).round() as i64).or_default();
            match h.hand {
                Hand::Left => slot.0 = Some(o),
                Hand::Right => slot.1 = Some(o),
            }
        }
        let apart: Vec<f64> = by_beat.values().filter_map(|&(l, r)| Some((l? - r?).abs())).collect();
        let (played, notes) = self.score();
        Evenness {
            played,
            notes,
            spread_ms: timing.map(|t| t.1),
            lean_ms: timing.map(|t| t.0),
            loudness: mean_and_spread(&velocities).map(|v| v.1),
            hands_apart_ms: (!apart.is_empty())
                .then(|| apart.iter().sum::<f64>() / f64::from(u32::try_from(apart.len()).unwrap_or(u32::MAX))),
        }
    }

    /// Played through: a beat after the last note ends.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.beat > self.end + 1.0
    }

    /// Moves the clock on. Play along: to the metronome's beat (`None`: not clicking yet, the
    /// song waits at its count-in). Waiting: by `beats`, but not past a note not yet played.
    pub fn advance(&mut self, metronome: Option<f64>, beats: f64, bpm: f64) {
        if self.wait {
            let next = self.next_step();
            let to = self.beat + beats.max(0.0);
            self.beat = next.map_or(to, |n| to.min(n));
        } else if let Some(m) = metronome {
            // The song starts COUNT_IN clicks on: from the next click, or from this one when
            // started on it (a chord played on a click counts it as "one").
            let origin = *self.origin.get_or_insert_with(|| first_count(m) + COUNT_IN);
            self.beat = m - origin;
            // A key struck now counts as played at `self.beat - delay`: a note is missed once
            // that is past its window.
            let late = window(bpm, self.song.per_beat) + self.delay_secs * bpm / 60.0;
            for (i, n) in self.song.notes.iter().enumerate() {
                if n.beat >= self.beat - late {
                    break;
                }
                let yours = self.song.only.is_none_or(|h| h == n.hand);
                if let Some(s) = self.status.get_mut(i)
                    && yours
                    && *s == Status::Coming
                {
                    *s = Status::Missed;
                    self.streak = 0;
                }
            }
        }
    }

    /// The notes still to play that sound together with note `i` on the same key (the other
    /// hand's, in contrary motion).
    fn twins(&self, i: usize) -> Vec<usize> {
        let Some(note) = self.song.notes.get(i) else {
            return Vec::new();
        };
        self.song
            .notes
            .iter()
            .zip(&self.status)
            .enumerate()
            .filter(|&(j, (n, s))| {
                j != i && *s == Status::Coming && n.key == note.key && (n.beat - note.beat).abs() < 0.05
            })
            .map(|(j, _)| j)
            .collect()
    }

    /// The beat of the player's first note not yet played (waiting).
    fn next_step(&self) -> Option<f64> {
        self.next_note().and_then(|i| self.song.notes.get(i)).map(|n| n.beat)
    }

    /// `key` arrived `ago` beats before now (MIDI arrives between frames), as hard as
    /// `velocity` (`None`: the mouse); `time`: the window's clock, for the flash. A key's time
    /// is taken as [`Run::delay_secs`] before it arrived; the mouse's as it is. Returns whether
    /// it played a note.
    pub fn press(&mut self, key: u8, velocity: Option<u8>, ago: f64, bpm: f64, time: f64) -> bool {
        let delay_secs = if velocity.is_some() { self.delay_secs } else { 0.0 };
        // How long before now it counts as played, in beats. Not clamped at zero: keys that
        // arrive early (a negative delay) count as played a little after they arrived.
        let ago = ago.max(0.0) + delay_secs * bpm / 60.0;
        let beat = if self.wait { self.beat } else { self.beat - ago };
        self.presses = self.presses.saturating_add(1);
        let next = if self.wait { self.next_step() } else { None };
        let found = if self.wait {
            // A note of the next chord (the notes starting together), from a beat before it.
            next.filter(|&step| self.ahead || beat >= step - 1.0).and_then(|step| {
                (0..self.status.len()).find(|&i| {
                    self.yours(i)
                        && self.status(i) == Status::Coming
                        && self
                            .song
                            .notes
                            .get(i)
                            .is_some_and(|n| n.key == key && (n.beat - step).abs() < 0.05)
                })
            })
        } else {
            let w = window(bpm, self.song.per_beat);
            self.song
                .notes
                .iter()
                .zip(&self.status)
                .enumerate()
                .filter(|&(i, (n, s))| {
                    *s == Status::Coming && self.yours(i) && n.key == key && (n.beat - beat).abs() <= w
                })
                .min_by(|(_, (a, _)), (_, (b, _))| (a.beat - beat).abs().total_cmp(&(b.beat - beat).abs()))
                .map(|(i, _)| i)
        };
        let hit = found.and_then(|i| self.status.get_mut(i)).is_some_and(|s| {
            *s = Status::Hit;
            true
        });
        // The same key in the other hand at the same time (contrary motion's shared notes):
        // one key, struck once, plays both.
        let twins = found.filter(|_| hit).map_or_else(Vec::new, |i| self.twins(i));
        for &j in &twins {
            if let Some(s) = self.status.get_mut(j) {
                *s = Status::Hit;
            }
        }
        // On the staff the cursor is a reader's place, not a playhead: on to the next note.
        if hit
            && self.ahead
            && let Some(step) = next
        {
            self.beat = self.beat.max(self.next_step().unwrap_or(step));
        }
        // Waiting: the first key for the note that is next, with the time it took.
        if self.wait
            && let Some((i, since)) = self.next_since
            && !self.attempts.iter().any(|a| a.note == i)
        {
            let ago_secs = if bpm > 0.0 { ago * 60.0 / bpm } else { 0.0 };
            self.attempts.push(Attempt {
                note: i,
                key,
                secs: (time - ago_secs - since).max(0.0),
                correct: hit && found == Some(i),
            });
        }
        for i in found.filter(|_| hit).into_iter().chain(twins) {
            if let Some(n) = self.song.notes.get(i) {
                let offset_ms = (!self.wait && bpm > 0.0).then(|| (beat - n.beat) * 60_000.0 / bpm);
                self.hits.push(Hit {
                    note: i,
                    hand: n.hand,
                    offset_ms,
                    velocity,
                });
            }
        }
        if hit {
            self.streak = self.streak.saturating_add(1);
            self.best_streak = self.best_streak.max(self.streak);
        } else if beat > -1.0 {
            // Before the count-in ends a key is just a key.
            self.streak = 0;
        }
        self.flashes.retain(|&(_, _, t)| time - t < FLASH_SECS);
        self.flashes.push((key, hit, time));
        hit
    }
}

/// Started this close after a click (in beats), the count-in counts that click.
const ON_CLICK: f64 = 0.25;

/// The metronome beat the count-in starts from, started at beat `m`.
fn first_count(m: f64) -> f64 {
    let m = m.max(0.0);
    let click = m.floor();
    if m - click <= ON_CLICK { click } else { click + 1.0 }
}

/// How far from its beat a note still counts, in beats: [`ON_TIME_SECS`], but less than half
/// the way to the next note (`per_beat` notes to a beat).
fn window(bpm: f64, per_beat: u8) -> f64 {
    (ON_TIME_SECS * bpm / 60.0).min(0.45 / f64::from(per_beat.max(1)))
}

/// How long a played key's flash lasts on the line the notes fall onto, in seconds
/// ([`Run::flashes`]).
pub const FLASH_SECS: f64 = 0.35;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingering::Hands;

    fn c_major() -> Song {
        Song::scale(
            Scale {
                root: 0,
                kind: Kind::Major,
            },
            Exercise::default(),
        )
    }

    #[test]
    fn a_scale_goes_up_and_down_two_octaves_hands_together_an_octave_apart() {
        let s = c_major();
        let right: Vec<u8> = s
            .notes
            .iter()
            .filter(|n| n.hand == Hand::Right)
            .map(|n| n.key)
            .collect();
        assert_eq!(right.len(), 29);
        assert_eq!(right.first(), Some(&60));
        assert_eq!(right.get(14), Some(&84), "the top, once");
        assert_eq!(right.get(15), Some(&83));
        assert_eq!(right.last(), Some(&60));
        let left_first = s.notes.iter().find(|n| n.hand == Hand::Left).unwrap();
        assert_eq!((left_first.key, left_first.beat, left_first.finger), (48, 0.0, Some(5)));
        assert!((s.end() - 30.0).abs() < 1e-9, "the last note held two beats");
    }

    /// A one-track format-0 file: tempo 100 BPM, 480 ticks a beat, C4 and E4 a beat each with
    /// a beat's rest first, and a drum note that is left out.
    fn small_midi() -> Vec<u8> {
        let track = vec![
            0x00, 0xFF, 0x51, 0x03, 0x09, 0x27, 0xC0, // tempo 600 000 µs: 100 BPM
            0x83, 0x60, 0x90, 60, 100, // after 480 ticks: C4 on
            0x00, 0x99, 36, 100, // drum
            0x83, 0x60, 0x80, 60, 0, // C4 off
            0x00, 0x90, 64, 90, // E4 on
            0x83, 0x60, 0x90, 64, 0, // E4 off (velocity 0)
            0x00, 0xFF, 0x2F, 0x00,
        ];
        midi_file(&track)
    }

    /// A one-track MIDI file, 480 ticks a beat, holding `track`'s events.
    fn midi_file(track: &[u8]) -> Vec<u8> {
        let mut f = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
        f.extend_from_slice(&u32::try_from(track.len()).unwrap().to_be_bytes());
        f.extend_from_slice(track);
        f
    }

    #[test]
    fn a_midi_file_gives_its_notes_on_their_beats() {
        let s = Song::from_midi(&small_midi(), "test").unwrap();
        assert_eq!(s.bpm, Some(100));
        let notes: Vec<(u8, f64, f64)> = s.notes.iter().map(|n| (n.key, n.beat, n.len)).collect();
        // Starting on the beat of the first note.
        assert_eq!(notes, [(60, 0.0, 1.0), (64, 1.0, 1.0)]);
        assert!(s.notes.iter().all(|n| n.hand == Hand::Right), "middle C and up");
        assert_eq!(s.notes.iter().map(|n| n.velocity).collect::<Vec<_>>(), [100, 90]);
        assert!(Song::from_midi(b"nope", "x").is_err());
    }

    #[test]
    fn the_notes_to_play_as_the_song_moves_on() {
        let s = c_major();
        // Beat 0: both hands start; nothing ends.
        let (starts, ends) = s.between(-0.5, 0.0, |_| true);
        assert_eq!(starts, [(48, 80), (60, 80)]);
        assert_eq!(ends, [0u8; 0], "nothing ends");
        // Beat 1: the first notes end as the next ones start.
        let (starts, ends) = s.between(0.9, 1.0, |_| true);
        assert_eq!(starts, [(50, 80), (62, 80)]);
        assert_eq!(ends, [48, 60]);
        assert_eq!(s.between(0.2, 0.8, |_| true), (Vec::new(), Vec::new()));
    }

    #[test]
    fn notes_are_named_as_their_scale_writes_them() {
        let names = |root, kind| {
            let s = Song::scale(Scale { root, kind }, Exercise::default());
            let mut up: Vec<String> = s
                .notes
                .iter()
                .filter(|n| n.hand == Hand::Right)
                .take(8)
                .map(Note::name)
                .collect();
            up.dedup();
            up.join(" ")
        };
        assert_eq!(names(6, Kind::Major), "F# G# A# B C# D# E# F#");
        assert_eq!(names(1, Kind::Major), "Db Eb F Gb Ab Bb C Db");
        assert_eq!(names(9, Kind::HarmonicMinor), "A B C D E F G# A");
        // Melodic minor comes down as natural minor: G, F going down from A.
        let s = Song::scale(
            Scale {
                root: 9,
                kind: Kind::MelodicMinor,
            },
            Exercise::default(),
        );
        let right: Vec<String> = s
            .notes
            .iter()
            .filter(|n| n.hand == Hand::Right)
            .map(Note::name)
            .collect();
        assert_eq!(right.get(5..7), Some(&["F#".to_owned(), "G#".to_owned()][..]));
        assert_eq!(right.get(15..17), Some(&["G".to_owned(), "F".to_owned()][..]));
    }

    #[test]
    fn a_songs_notes_follow_its_key_signature() {
        // small_midi with Bb (A#, key 70) added, and then a key signature of two flats.
        let song = |signature: Option<u8>| {
            let mut track = Vec::new();
            if let Some(flats) = signature {
                track.extend_from_slice(&[0x00, 0xFF, 0x59, 0x02, flats, 0x00]);
            }
            track.extend_from_slice(&[0x00, 0x90, 70, 100, 0x83, 0x60, 0x80, 70, 0, 0x00, 0xFF, 0x2F, 0x00]);
            Song::from_midi(&midi_file(&track), "t").unwrap().notes[0].name()
        };
        assert_eq!(song(None), "Bb", "the usual name without a signature");
        let key = |b: &[u8]| {
            let mut track = vec![0x00, 0xFF, 0x59, 0x02];
            track.extend_from_slice(b);
            track.extend_from_slice(&[0x00, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0x00, 0xFF, 0x2F, 0x00]);
            Song::from_midi(&midi_file(&track), "t").unwrap().key.map(Key::name)
        };
        assert_eq!(key(&[0xFE, 0]).as_deref(), Some("Bb major"));
        // Each key's scale has the key's name.
        for sharps in -7..=7 {
            for minor in [false, true] {
                let k = Key { sharps, minor };
                let enharmonic = matches!(
                    k.name().as_str(),
                    "Cb major" | "C# major" | "A# minor" | "D# minor" | "Ab minor" | "Gb major"
                );
                if !enharmonic {
                    let scale = k.scale().name().replace(" natural minor", " minor");
                    assert_eq!(scale, k.name(), "{sharps} sharps, minor {minor}");
                }
            }
        }
        assert_eq!(key(&[0x03, 1]).as_deref(), Some("F# minor"));
        assert_eq!(key(&[0x00, 0]).as_deref(), Some("C major"));
        assert_eq!(
            Song::from_midi(&small_midi(), "t").unwrap().key,
            None,
            "none in the file"
        );
        assert_eq!(song(Some(0xFE)), "Bb", "two flats");
        assert_eq!(song(Some(0x02)), "A#", "two sharps");
    }

    #[test]
    fn hands_come_from_track_names_or_pitch() {
        let p = |name: &str, key| Part {
            name: name.to_owned(),
            notes: vec![Played {
                key,
                beat: 0.0,
                len: 1.0,
                velocity: 64,
            }],
        };
        assert_eq!(
            assign_hands(&[p("Piano", 40), p("Piano", 70)]),
            [Some(Hand::Left), Some(Hand::Right)]
        );
        assert_eq!(
            assign_hands(&[p("Right Hand", 40), p("LH", 70)]),
            [Some(Hand::Right), Some(Hand::Left)]
        );
        assert_eq!(assign_hands(&[p("Piano", 40)]), [None]);
        // A tune, its chords and a bass: the chords go with the tune, nearer in pitch.
        assert_eq!(
            assign_hands(&[p("Melody", 72), p("Strings", 62), p("Bass", 40)]),
            [Some(Hand::Right), Some(Hand::Right), Some(Hand::Left)]
        );
        assert_eq!(
            assign_hands(&[p("Voice", 72), p("Guitar", 55), p("Contrabass", 40)]),
            [Some(Hand::Right), Some(Hand::Left), Some(Hand::Left)]
        );
    }

    #[test]
    fn one_part_follows_the_hands_not_middle_c() {
        // C3 held two beats under E4, then B3: the tune stepping below middle C.
        let track = [
            0x00, 0x90, 48, 80, 0x00, 0x90, 64, 80, // C3 and E4
            0x83, 0x60, 0x80, 64, 0, 0x00, 0x90, 59, 80, // a beat on: E4 off, B3 on
            0x83, 0x60, 0x80, 48, 0, 0x00, 0x80, 59, 0, // C3 and B3 off
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let s = Song::from_midi(&midi_file(&track), "t").unwrap();
        let hands: Vec<(u8, Hand)> = s.notes.iter().map(|n| (n.key, n.hand)).collect();
        assert_eq!(hands, [(48, Hand::Left), (64, Hand::Right), (59, Hand::Right)]);
    }

    #[test]
    fn a_track_with_a_channel_per_hand_is_two_parts() {
        // Format 1: a tempo track, then one track named "Piano" with the right hand on channel
        // 1 and the left hand on channel 2, both around middle C.
        let tempo = [0x00, 0xFF, 0x51, 0x03, 0x09, 0x27, 0xC0, 0x00, 0xFF, 0x2F, 0x00];
        let piano = [
            0x00, 0xFF, 0x03, 0x05, b'P', b'i', b'a', b'n', b'o', // its name
            0x00, 0x90, 62, 80, 0x00, 0x91, 59, 80, // D4 (channel 1), B3 (channel 2)
            0x83, 0x60, 0x80, 62, 0, 0x00, 0x81, 59, 0, //
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let mut f = b"MThd\0\0\0\x06\0\x01\0\x02\x01\xE0".to_vec();
        for t in [&tempo[..], &piano[..]] {
            f.extend_from_slice(b"MTrk");
            f.extend_from_slice(&u32::try_from(t.len()).unwrap().to_be_bytes());
            f.extend_from_slice(t);
        }
        let s = Song::from_midi(&f, "t").unwrap();
        let hands: Vec<(u8, Hand)> = s.notes.iter().map(|n| (n.key, n.hand)).collect();
        assert_eq!(hands, [(59, Hand::Left), (62, Hand::Right)]);
    }

    #[test]
    fn playing_along_counts_notes_on_time_and_misses_late_ones() {
        let mut r = Run::new(c_major(), false);
        let bpm = 60.0; // a beat a second: on time within 0.15 beats
        r.advance(None, 0.0, bpm);
        assert!((r.beat() + COUNT_IN).abs() < 1e-9, "waits for the metronome");
        // The metronome clicked beat 0 just now: the song starts four beats on.
        r.advance(Some(0.0), 0.0, bpm);
        r.advance(Some(4.1), 0.0, bpm);
        assert!(r.press(60, None, 0.0, bpm, 0.0), "right hand C4, a little late");
        assert!(!r.press(62, None, 0.0, bpm, 0.0), "D4 is not due yet");
        assert_eq!(r.streak, 0, "a wrong key ends the streak");
        r.advance(Some(4.9), 0.0, bpm);
        assert!(r.press(62, None, 0.0, bpm, 0.0), "D4, a little early");
        r.advance(Some(6.0), 0.0, bpm);
        // The left hand's first two notes were never played.
        assert_eq!(r.status(0), Status::Missed);
        assert_eq!(r.score(), (2, 58));
    }

    #[test]
    fn waiting_stops_at_each_chord_until_it_is_played() {
        let mut r = Run::new(c_major(), true);
        r.advance(None, 10.0, 60.0);
        assert!(r.beat().abs() < 1e-9, "stops at the first notes");
        assert!(r.press(60, None, 0.0, 60.0, 0.0));
        r.advance(None, 10.0, 60.0);
        assert!(r.beat().abs() < 1e-9, "the left hand's C3 is still to play");
        assert!(r.press(48, None, 0.0, 60.0, 0.0));
        r.advance(None, 0.5, 60.0);
        assert!((r.beat() - 0.5).abs() < 1e-9, "on again");
        assert!(r.press(62, None, 0.0, 60.0, 0.0), "the next chord, played early");
        assert_eq!(r.best_streak, 3);
    }

    #[test]
    fn practising_one_hand_waits_for_that_hand_only() {
        let mut song = c_major();
        song.only = Some(Hand::Right);
        let mut r = Run::new(song, true);
        r.advance(None, 10.0, 60.0);
        assert!(r.beat().abs() < 1e-9, "stops at the right hand's first note");
        assert!(
            !r.press(48, None, 0.0, 60.0, 0.0),
            "the left hand's C3 is not the player's"
        );
        assert!(r.press(60, None, 0.0, 60.0, 0.0));
        r.advance(None, 10.0, 60.0);
        assert!((r.beat() - 1.0).abs() < 1e-9, "on to D4 without the left hand's C3");
        assert_eq!(r.score(), (1, 29), "the right hand's notes only");
        assert_eq!(r.status(0), Status::Coming, "the left hand's note just goes by");
    }

    #[test]
    fn playing_along_with_one_hand_misses_none_of_the_other() {
        let mut song = c_major();
        song.only = Some(Hand::Left);
        let mut r = Run::new(song, false);
        r.advance(Some(0.0), 0.0, 60.0);
        r.advance(Some(4.0), 0.0, 60.0);
        assert!(!r.press(60, None, 0.0, 60.0, 0.0), "middle C is the right hand's");
        assert!(r.press(48, None, 0.0, 60.0, 0.0));
        r.advance(Some(7.0), 0.0, 60.0);
        let missed: Vec<Hand> = (0..r.song.notes.len())
            .filter(|&i| r.status(i) == Status::Missed)
            .map(|i| r.song.notes[i].hand)
            .collect();
        assert_eq!(missed, [Hand::Left, Hand::Left], "D3 and E3; none of the right hand's");
    }

    #[test]
    fn a_key_is_guessed_from_the_notes() {
        let scale = |root, kind| Song::scale(Scale { root, kind }, Exercise::default());
        let guess = |s: &Song| s.guess_key().map(Key::name);
        assert_eq!(guess(&scale(2, Kind::Major)).as_deref(), Some("D major"));
        assert_eq!(guess(&scale(5, Kind::Major)).as_deref(), Some("F major"));
        // Flats where they are fewer: Db major (5 flats), not C# major (7 sharps).
        assert_eq!(guess(&scale(1, Kind::Major)).as_deref(), Some("Db major"));
        // The raised 7th tells a minor key from its relative major.
        assert_eq!(guess(&scale(9, Kind::HarmonicMinor)).as_deref(), Some("A minor"));
        assert_eq!(guess(&scale(7, Kind::HarmonicMinor)).as_deref(), Some("G minor"));
        assert_eq!(Song::default().guess_key(), None, "no notes, no key");
    }

    #[test]
    fn a_key_set_respells_the_notes() {
        // Bb as A# in a key with sharps, and back.
        let mut s = Song {
            notes: vec![Note {
                key: 70,
                hand: Hand::Right,
                finger: None,
                beat: 0.0,
                len: 1.0,
                velocity: 80,
                letter: 6,
            }],
            ..Song::default()
        };
        s.set_key(Some(Key {
            sharps: 4,
            minor: false,
        }));
        assert_eq!(s.notes[0].name(), "A#");
        assert_eq!(s.key.map(Key::name).as_deref(), Some("E major"));
        s.set_key(Some(Key {
            sharps: -2,
            minor: false,
        }));
        assert_eq!(s.notes[0].name(), "Bb");
        assert_eq!(Key::all().count(), 30);
        assert!(Key::all().all(|k| Key::from_name(&k.name()) == Some(k)));
    }

    #[test]
    fn a_key_both_hands_play_at_once_is_struck_once() {
        // Contrary motion: both thumbs start on middle C, and meet on it again at the end.
        let contrary = || {
            let s = Scale {
                root: 0,
                kind: Kind::Major,
            };
            Song::scale(
                s,
                Exercise {
                    hands: Hands::Contrary,
                    octaves: 1,
                    per_beat: 1,
                },
            )
        };
        let shared = |song: &Song| {
            let mut beats: Vec<f64> = song
                .notes
                .iter()
                .filter(|a| {
                    song.notes
                        .iter()
                        .any(|b| b.hand != a.hand && b.key == a.key && (b.beat - a.beat).abs() < 1e-9)
                })
                .map(|n| n.beat)
                .collect();
            beats.dedup();
            beats
        };
        let song = contrary();
        let beats = shared(&song);
        assert_eq!(beats.first(), Some(&0.0), "{beats:?}");
        assert!(beats.len() >= 2, "the hands meet again: {beats:?}");

        // Waiting: one C4 plays both hands' notes, and the music moves on.
        let mut r = Run::new(contrary(), true);
        r.advance(None, 10.0, 60.0);
        assert!(r.press(60, None, 0.0, 60.0, 0.0));
        assert_eq!((r.status(0), r.status(1)), (Status::Hit, Status::Hit));
        r.advance(None, 0.5, 60.0);
        assert!((r.beat() - 0.5).abs() < 1e-9, "nothing left to play on beat 0");

        // Played along: every note played once, the shared keys struck once, all on time.
        let mut r = Run::new(contrary(), false);
        r.advance(Some(0.0), 0.0, 60.0);
        let mut chords: Vec<(f64, Vec<u8>)> = Vec::new();
        for n in &r.song.notes {
            match chords.last_mut() {
                Some((b, keys)) if (*b - n.beat).abs() < 1e-9 => {
                    if !keys.contains(&n.key) {
                        keys.push(n.key);
                    }
                }
                _ => chords.push((n.beat, vec![n.key])),
            }
        }
        for (beat, keys) in chords {
            r.advance(Some(beat + COUNT_IN), 0.0, 60.0);
            for k in keys {
                r.press(k, None, 0.0, 60.0, 0.0);
            }
        }
        let (hit, all) = r.score();
        assert_eq!(hit, all);
    }

    #[test]
    fn on_the_staff_waiting_never_holds_a_fast_reader_back() {
        // Every note played at once, the music not moved on: falling notes take only what
        // has come within a beat; on the staff every note counts and the music jumps along.
        let hits = |ahead: bool| {
            let mut r = Run::new(c_major(), true);
            r.ahead = ahead;
            let keys: Vec<u8> = r.song.notes.iter().take(24).map(|n| n.key).collect();
            let hit = keys.iter().filter(|&&k| r.press(k, None, 0.0, 60.0, 0.0)).count();
            (hit, r.beat())
        };
        let (falling, _) = hits(false);
        let (staff, beat) = hits(true);
        assert!(falling < 24, "{falling}");
        assert_eq!(staff, 24);
        assert!(beat > 1.0, "the music came along: {beat}");
    }

    #[test]
    fn evenness_is_the_spread_of_the_timing_and_loudness() {
        let mut r = Run::new(c_major(), false);
        let bpm = 60.0;
        // Play along at 60 BPM: a beat is a second. Each beat's two notes (left, right).
        let plays: [(f64, f64, u8, u8); 4] = [
            // (left offset, right offset in seconds, left velocity, right velocity)
            (0.00, 0.02, 70, 80),
            (0.01, 0.03, 72, 78),
            (-0.01, 0.01, 68, 82),
            (0.00, 0.02, 70, 80),
        ];
        let (left, right) = (r_notes(&r, Hand::Left), r_notes(&r, Hand::Right));
        // The metronome's first click at 0: the song's beat 0 is the metronome's beat 4.
        r.advance(Some(0.0), 0.0, bpm);
        for (beat, (lo, ro, lv, rv)) in plays.iter().enumerate() {
            let b = f64::from(u32::try_from(beat).unwrap());
            // The frame comes after both presses; each press is `ago` beats before it.
            let now = b + lo.max(*ro) + 0.005;
            r.advance(Some(now + COUNT_IN), 0.0, bpm);
            assert!(r.press(left[beat], Some(*lv), now - (b + lo), bpm, 0.0));
            assert!(r.press(right[beat], Some(*rv), now - (b + ro), bpm, 0.0));
        }
        let e = r.evenness();
        assert_eq!(e.played, 8);
        // Offsets 0, 20, 10, 30, -10, 10, 0, 20 ms: mean 10, spread about 12.2.
        assert!((e.lean_ms.unwrap() - 10.0).abs() < 0.5, "{e:?}");
        assert!((e.spread_ms.unwrap() - 12.25).abs() < 0.5, "{e:?}");
        // The right hand 20 ms after the left on every beat.
        assert!((e.hands_apart_ms.unwrap() - 20.0).abs() < 0.5, "{e:?}");
        assert!(e.loudness.unwrap() > 4.0 && e.loudness.unwrap() < 6.0, "{e:?}");
        let gauges: Vec<(Measure, String)> = e
            .gauges()
            .into_iter()
            .map(|g| (g.measure, format!("{:.0}", g.value)))
            .collect();
        let want = [
            (Measure::Timing, "12"),
            (Measure::Lean, "10"),
            (Measure::Loudness, "5"),
            (Measure::HandsApart, "20"),
        ];
        assert_eq!(gauges, want.map(|(m, v)| (m, v.to_owned())));
    }

    /// Plays C major's first `beats` beats along at 60 BPM (a beat is a second) with keys that
    /// arrive `arrive` seconds after their beat, each seen by a frame 5 ms after it arrived,
    /// calibrated to `delay` seconds. Returns the run.
    fn played_along(arrive: f64, delay: f64, beats: usize) -> Run {
        let bpm = 60.0;
        let mut r = Run::new(c_major(), false);
        r.delay_secs = delay;
        let (left, right) = (r_notes(&r, Hand::Left), r_notes(&r, Hand::Right));
        r.advance(Some(0.0), 0.0, bpm);
        for beat in 0..beats {
            let b = f64::from(u32::try_from(beat).unwrap());
            let now = b + arrive + 0.005;
            r.advance(Some(now + COUNT_IN), 0.0, bpm);
            r.press(left[beat], Some(80), 0.005, bpm, 0.0);
            r.press(right[beat], Some(80), 0.005, bpm, 0.0);
        }
        r
    }

    #[test]
    fn keys_calibrated_as_early_are_judged_that_much_later() {
        // Keys that arrive 38 ms early, from a player whose keys arrive 38 ms early: on time.
        let e = played_along(-0.038, -0.038, 4).evenness();
        assert_eq!(e.played, 8);
        assert!(e.lean_ms.unwrap().abs() < 0.5, "{e:?}");
        // Not calibrated: 38 ms early.
        let e = played_along(-0.038, 0.0, 4).evenness();
        assert!((e.lean_ms.unwrap() + 38.0).abs() < 0.5, "{e:?}");
    }

    #[test]
    fn keys_calibrated_as_late_are_judged_that_much_earlier_and_still_count() {
        // 200 ms late is past the window (150 ms at 60 BPM): missed, unless the keys are known
        // to arrive 100 ms late, when the notes are 100 ms late and count.
        let r = played_along(0.2, 0.0, 4);
        assert_eq!(r.evenness().played, 0);
        let e = played_along(0.2, 0.1, 4).evenness();
        assert_eq!(e.played, 8);
        assert!((e.lean_ms.unwrap() - 100.0).abs() < 0.5, "{e:?}");
    }

    #[test]
    fn the_mouse_is_not_calibrated() {
        let mut r = Run::new(c_major(), false);
        r.delay_secs = 0.1;
        let key = r_notes(&r, Hand::Right)[0];
        r.advance(Some(0.0), 0.0, 60.0);
        r.advance(Some(COUNT_IN), 0.0, 60.0);
        assert!(r.press(key, None, 0.0, 60.0, 0.0));
        let offset = r.hits[0].offset_ms.unwrap();
        assert!(offset.abs() < 1e-6, "{offset}");
    }

    #[test]
    fn evenness_needs_two_notes_and_says_nothing_it_cannot_know() {
        let r = Run::new(c_major(), true);
        let e = r.evenness();
        assert_eq!((e.spread_ms, e.loudness, e.hands_apart_ms), (None, None, None));
        assert_eq!(e.gauges().len(), 0);
        assert_eq!((e.played, e.notes), (0, 58));
    }

    fn r_notes(r: &Run, hand: Hand) -> Vec<u8> {
        r.song.notes.iter().filter(|n| n.hand == hand).map(|n| n.key).collect()
    }

    #[test]
    fn the_count_in_is_four_clicks_however_the_run_is_started() {
        // Switched on with the run: the first click is the first count.
        assert!((first_count(0.0) - 0.0).abs() < 1e-9);
        assert!((first_count(-0.02) - 0.0).abs() < 1e-9, "a click about to be heard");
        // Already ticking, started on a click (a chord played in time): that click counts.
        assert!((first_count(12.03) - 12.0).abs() < 1e-9);
        // Started between clicks (Space at any moment): from the next one.
        assert!((first_count(12.5) - 13.0).abs() < 1e-9);
        assert!((first_count(12.9) - 13.0).abs() < 1e-9);
    }
}
