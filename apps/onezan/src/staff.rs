//! Music notation, drawn with Bravura (Steinberg's `SMuFL` font, SIL Open Font License 1.1,
//! `assets/fonts/`):
//!
//! - [`key_signature`]: a treble clef with a key signature, as the scales window lists them.
//! - [`draw`]: a song on the staff (the grand staff, or one staff when one hand plays), moving
//!   past a cursor as it is played: the notes view's other way to show a song, instead of
//!   falling notes.
//!
//! Pitch only for now: every note is a black notehead without a stem, placed by its beat;
//! note lengths, beams and rests are not drawn. Bars are four beats, for the accidentals.
//!
//! In Bravura one em is four staff spaces, and every glyph sits on its baseline: a clef's on
//! its line (the G clef's on G4), a notehead's or an accidental's on its line or space.

use crate::fingering::Hand;
use crate::waterfall::{Note, Run, Song, Status};
use egui::{Align2, Color32, FontFamily, FontId, Painter, Rect, Sense, Stroke, Ui, pos2, vec2};

/// The font family holding Bravura (only Bravura, so no text font stands in for its glyphs).
const FAMILY: &str = "bravura";

/// `SMuFL` code points.
const BRACE: char = '\u{E000}';
const G_CLEF: char = '\u{E050}';
const G_CLEF_CHANGE: char = '\u{E07A}';
const F_CLEF_CHANGE: char = '\u{E07C}';
const F_CLEF: char = '\u{E062}';
const NOTEHEAD: char = '\u{E0A4}';
const FLAT: char = '\u{E260}';
const NATURAL: char = '\u{E261}';
const SHARP: char = '\u{E262}';
const DOUBLE_SHARP: char = '\u{E263}';
const DOUBLE_FLAT: char = '\u{E264}';

/// Where the sharps and flats of a key signature go on the treble staff, in order, as steps
/// (lines and spaces) above the bottom line, E4: F# C# G# D# A# E# B#; Bb Eb Ab Db Gb Cb Fb.
/// The bass staff has them two steps lower.
const SHARPS: [i8; 7] = [8, 5, 9, 6, 3, 7, 4];
const FLATS: [i8; 7] = [4, 7, 3, 6, 2, 5, 1];

/// The letters (0 = C) a key signature alters, in order: F C G D A E B; B E A D G C F.
const SHARP_LETTERS: [u8; 7] = [3, 0, 4, 1, 5, 2, 6];
const FLAT_LETTERS: [u8; 7] = [6, 2, 5, 1, 4, 0, 3];

/// The natural pitch class of each letter, C to B.
const NATURAL_PC: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// The space between two staff lines in the scales window, in points.
const SPACE: f32 = 4.5;

/// Extents in staff spaces (Bravura's metadata): a clef's width and the G clef's reach below
/// and above the bottom line; an accidental's width plus the gap to the next.
const CLEF_WIDTH: f32 = 2.7;
const BELOW: f32 = 1.7;
const ABOVE: f32 = 5.5;
const ACCIDENTAL: f32 = 1.1;

/// A notehead's width, and how far a ledger line reaches past it on each side, in spaces.
const HEAD_WIDTH: f32 = 1.18;
const LEDGER_EXTENSION: f32 = 0.4;

/// Beats to a bar: accidentals hold until the bar's end.
const BEATS_PER_BAR: f64 = 4.0;

/// The fewest spaces between two notes one after the other, however close their beats.
const NOTE_GAP: f32 = 3.2;

/// The room a clef change takes before its note, in spaces, on top of [`NOTE_GAP`]; and where
/// the small clef starts, left of the note's head (or accidental).
const CLEF_CHANGE_ROOM: f32 = 2.6;
const CLEF_CHANGE_AT: f32 = 2.3;

/// Makes Bravura available to [`key_signature`] and [`draw`]. Call once, at the start: it sets
/// egui's fonts (the defaults plus Bravura).
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        FAMILY.to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../assets/fonts/Bravura.otf"
        ))),
    );
    // The text fonts come after Bravura only for egui's replacement character, which it
    // looks for in every family.
    let text = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = std::iter::once(FAMILY.to_owned()).chain(text).collect();
    fonts.families.insert(FontFamily::Name(FAMILY.into()), family);
    ctx.set_fonts(fonts);
}

