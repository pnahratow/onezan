//! Which hand plays each note of piano music that does not say: one part holding both hands,
//! as a MIDI file recorded from a keyboard or written on one track gives it.
//!
//! A fixed split (middle C and up: the right hand) goes wrong wherever a melody dips below it
//! or a bass line climbs above it. [`split`] follows the hands instead, through the notes struck
//! together, in time: each group of notes is divided between the hands, and of the ways to
//! read the whole piece the one that costs least is kept (the best few are followed along, as
//! a choice that looks best for one chord may cost more a moment later). What costs:
//!
//! - a hand's notes, with those it still holds, spreading wider than it reaches (an octave
//!   easily, a tenth at a stretch) or numbering more than its five fingers;
//! - a hand moving far from where it last played (hands move little between notes), or
//!   striking a note while it still holds others (a hand mostly plays one line);
//! - the hands crossing: the left hand above a key the right hand holds, or above where the
//!   right hand is; and the other way round;
//! - one hand with both the highest and the lowest notes sounding while the other rests (the
//!   tune is on top, the bass below);
//! - a little, a hand far from where it usually plays (the left hand around C3, the right
//!   around G4), and more when the left hand goes above middle C or the right hand well
//!   below it. This picks the hand for the first notes and keeps a lone melody from staying in
//!   the left hand because it started low.

use crate::fingering::Hand;

/// Notes starting closer than this (in beats) are struck together: a chord, a little uneven
/// when played in.
const TOGETHER: f64 = 0.06;

/// Where each hand usually plays: C3 and G4.
const HOME_LEFT: f64 = 48.0;
const HOME_RIGHT: f64 = 67.0;

/// Above this the left hand pays more (middle C), below this the right hand (G3).
const HIGH_LEFT: f64 = 60.0;
const LOW_RIGHT: f64 = 55.0;

/// What the left hand's moves cost, the right hand's costing 1 a semitone: an accompaniment
/// leaps (a bass note, then a chord), a tune mostly steps.
const LEFT_MOVES: f64 = 0.6;

/// A note ending this little (in beats) after another starts was let go for it.
const LEGATO: f64 = 0.15;

/// Striking a note while holding others, for each held: a hand mostly plays one line at a time.
const WHILE_HOLDING: f64 = 2.5;

/// The left hand with the highest note sounding, or the right hand the lowest.
const OUTER: f64 = 4.0;

/// A hand reaches an octave easily, and stretches to this (a tenth); beyond, not at all.
const EASY: u8 = 12;
const REACH: u8 = 16;

/// What can't be played.
const NEVER: f64 = 1000.0;

/// A note to give a hand: its key, and when it starts and how long it lasts, in beats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Struck {
    pub key: u8,
    pub beat: f64,
    pub len: f64,
}

/// What one hand is doing.
#[derive(Default, Clone)]
struct HandNow {
    /// Where it has been playing: its notes' middle, the last ones counting most.
    at: Option<f64>,
    /// The keys it holds, with when each is let go.
    held: Vec<(u8, f64)>,
}

/// One way of reading the music so far: what the hands are doing, what it cost, and its last
/// choice ([`split`]'s trail).
#[derive(Clone)]
struct Reading {
    left: HandNow,
    right: HandNow,
    cost: f64,
    last: usize,
}

/// The readings kept at each step: a choice that looks best for one chord may cost more a
/// moment later.
const BEAM: usize = 24;

/// The hand for each of `notes`, in their order.
#[must_use]
pub fn split(notes: &[Struck]) -> Vec<Hand> {
    let mut order: Vec<(usize, Struck)> = notes.iter().copied().enumerate().collect();
    order.sort_by(|(_, a), (_, b)| a.beat.total_cmp(&b.beat).then(a.key.cmp(&b.key)));
    // The notes struck together, each group sorted by key.
    let mut groups: Vec<Vec<(usize, Struck)>> = Vec::new();
    let mut rest = &order[..];
    while let Some(&(_, first)) = rest.first() {
        let n = rest.iter().take_while(|(_, s)| s.beat - first.beat < TOGETHER).count();
        let (group, after) = rest.split_at(n);
        rest = after;
        let mut group = group.to_vec();
        group.sort_by_key(|(_, s)| s.key);
        groups.push(group);
    }
    // Each choice: (the choice before it, how many notes of its group the left hand takes);
    // the left hand takes the lowest notes, the right hand the rest.
    let mut trail: Vec<(usize, usize)> = Vec::new();
    let mut beam = vec![Reading {
        left: HandNow::default(),
        right: HandNow::default(),
        cost: 0.0,
        last: usize::MAX,
    }];
    for group in &groups {
        let now = group.first().map_or(0.0, |(_, s)| s.beat);
        let keys: Vec<u8> = group.iter().map(|(_, s)| s.key).collect();
        let mut next = Vec::new();
        for r in &mut beam {
            // Let go of what ended by now, or nearly: played legato, a note ends a little
            // after the next one starts.
            for h in [&mut r.left, &mut r.right] {
                h.held.retain(|&(_, end)| end > now + LEGATO);
            }
            for k in 0..=keys.len() {
                let (low, high) = keys.split_at(k);
                let mut to = r.clone();
                to.cost += cost(low, high, &r.left, &r.right);
                for (j, (_, s)) in group.iter().enumerate() {
                    let hand = if j < k { &mut to.left } else { &mut to.right };
                    hand.held.push((s.key, s.beat + s.len));
                }
                to.left.moved_to(low);
                to.right.moved_to(high);
                to.last = trail.len();
                trail.push((r.last, k));
                next.push(to);
            }
        }
        next.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        next.truncate(BEAM);
        beam = next;
    }
    // Back from the best reading's last choice.
    let mut hands = vec![Hand::Right; notes.len()];
    let mut at = beam.first().map_or(usize::MAX, |r| r.last);
    for group in groups.iter().rev() {
        let Some(&(before, k)) = trail.get(at) else { break };
        for (j, (i, _)) in group.iter().enumerate() {
            if let Some(h) = hands.get_mut(*i) {
                *h = if j < k { Hand::Left } else { Hand::Right };
            }
        }
        at = before;
    }
    hands
}

