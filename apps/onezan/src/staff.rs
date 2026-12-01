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
use crate::waterfall::{Run, Song, Status};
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
fn signature_alter(letter: u8, sig: i8) -> i8 {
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
/// (negative), in the song's order. An accidental is written where a note differs from what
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
            .map_or_else(|| signature_alter(p.letter(), sig), |&(_, _, a)| a);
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

/// The staves `song` needs: the grand staff, or the one staff when only one hand plays.
fn staves(song: &Song) -> Vec<Clef> {
    let right = song.notes.iter().any(|n| n.hand == Hand::Right);
    let left = song.notes.iter().any(|n| n.hand == Hand::Left);
    match (right, left) {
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
    pub missed: Color32,
}

/// Staff spaces above the top staff and below the bottom one (ledger lines and fingers), and
/// between the two staves of the grand staff.
const MARGIN: f32 = 5.0;
const BETWEEN: f32 = 7.0;

/// Where things go in the area: the staff space, the staves from the top, and where the
/// notes move past the cursor.
struct Layout {
    /// The staff space, in points.
    space: f32,
    /// The staves from the top, named by their usual clef ([`Head::staff`]).
    staves: Vec<Clef>,
    top: f32,
    /// Where the fixed part (clefs, key signatures) ends and the notes begin.
    header: f32,
    cursor: f32,
    right: f32,
    /// Points a beat, and the song's beat at the cursor.
    per_beat: f64,
    beat: f64,
    /// The beats where a clef changes: room is made before each, over the gap before it.
    changes: Vec<f64>,
    gap: f64,
}

impl Layout {
    /// A staff's bottom line.
    fn bottom(&self, staff: Clef) -> f32 {
        let i = self.staves.iter().position(|&c| c == staff).unwrap_or(0);
        let i = f32::from(u8::try_from(i).unwrap_or(0));
        self.space.mul_add(i.mul_add(4.0 + BETWEEN, MARGIN + 4.0), self.top)
    }

    /// The height of `step`s above `staff`'s bottom line.
    fn y(&self, staff: Clef, step: i32) -> f32 {
        let step = f32::from(i16::try_from(step).unwrap_or(0));
        step.mul_add(-self.space / 2.0, self.bottom(staff))
    }

    /// The room made for clef changes up to beat `b`, in points: each change's room grows over
    /// the gap before it, so the music moves on smoothly as it passes the cursor.
    fn room(&self, b: f64) -> f64 {
        let room = f64::from(CLEF_CHANGE_ROOM * self.space);
        self.changes
            .iter()
            .map(|&c| ((b - c) / self.gap + 1.0).clamp(0.0, 1.0) * room)
            .sum()
    }

    /// The top line of the top staff, and the bottom line of the bottom staff.
    fn span(&self) -> (f32, f32) {
        let first = self.staves.first().map_or(self.top, |&f| self.y(f, 8));
        let last = self.staves.last().map_or(self.top, |&l| self.y(l, 0));
        (first, last)
    }

    /// Where the song's beat `b` is across.
    fn x(&self, b: f64) -> f32 {
        let v = (b - self.beat).mul_add(self.per_beat, f64::from(self.cursor)) + self.room(b) - self.room(self.beat);
        #[expect(clippy::cast_possible_truncation, reason = "screen coordinates")]
        #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
        let v = v.clamp(-1e6, 1e6) as f32;
        v
    }

    /// Whether something at `x` is in sight, right of the fixed part.
    fn shown(&self, x: f32) -> bool {
        x > 2.0f32.mul_add(-self.space, self.header) && x < 2.0f32.mul_add(self.space, self.right)
    }
}

/// Draws `song` on the staff in `area`, written in the key of `sig` sharps or flats, at the
/// song's `beat`: the notes move left past a cursor a quarter of the way in, the clefs and key
/// signature stay. `run` gives each note's status (played, missed).
pub fn draw(painter: &Painter, area: Rect, song: &Song, run: Option<&Run>, sig: i8, beat: f64, colours: &Colours) {
    painter.rect_filled(area, 0.0, colours.paper);
    let staves = staves(song);
    let count = f32::from(u8::try_from(staves.len()).unwrap_or(2));
    // Height in spaces: the margins, four spaces a staff, the gaps between staves.
    let tall = 2.0f32.mul_add(MARGIN, 4.0f32.mul_add(count, BETWEEN * (count - 1.0)));
    let space = (area.height() / tall).clamp(5.0, 16.0);
    let heads = heads(song, sig);
    let mut changes: Vec<f64> = song
        .notes
        .iter()
        .zip(&heads)
        .filter(|(_, h)| h.clef_change)
        .map(|(n, _)| n.beat)
        .collect();
    changes.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut layout = Layout {
        space,
        staves,
        top: (tall * space).mul_add(-0.5, area.center().y),
        header: area.left() + space,
        cursor: 0.0,
        right: area.right(),
        per_beat: f64::from(NOTE_GAP * space) / closest_beats(song),
        beat,
        changes,
        gap: closest_beats(song),
    };
    // Each staff's clef at the cursor: the last note's there (the first's before the song).
    let clef_now = |staff: Clef| {
        let on = || song.notes.iter().zip(&heads).filter(move |(_, h)| h.staff == staff);
        on().rfind(|(n, _)| n.beat <= beat + 1e-6)
            .or_else(|| on().next())
            .map_or(staff, |(_, h)| h.clef)
    };
    let clefs: Vec<(Clef, Clef)> = layout.staves.iter().map(|&st| (st, clef_now(st))).collect();
    layout.header = draw_fixed(painter, &layout, area, &clefs, sig, colours);
    layout.cursor = (area.right() - layout.header).mul_add(0.25, layout.header);
    let notes = painter.with_clip_rect(Rect::from_min_max(pos2(layout.header, area.top()), area.max));
    draw_moving(&notes, &layout, song, &heads, run, colours);
}

/// The staves, a brace and the line joining them on the left, the clefs (`clefs`: per staff,
/// the clef in force) and key signatures; returns where they end, across.
fn draw_fixed(painter: &Painter, l: &Layout, area: Rect, clefs: &[(Clef, Clef)], sig: i8, colours: &Colours) -> f32 {
    let s = l.space;
    let line = Stroke::new(1.0, colours.lines);
    // Room for the brace left of the staves.
    let left = 2.0f32.mul_add(s, area.left());
    let (first, last) = l.span();
    for &clef in &l.staves {
        for step in [0, 2, 4, 6, 8] {
            painter.hline(left..=area.right(), l.y(clef, step), line);
        }
    }
    painter.vline(left, first..=last, line);
    if l.staves.len() > 1 {
        glyph(
            painter,
            (last - first) / 4.0,
            BRACE,
            0.9f32.mul_add(-s, left),
            last,
            colours.ink,
        );
    }
    let mut end = left;
    for &(staff, clef) in clefs {
        let x = 0.6f32.mul_add(s, left);
        glyph(
            painter,
            s,
            clef.glyph(),
            x,
            l.y(staff, i32::from(clef.line())),
            colours.ink,
        );
        let y = |step: i8| l.y(staff, i32::from(step));
        let after = (CLEF_WIDTH + 1.0).mul_add(s, x);
        end = end.max(signature_glyphs(painter, s, clef, sig, after, &y, colours.ink));
    }
    end + s
}

/// The cursor, the bar lines and the notes, at the song's beat.
fn draw_moving(p: &Painter, l: &Layout, song: &Song, heads: &[Head], run: Option<&Run>, colours: &Colours) {
    let s = l.space;
    let (first, last) = l.span();
    let line = Stroke::new(1.0, colours.lines);
    p.vline(
        l.cursor,
        2.0f32.mul_add(-s, first)..=2.0f32.mul_add(s, last),
        Stroke::new(2.0, colours.cursor),
    );
    let half = HEAD_WIDTH * s / 2.0;
    // Where a bar line goes before the notes at `bar`: halfway from the bar's last note, or,
    // when a clef changes there, just before the notes (and their accidentals), so the small
    // clef goes before the bar line, as printed music has it.
    let bar_x = |bar: f64| {
        if l.changes.iter().any(|&c| (c - bar).abs() < 1e-6) {
            let accidental = song
                .notes
                .iter()
                .zip(heads)
                .any(|(n, h)| (n.beat - bar).abs() < 1e-6 && h.accidental.is_some());
            let room: f32 = if accidental { 2.2 } else { 0.9 };
            room.mul_add(-s, l.x(bar) - half)
        } else {
            l.x(bar - closest_beats(song) / 2.0)
        }
    };
    let starts_bar = |beat: f64| beat > 0.0 && (beat / BEATS_PER_BAR).fract().abs() < 1e-6;
    let bars = (song.end() / BEATS_PER_BAR).ceil();
    for i in 1..=1000u32 {
        if f64::from(i) >= bars {
            break;
        }
        let x = bar_x(f64::from(i) * BEATS_PER_BAR);
        if l.shown(x) {
            p.vline(x, first..=last, line);
        }
    }
    for (i, (n, h)) in song.notes.iter().zip(heads).enumerate() {
        let x = l.x(n.beat) + if h.shifted { HEAD_WIDTH * s } else { 0.0 };
        if !l.shown(x) {
            continue;
        }
        let colour = match run.map_or(Status::Coming, |r| r.status(i)) {
            Status::Coming => colours.ink,
            Status::Hit => colours.hit,
            Status::Missed => colours.missed,
        };
        let reach = LEDGER_EXTENSION.mul_add(s, half);
        for step in ledger_lines(h.step) {
            p.hline(
                (x - reach)..=(x + reach),
                l.y(h.staff, step),
                Stroke::new(1.3, colours.ink),
            );
        }
        let baseline = l.y(h.staff, h.step);
        glyph(p, s, NOTEHEAD, x - half, baseline, colour);
        let mut before = x - half;
        if let Some(a) = h.accidental {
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
        if h.clef_change {
            let from = if starts_bar(n.beat) { bar_x(n.beat) } else { before };
            let at = CLEF_CHANGE_AT.mul_add(-s, from);
            glyph(
                p,
                s,
                h.clef.change_glyph(),
                at,
                l.y(h.staff, i32::from(h.clef.line())),
                colours.ink,
            );
        }
        // The finger: above the treble staff, below the bass staff, clear of the note.
        if let Some(finger) = n.finger {
            let (step, align) = match h.staff {
                Clef::Treble => (h.step.saturating_add(3).max(11), Align2::CENTER_BOTTOM),
                Clef::Bass => (h.step.saturating_sub(3).min(-3), Align2::CENTER_TOP),
            };
            let size = (1.6 * s).max(10.0);
            p.text(
                pos2(x, l.y(h.staff, step)),
                align,
                finger.to_string(),
                FontId::proportional(size),
                colour,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingering::{Exercise, Kind, Scale};
    use crate::waterfall::Note;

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