/// Draws a Bravura glyph with its baseline at `baseline` and its left edge at `x`; `space` is
/// the staff space (a quarter of the font's em).
fn glyph(painter: &Painter, space: f32, c: char, x: f32, baseline: f32, colour: Color32) {
    let font = FontId::new(4.0 * space, FontFamily::Name(FAMILY.into()));
    let galley = painter.layout_no_wrap(c.to_string(), font, colour);
    // Where the galley puts the glyph's baseline, from its top.
    let offset = galley
        .rows
        .first()
        .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
        .unwrap_or(0.0);
    painter.galley(pos2(x, baseline - offset), galley, colour);
}

/// A treble staff with a G clef and the key signature of `sig` sharps (positive) or flats
/// (negative). Always as wide as seven accidentals, so a column of them lines up.
pub fn key_signature(ui: &mut Ui, sig: i8) -> egui::Response {
    let s = SPACE;
    let width = 7.0f32.mul_add(ACCIDENTAL, 0.5 + CLEF_WIDTH + 0.6 + 0.4) * s;
    let (rect, response) = ui.allocate_exact_size(vec2(width, (BELOW + ABOVE) * s), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect);
    let ink = ui.visuals().text_color();
    let bottom = BELOW.mul_add(-s, rect.max.y);
    let y = |step: i8| f32::from(step).mul_add(-s / 2.0, bottom);
    let line = Stroke::new(1.0, ui.visuals().weak_text_color());
    for step in [0, 2, 4, 6, 8] {
        painter.hline(rect.x_range(), y(step), line);
    }
    let left = 0.5f32.mul_add(s, rect.min.x);
    glyph(&painter, s, G_CLEF, left, y(Clef::Treble.line()), ink);
    signature_glyphs(
        &painter,
        s,
        Clef::Treble,
        sig,
        (CLEF_WIDTH + 0.6).mul_add(s, left),
        &y,
        ink,
    );
    response
}