impl HandNow {
    /// The hand played `keys` (none: it rested): it is there now, partly.
    fn moved_to(&mut self, keys: &[u8]) {
        if !keys.is_empty() {
            let mid = middle(keys);
            self.at = Some(self.at.map_or(mid, |at| at.midpoint(mid)));
        }
    }
}

/// The mean of `keys` (not empty).
fn middle(keys: &[u8]) -> f64 {
    let sum: f64 = keys.iter().copied().map(f64::from).sum();
    sum / f64::from(u32::try_from(keys.len().max(1)).unwrap_or(u32::MAX))
}

/// The lowest and the highest of `keys`.
fn range(keys: impl Iterator<Item = u8>) -> Option<(u8, u8)> {
    keys.fold(None, |r, k| {
        Some(r.map_or((k, k), |(lo, hi): (u8, u8)| (lo.min(k), hi.max(k))))
    })
}

/// What it costs for the left hand to strike `low` and the right hand `high` (both sorted, the
/// one below the other), with the hands as they are.
fn cost(low: &[u8], high: &[u8], left: &HandNow, right: &HandNow) -> f64 {
    let mut c = one_hand(low, left, HOME_LEFT, LEFT_MOVES) + one_hand(high, right, HOME_RIGHT, 1.0);
    if let Some(&top) = low.last() {
        // Not above a key the right hand holds; and little above where it is.
        if right.held.iter().any(|&(k, _)| k <= top) {
            c += NEVER;
        }
        if let Some(at) = right.at {
            c = 3.0f64.mul_add((f64::from(top) - at).max(0.0), c);
        }
        c += (middle(low) - HIGH_LEFT).max(0.0);
    }
    if let Some(&bottom) = high.first() {
        if left.held.iter().any(|&(k, _)| k >= bottom) {
            c += NEVER;
        }
        if let Some(at) = left.at {
            c = 3.0f64.mul_add((at - f64::from(bottom)).max(0.0), c);
        }
        c += (LOW_RIGHT - middle(high)).max(0.0);
    }
    // The highest note sounding is the right hand's, the lowest the left hand's: the tune on
    // top, the bass below. One hand sounding two notes or more while the other rests has both.
    let l = range(left.held.iter().map(|&(k, _)| k).chain(low.iter().copied()));
    let r = range(right.held.iter().map(|&(k, _)| k).chain(high.iter().copied()));
    match (l, r) {
        (Some((lo, hi)), None) | (None, Some((lo, hi))) if lo != hi => c += OUTER,
        _ => {}
    }
    c
}