/// Draws the key signature's accidentals from `x` on, each at `y(step)`; returns where they end.
fn signature_glyphs(
    painter: &Painter,
    s: f32,
    clef: Clef,
    sig: i8,
    mut x: f32,
    y: &dyn Fn(i8) -> f32,
    ink: Color32,
) -> f32 {
    let (symbol, steps) = if sig >= 0 { (SHARP, SHARPS) } else { (FLAT, FLATS) };
    let shift = match clef {
        Clef::Treble => 0,
        Clef::Bass => -2,
    };
    for &step in steps.iter().take(usize::from(sig.unsigned_abs())) {
        glyph(painter, s, symbol, x, y(step.saturating_add(shift)), ink);
        x = ACCIDENTAL.mul_add(s, x);
    }
    x
}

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
    const fn line(self) -> i8 {
        match self {
            Self::Treble => 2,
            Self::Bass => 6,
        }
    }

    const fn glyph(self) -> char {
        match self {
            Self::Treble => G_CLEF,
            Self::Bass => F_CLEF,
        }
    }

    /// The smaller clef written where a staff changes clef.
    const fn change_glyph(self) -> char {
        match self {
            Self::Treble => G_CLEF_CHANGE,
            Self::Bass => F_CLEF_CHANGE,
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
    pub const fn step(self, clef: Clef) -> i32 {
        self.diatonic.wrapping_sub(clef.bottom())
    }
}

/// How the key signature of `sig` sharps (positive) or flats (negative) alters `letter`.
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

/// How each note of `song` is written in the key of `sig` sharps (positive) or flats
/// (negative) and the song's key changes after, in the song's order. An accidental is written where a note differs from what
/// its place on its staff reads as by then: the key signature, or an accidental earlier in the
/// same bar.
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
fn key_at(song: &Song, sig: i8, beat: f64) -> i8 {
    song.keys
        .iter()
        .rfind(|&&(b, _)| b <= beat + 1e-6)
        .map_or(sig, |&(_, k)| k)
}

/// The ledger lines a note `step`s above its staff's bottom line needs, as steps.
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
fn staves(song: &Song) -> Vec<Clef> {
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
fn closest_beats(song: &Song) -> f64 {
    song.notes
        .windows(2)
        .filter_map(|w| match w {
            [a, b] if b.beat - a.beat > 1e-3 => Some(b.beat - a.beat),
            _ => None,
        })
        .fold(1.0, f64::min)
}

/// The colours the staff is drawn with.
pub struct Colours {
    pub paper: Color32,
    pub ink: Color32,
    pub lines: Color32,
    pub cursor: Color32,
    pub hit: Color32,
    /// Played, but after a wrong key first (waiting).
    pub retry: Color32,
    pub missed: Color32,
}

/// Staff spaces above a system's top staff and below its bottom one (ledger lines and fingers),
/// and between the two staves of the grand staff.
const MARGIN: f32 = 4.5;
const BETWEEN: f32 = 7.0;

/// A system is stretched to the full width, but never to more than this many times its natural
/// spacing (a short last line stays as it is).
const MOST_STRETCH: f32 = 1.8;

/// The bars of each line of music, as (first bar, bars after the last), filled from the left:
/// a line takes bars while they fit in `width` (at least one), and a bar in `breaks` starts a
/// new one. `bars`: each bar's width.
pub fn lines(bars: &[f32], breaks: &[usize], width: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (i, &w) in bars.iter().enumerate() {
        let forced = i > start && breaks.contains(&i);
        if i > start && (forced || used + w > width) {
            out.push((start, i));
            start = i;
            used = 0.0;
        }
        used += w;
    }
    if start < bars.len() {
        out.push((start, bars.len()));
    }
    out
}

/// The systems shown on the page, as (system, slot from the top), with `current` being read:
/// `slots` at once; when the player moves on to a slot's next system, the system just finished
/// is replaced by the one after, so the line being read stays still and the next one is
/// always there to read ahead ("half-page turns").
pub fn shown_systems(current: usize, systems: usize, slots: usize) -> Vec<(usize, usize)> {
    let slots = slots.max(1);
    (current..systems.min(current.saturating_add(slots)))
        .map(|k| (k, k.checked_rem(slots).unwrap_or(0)))
        .collect()
}

/// The page: the staff space, the staves, and the systems of bars.
struct Page<'a> {
    song: &'a Song,
    heads: &'a [Head],
    /// The staff space, in points.
    space: f32,
    /// The staves of a system from the top, named by their usual clef ([`Head::staff`]).
    staves: Vec<Clef>,
    /// A system's height, in points.
    tall: f32,
    /// Points a beat, before a line is stretched.
    per_beat: f32,
    /// The smallest gap between notes, in beats.
    gap: f64,
}

/// A system as laid out: its bars, where it is, and its spacing.
struct System {
    from: f64,
    to: f64,
    top: f32,
    left: f32,
    /// Where the notes start (after the clefs and key signature), and where the system ends.
    notes: f32,
    right: f32,
    per_beat: f32,
}

impl Page<'_> {
    /// A staff's bottom line in a system starting at `top`.
    fn bottom(&self, top: f32, staff: Clef) -> f32 {
        let i = self.staves.iter().position(|&c| c == staff).unwrap_or(0);
        let i = f32::from(u8::try_from(i).unwrap_or(0));
        self.space.mul_add(i.mul_add(4.0 + BETWEEN, MARGIN + 4.0), top)
    }

    /// The height of `step`s above `staff`'s bottom line.
    fn y(&self, top: f32, staff: Clef, step: i32) -> f32 {
        let step = f32::from(i16::try_from(step).unwrap_or(0));
        step.mul_add(-self.space / 2.0, self.bottom(top, staff))
    }

    /// The top line of the top staff and the bottom line of the bottom staff.
    fn span(&self, top: f32) -> (f32, f32) {
        let first = self.staves.first().map_or(top, |&f| self.y(top, f, 8));
        let last = self.staves.last().map_or(top, |&l| self.y(top, l, 0));
        (first, last)
    }

    /// The notes from beat `from` up to `to`, with their heads and index.
    fn notes_in(&self, from: f64, to: f64) -> impl Iterator<Item = (usize, &Note, &Head)> {
        self.song
            .notes
            .iter()
            .zip(self.heads)
            .enumerate()
            .filter(move |(_, (n, _))| n.beat >= from - 1e-6 && n.beat < to - 1e-6)
            .map(|(i, (n, h))| (i, n, h))
    }

    /// Clef changes drawn in the system (not on its first notes: the clef at its start says so).
    fn changes(&self, from: f64, to: f64) -> Vec<f64> {
        let mut first: Vec<Clef> = Vec::new();
        let mut out: Vec<f64> = Vec::new();
        for (_, n, h) in self.notes_in(from, to) {
            let opening = !first.contains(&h.staff);
            if opening {
                first.push(h.staff);
            }
            if h.clef_change && !opening && !out.iter().any(|&b| (b - n.beat).abs() < 1e-6) {
                out.push(n.beat);
            }
        }
        out
    }

    /// The room made for clef changes in a system before beat `b`, in points.
    fn room(&self, changes: &[f64], b: f64) -> f32 {
        let n = changes.iter().filter(|&&c| c <= b + 1e-6).count();
        f32::from(u8::try_from(n).unwrap_or(u8::MAX)) * CLEF_CHANGE_ROOM * self.space
    }

    /// Where beat `b` is across in `sys`.
    fn x(&self, sys: &System, changes: &[f64], b: f64) -> f32 {
        #[expect(clippy::cast_possible_truncation, reason = "a few hundred beats")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let beats = (b - sys.from + self.gap / 2.0) as f32;
        beats.mul_add(sys.per_beat, sys.notes) + self.room(changes, b)
    }

    /// The clef each staff starts `from` in: its first note's there, or its last note's before.
    fn clef_at(&self, staff: Clef, from: f64) -> Clef {
        let on = || {
            self.song
                .notes
                .iter()
                .zip(self.heads)
                .filter(move |(_, h)| h.staff == staff)
        };
        on().find(|(n, _)| n.beat >= from - 1e-6)
            .or_else(|| on().rfind(|(n, _)| n.beat < from))
            .map_or(staff, |(_, h)| h.clef)
    }

    /// The clef in force on `staff` just before beat `to`: its last note's before, or its first.
    fn clef_before(&self, staff: Clef, to: f64) -> Clef {
        let on = || {
            self.song
                .notes
                .iter()
                .zip(self.heads)
                .filter(move |(_, h)| h.staff == staff)
        };
        on().rfind(|(n, _)| n.beat < to - 1e-6)
            .or_else(|| on().next())
            .map_or(staff, |(_, h)| h.clef)
    }

    /// The warning clefs at the end of a line before beat `to`: (staff, the next line's clef)
    /// where the next line starts in another clef.
    fn warnings(&self, to: f64) -> Vec<(Clef, Clef)> {
        self.staves
            .iter()
            .filter_map(|&st| {
                let next = self.clef_at(st, to);
                (next != self.clef_before(st, to)).then_some((st, next))
            })
            .collect()
    }

    /// The song's lines of bars ([`lines`]) in `width` points: each bar's natural width, and
    /// the song's breaks.
    fn systems(&self, width: f32) -> Vec<(usize, usize)> {
        let bar_count = (self.song.end() / BEATS_PER_BAR).ceil().max(1.0);
        let mut bars = Vec::new();
        for i in 0..=9999u32 {
            if f64::from(i) >= bar_count {
                break;
            }
            let from = f64::from(i) * BEATS_PER_BAR;
            let room = self.room(&self.changes(from, from + BEATS_PER_BAR), f64::INFINITY);
            bars.push(4.0f32.mul_add(self.per_beat, room));
        }
        let breaks: Vec<usize> = self
            .song
            .breaks
            .iter()
            .filter_map(|&b| {
                #[expect(clippy::cast_possible_truncation, reason = "a bar number")]
                #[expect(clippy::cast_sign_loss, reason = "clamped to 0 first")]
                #[expect(clippy::as_conversions, reason = "no as-free f64 to usize conversion")]
                let bar = (b / BEATS_PER_BAR).round().max(0.0) as usize;
                (bar > 0).then_some(bar)
            })
            .collect();
        lines(&bars, &breaks, width.max(self.per_beat))
    }

    /// The width of the clefs and key signature at a system's start, in points.
    fn header(&self, sig: i8) -> f32 {
        let accidentals = f32::from(sig.unsigned_abs().min(7));
        accidentals.mul_add(ACCIDENTAL, 2.6 + CLEF_WIDTH + 1.0 + 0.6) * self.space
    }
}

/// Draws `song` on a page of music in `area`, in the key of `sig` sharps or flats (and the
/// song's key changes): lines of whole bars, each starting with its clefs and key signature,
/// two at a time when they fit. The song's `beat` picks the line being read, with a cursor at
/// the beat; the page turns a line at a time ([`shown_systems`]). `run` gives each note's
/// status (played, missed).
pub fn draw(painter: &Painter, area: Rect, song: &Song, run: Option<&Run>, sig: i8, beat: f64, colours: &Colours) {
    painter.rect_filled(area, 0.0, colours.paper);
    let staves = staves(song);
    let count = f32::from(u8::try_from(staves.len()).unwrap_or(2));
    // A system's height in spaces: the margins, four spaces a staff, the gap between staves.
    let tall = 2.0f32.mul_add(MARGIN, 4.0f32.mul_add(count, BETWEEN * (count - 1.0)));
    // Two systems when they fit at a readable size, else one as large as fits.
    let two = area.height() / (2.0 * tall);
    let (slots, space) = if two >= 7.5 {
        (2, two.min(13.0))
    } else {
        (1, (area.height() / tall).clamp(4.0, 16.0))
    };
    let heads = heads(song, sig);
    let gap = closest_beats(song);
    #[expect(clippy::cast_possible_truncation, reason = "a fraction of a beat")]
    #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
    let per_beat = NOTE_GAP * space / gap as f32;
    let page = Page {
        song,
        heads: &heads,
        space,
        staves,
        tall: tall * space,
        per_beat,
        gap,
    };
    let left = 2.0f32.mul_add(space, area.left());
    let widest = song
        .keys
        .iter()
        .map(|&(_, k)| k.unsigned_abs())
        .fold(sig.unsigned_abs(), u8::max);
    let width = area.right() - space - left - page.header(i8::try_from(widest).unwrap_or(7));
    let systems = page.systems(width);
    // The line being read: the last one starting at or before the beat.
    let current = systems
        .iter()
        .rposition(|&(first, _)| bar_beat(first) <= beat + 1e-6)
        .unwrap_or(0);
    // The page's systems as a block, centred in the area.
    let used = f32::from(u8::try_from(slots.min(systems.len()).max(1)).unwrap_or(1)) * page.tall;
    let top = area.top() + ((area.height() - used) / 2.0).max(0.0);
    let mut laid = Vec::new();
    for (k, slot) in shown_systems(current, systems.len(), slots) {
        let Some(&(first, end)) = systems.get(k) else { continue };
        let (from, to) = (bar_beat(first), bar_beat(end));
        let sys_sig = key_at(song, sig, from);
        let notes = left + page.header(sys_sig);
        let changes = page.changes(from, to);
        let more = k.saturating_add(1) < systems.len();
        let warnings = if more { page.warnings(to) } else { Vec::new() };
        let warning_room = if warnings.is_empty() {
            0.0
        } else {
            CLEF_CHANGE_ROOM * space
        };
        let rooms = page.room(&changes, to) + warning_room;
        #[expect(clippy::cast_possible_truncation, reason = "a few bars")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let beats = (to - from) as f32;
        let fill = (area.right() - space - notes - rooms) / beats;
        let per_beat_here = fill.min(per_beat * MOST_STRETCH).max(per_beat.min(fill));
        let right = beats.mul_add(per_beat_here, notes + rooms).min(area.right() - space);
        let slot = f32::from(u8::try_from(slot).unwrap_or(0));
        let sys = System {
            from,
            to,
            top: slot.mul_add(page.tall, top),
            left,
            notes,
            right,
            per_beat: per_beat_here,
        };
        laid.push((k, sys, changes, sys_sig, warnings));
    }
    // Lines that are all short (the trainer's phrases, a short song) are centred as a block;
    // when one fills the width, nothing moves (a short last line stays at the left).
    let widest = laid.iter().map(|(_, s, ..)| s.right).fold(left, f32::max);
    let shift = ((area.right() - space - widest) / 2.0).max(0.0);
    for (k, mut sys, changes, sys_sig, warnings) in laid {
        sys.left += shift;
        sys.notes += shift;
        sys.right += shift;
        draw_system(
            painter,
            &page,
            &sys,
            &changes,
            sys_sig,
            run,
            (k == current).then_some(beat),
            colours,
        );
        let the_end = k.saturating_add(1) == systems.len() && !song.endless;
        draw_bar_line(painter, &page, &sys, sys.right, the_end, colours);
        for (st, clef) in warnings {
            let at = CLEF_CHANGE_AT.mul_add(-space, 0.2f32.mul_add(-space, sys.right));
            let y = page.y(sys.top, st, i32::from(clef.line()));
            glyph(painter, space, clef.change_glyph(), at, y, colours.ink);
        }
    }
}