/// What it costs one hand, `now`, to strike `keys` too, with `home` where it usually plays and
/// `moves` what a semitone's move costs.
fn one_hand(keys: &[u8], now: &HandNow, home: f64, moves: f64) -> f64 {
    // Striking nothing costs nothing.
    let (false, Some((lo, hi))) = (
        keys.is_empty(),
        range(keys.iter().copied().chain(now.held.iter().map(|&(k, _)| k))),
    ) else {
        return 0.0;
    };
    let mut c = 0.0;
    let span = hi.saturating_sub(lo);
    if span > REACH || keys.len().saturating_add(now.held.len()) > 5 {
        c += NEVER;
    } else if span > EASY {
        c = 4.0f64.mul_add(f64::from(span.saturating_sub(EASY)), c);
    }
    let held = f64::from(u8::try_from(now.held.len()).unwrap_or(u8::MAX));
    c = WHILE_HOLDING.mul_add(held, c);
    let mid = middle(keys);
    c += now
        .at
        .map_or_else(|| 0.5 * (mid - home).abs(), |at| moves * (mid - at).abs());
    0.15f64.mul_add((mid - home).abs(), c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Hand::{Left as L, Right as R};

    /// Notes from (key, beat, len).
    fn notes(n: &[(u8, f64, f64)]) -> Vec<Struck> {
        n.iter().map(|&(key, beat, len)| Struck { key, beat, len }).collect()
    }

    /// The hands of `n`'s notes, by key and beat, in the order given.
    fn hands(n: &[(u8, f64, f64)]) -> Vec<Hand> {
        split(&notes(n))
    }

    #[test]
    fn a_melody_dipping_below_middle_c_stays_in_the_right_hand() {
        // Right: E4 D4 C4 B3 A3 B3 C4, half a beat each; left: C3 G3 E3 G3, a beat each.
        let rh = [64, 62, 60, 59, 57, 59, 60];
        let lh = [48, 55, 52, 55];
        let mut n: Vec<(u8, f64, f64)> = rh
            .iter()
            .enumerate()
            .map(|(i, &k)| (k, 0.5 * f64::from(u8::try_from(i).unwrap()), 0.5))
            .collect();
        n.extend(
            lh.iter()
                .enumerate()
                .map(|(i, &k)| (k, f64::from(u8::try_from(i).unwrap()) + 0.25, 0.75)),
        );
        let got = hands(&n);
        assert_eq!(&got[..7], [R; 7], "the melody");
        assert_eq!(&got[7..], [L; 4], "the bass");
    }

    #[test]
    fn a_bass_line_climbing_above_middle_c_stays_in_the_left_hand() {
        // Left: C3 E3 G3 C4 E4, a beat each, under a held right-hand chord C5 E5 G5.
        let mut n = vec![(72, 0.0, 5.0), (76, 0.0, 5.0), (79, 0.0, 5.0)];
        for (i, k) in [48u8, 52, 55, 60, 64].into_iter().enumerate() {
            n.push((k, f64::from(u8::try_from(i).unwrap()), 1.0));
        }
        let got = hands(&n);
        assert_eq!(&got[..3], [R; 3]);
        assert_eq!(&got[3..], [L; 5]);
    }

    #[test]
    fn a_wide_chord_is_split_at_its_widest_gap() {
        // C2 C3 | E4 G4 C5.
        let got = hands(&[
            (36, 0.0, 1.0),
            (48, 0.0, 1.0),
            (64, 0.0, 1.0),
            (67, 0.0, 1.0),
            (72, 0.0, 1.0),
        ]);
        assert_eq!(got, [L, L, R, R, R]);
    }

    #[test]
    fn a_lone_melody_is_the_right_hands_even_when_it_starts_low() {
        // G3 A3 B3 C4 D4 E4 F4 G4 A4, one at a time.
        let n: Vec<(u8, f64, f64)> = [55u8, 57, 59, 60, 62, 64, 65, 67, 69]
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, f64::from(u8::try_from(i).unwrap()), 1.0))
            .collect();
        let got = hands(&n);
        assert_eq!(got[4..], [R; 5], "from D4 on, at the latest");
        // Once the right hand's, it keeps the line: no hand changes after the first one.
        let changes = got.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes <= 1, "{got:?}");
    }

    #[test]
    fn a_low_bass_note_under_a_melody_is_the_left_hands() {
        // Melody E4 F4 G4 over a held C2.
        let got = hands(&[(36, 0.0, 3.0), (64, 0.0, 1.0), (65, 1.0, 1.0), (67, 2.0, 1.0)]);
        assert_eq!(got, [L, R, R, R]);
    }

    #[test]
    fn a_waltz_keeps_its_accompaniment_and_tune_apart() {
        // Left, each bar: C3, then E3 G3 twice. Right: G4, E4, then C4 B3 A3 B3 in eighths.
        let mut n = Vec::new();
        for bar in 0..2u8 {
            let b = 3.0 * f64::from(bar);
            n.extend([
                (48, b, 1.0),
                (52, b + 1.0, 1.0),
                (55, b + 1.0, 1.0),
                (52, b + 2.0, 1.0),
                (55, b + 2.0, 1.0),
            ]);
        }
        let lh = n.len();
        n.extend([
            (67, 0.0, 1.0),
            (64, 1.0, 1.0),
            (60, 2.0, 0.5),
            (59, 2.5, 0.5),
            (57, 3.0, 1.5),
            (59, 4.5, 1.5),
        ]);
        let got = hands(&n);
        assert_eq!(&got[..lh], vec![L; lh], "the accompaniment");
        assert_eq!(&got[lh..], [R; 6], "the tune");
    }

    #[test]
    fn the_notes_may_come_in_any_order() {
        let got = hands(&[(72, 0.0, 1.0), (36, 0.0, 1.0)]);
        assert_eq!(got, [R, L]);
    }
}