/// The beat a bar starts on.
fn bar_beat(bar: usize) -> f64 {
    f64::from(u32::try_from(bar).unwrap_or(u32::MAX)) * BEATS_PER_BAR
}

/// The bar line at a system's end: a double one (thin, thick) at the song's end.
fn draw_bar_line(p: &Painter, page: &Page, sys: &System, x: f32, last: bool, colours: &Colours) {
    let (first, bottom) = page.span(sys.top);
    if last {
        let thick = 0.5 * page.space;
        p.rect_filled(
            Rect::from_min_max(pos2(x - thick, first), pos2(x, bottom)),
            0.0,
            colours.ink,
        );
        p.vline(
            0.75f32.mul_add(-page.space, x - thick),
            first..=bottom,
            Stroke::new(1.0, colours.ink),
        );
    } else {
        p.vline(x, first..=bottom, Stroke::new(1.0, colours.lines));
    }
}

/// One system: staves, brace, clefs, key signature, bar lines, notes, and the cursor at
/// `cursor` (the song's beat) when it is the line being read.
#[expect(clippy::too_many_arguments, reason = "one drawing call with its inputs")]
fn draw_system(
    p: &Painter,
    page: &Page,
    sys: &System,
    changes: &[f64],
    sig: i8,
    run: Option<&Run>,
    cursor: Option<f64>,
    colours: &Colours,
) {
    let s = page.space;
    let line = Stroke::new(1.0, colours.lines);
    let (first, last) = page.span(sys.top);
    for &staff in &page.staves {
        for step in [0, 2, 4, 6, 8] {
            p.hline(sys.left..=sys.right, page.y(sys.top, staff, step), line);
        }
    }
    p.vline(sys.left, first..=last, line);
    if page.staves.len() > 1 {
        glyph(
            p,
            (last - first) / 4.0,
            BRACE,
            0.9f32.mul_add(-s, sys.left),
            last,
            colours.ink,
        );
    }
    for &staff in &page.staves {
        let clef = page.clef_at(staff, sys.from);
        let x = 0.6f32.mul_add(s, sys.left);
        glyph(
            p,
            s,
            clef.glyph(),
            x,
            page.y(sys.top, staff, i32::from(clef.line())),
            colours.ink,
        );
        let y = |step: i8| page.y(sys.top, staff, i32::from(step));
        signature_glyphs(p, s, clef, sig, (CLEF_WIDTH + 1.0).mul_add(s, x), &y, colours.ink);
    }
    let half = HEAD_WIDTH * s / 2.0;
    // Where a bar line goes before the notes at `bar`: halfway from the bar's last note, or,
    // when a clef changes there, just before the notes (and their accidentals), so the small
    // clef goes before the bar line, as printed music has it.
    let bar_x = |bar: f64| {
        if changes.iter().any(|&c| (c - bar).abs() < 1e-6) {
            let accidental = page.notes_in(bar, bar + 1e-3).any(|(_, _, h)| h.accidental.is_some());
            let room: f32 = if accidental { 2.2 } else { 0.9 };
            room.mul_add(-s, page.x(sys, changes, bar) - half)
        } else {
            page.x(sys, &[], bar - page.gap / 2.0) + page.room(changes, bar - page.gap)
        }
    };
    let mut bar = sys.from + BEATS_PER_BAR;
    for _ in 0..64 {
        if bar >= sys.to - 1e-6 {
            break;
        }
        p.vline(bar_x(bar), first..=last, line);
        bar += BEATS_PER_BAR;
    }
    if let Some(b) = cursor {
        let x = page.x(sys, changes, b.max(sys.from));
        p.vline(
            x,
            1.5f32.mul_add(-s, first)..=1.5f32.mul_add(s, last),
            Stroke::new(2.0, colours.cursor),
        );
    }
    for (i, n, h) in page.notes_in(sys.from, sys.to) {
        let colour = match run.map_or(Status::Coming, |r| r.status(i)) {
            Status::Coming => colours.ink,
            Status::Hit if run.is_some_and(|r| r.first_try_wrong(i)) => colours.retry,
            Status::Hit => colours.hit,
            Status::Missed => colours.missed,
        };
        let clef_from = (h.clef_change && changes.iter().any(|&c| (c - n.beat).abs() < 1e-6))
            .then(|| ((n.beat / BEATS_PER_BAR).fract().abs() < 1e-6).then(|| bar_x(n.beat)));
        draw_note(p, page, sys, changes, n, h, clef_from, colour, colours.ink);
    }
}

/// A note: ledger lines, head, accidental, a clef change before it (`clef_from`: drawn, and
/// from the bar line when it starts a bar), its finger.
#[expect(clippy::too_many_arguments, reason = "one drawing call with its inputs")]
#[expect(clippy::option_option, reason = "no clef change; or one, before a bar line or not")]
fn draw_note(
    p: &Painter,
    page: &Page,
    sys: &System,
    changes: &[f64],
    note: &Note,
    head: &Head,
    clef_from: Option<Option<f32>>,
    colour: Color32,
    ink: Color32,
) {
    let s = page.space;
    let half = HEAD_WIDTH * s / 2.0;
    let x = page.x(sys, changes, note.beat) + if head.shifted { HEAD_WIDTH * s } else { 0.0 };
    let reach = LEDGER_EXTENSION.mul_add(s, half);
    for step in ledger_lines(head.step) {
        p.hline(
            (x - reach)..=(x + reach),
            page.y(sys.top, head.staff, step),
            Stroke::new(1.3, ink),
        );
    }
    let baseline = page.y(sys.top, head.staff, head.step);
    glyph(p, s, NOTEHEAD, x - half, baseline, colour);
    let mut before = x - half;
    if let Some(a) = head.accidental {
        let (symbol, width) = match a {
            2 => (DOUBLE_SHARP, 1.0f32),
            1 => (SHARP, 1.0),
            0 => (NATURAL, 0.68),
            -1 => (FLAT, 0.9),
            _ => (DOUBLE_FLAT, 1.65),
        };
        before = (width + 0.25).mul_add(-s, x - half);
        glyph(p, s, symbol, before, baseline, colour);
    }
    if let Some(bar) = clef_from {
        let at = CLEF_CHANGE_AT.mul_add(-s, bar.unwrap_or(before));
        let y = page.y(sys.top, head.staff, i32::from(head.clef.line()));
        glyph(p, s, head.clef.change_glyph(), at, y, ink);
    }
    // The finger: above the treble staff, below the bass staff, clear of the note.
    if let Some(finger) = note.finger {
        let (step, align) = match head.staff {
            Clef::Treble => (head.step.saturating_add(3).max(11), Align2::CENTER_BOTTOM),
            Clef::Bass => (head.step.saturating_sub(3).min(-3), Align2::CENTER_TOP),
        };
        let size = (1.5 * s).max(10.0);
        let at = pos2(x, page.y(sys.top, head.staff, step));
        p.text(at, align, finger.to_string(), FontId::proportional(size), colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingering::{Exercise, Kind, Scale};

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
    fn bars_fill_lines_from_the_left() {
        // Bars 100 wide, 250 to a line: two a line.
        assert_eq!(lines(&[100.0; 5], &[], 250.0), vec![(0, 2), (2, 4), (4, 5)]);
        // A bar wider than a line still gets one.
        assert_eq!(lines(&[300.0, 100.0], &[], 250.0), vec![(0, 1), (1, 2)]);
        // A break starts a line early: the trainer's phrases, two bars each.
        assert_eq!(lines(&[50.0; 6], &[2, 4], 1000.0), vec![(0, 2), (2, 4), (4, 6)]);
        assert_eq!(lines(&[], &[], 100.0), Vec::<(usize, usize)>::new());
    }

    #[test]
    fn the_page_turns_a_line_at_a_time() {
        // Two lines shown: reading the first, the second waits below.
        assert_eq!(shown_systems(0, 5, 2), vec![(0, 0), (1, 1)]);
        // On the second, the third replaces the first, at the top; the second stays put.
        assert_eq!(shown_systems(1, 5, 2), vec![(1, 1), (2, 0)]);
        assert_eq!(shown_systems(2, 5, 2), vec![(2, 0), (3, 1)]);
        // The last line alone; one slot: one line.
        assert_eq!(shown_systems(4, 5, 2), vec![(4, 0)]);
        assert_eq!(shown_systems(3, 5, 1), vec![(3, 0)]);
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
