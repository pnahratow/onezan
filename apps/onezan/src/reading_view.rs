//! The sight-reading progress window's contents: where the player is, how each note stands
//! against the rules that decide what comes next, the way through the lessons, and the days
//! read ([`onezan_music::reading::Report`]).

use crate::i18n::{dec, tr};
use crate::names;
use egui::{Color32, RichText, Ui};
use onezan_music::notation::Clef;
use onezan_music::reading::{
    Adds, BEAT_CLEAN, BOX_MINUTES, CURRENT_SHARE, Day, Item, ItemRow, LAYERS, Layer, PAUSE_SECS, RECENT, Report,
    SECURE_MIN, SECURE_RIGHT, SECURE_SECS,
};

/// The theme's colours ([`crate::palette`]): a rule met, short of, and the bars.
fn good(ui: &Ui) -> Color32 {
    crate::palette::of(ui.visuals().dark_mode).good
}

fn short(ui: &Ui) -> Color32 {
    crate::palette::of(ui.visuals().dark_mode).fair
}

fn accent(ui: &Ui) -> Color32 {
    crate::palette::of(ui.visuals().dark_mode).cursor
}

/// A share as a percentage, "87.5" (one decimal, the language's way).
fn percent(share: f64) -> String {
    dec(share * 100.0, 1)
}

/// The window's contents, at `now_ms`. With `dev` (see `settings::developer`) each lesson
/// reached can be reset: returns the one (an index into the lessons) whose reset was clicked.
pub fn show(ui: &mut Ui, report: &Report, days: &[Day], now_ms: i64, dev: bool) -> Option<usize> {
    let mut reset = None;
    ui.vertical(|ui| {
        summary(ui, report);
        ui.add_space(8.0);
        next_step(ui, report);
        ui.add_space(8.0);
        ui.label(RichText::new(tr!("rv-grid-title")).strong())
            .on_hover_text(tr!("rv-grid-title-hint"));
        layer_grid(ui, report);
        ui.add_space(8.0);
        let (step, earlier): (Vec<&ItemRow>, Vec<&ItemRow>) = report.items.iter().partition(|i| i.in_step);
        ui.label(RichText::new(tr!("rv-waits-for")).strong());
        notes(ui, "step", &step);
        if !earlier.is_empty() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(RichText::new(tr!("rv-everything-else")).strong())
                .id_salt("everything else")
                .default_open(false)
                .show(ui, |ui| {
                    let share = format!("{:.0}", (1.0 - CURRENT_SHARE) * 100.0);
                    ui.label(RichText::new(tr!("rv-review-share", share = share)).weak());
                    notes(ui, "earlier", &earlier);
                });
        }
        ui.add_space(8.0);
        egui::CollapsingHeader::new(RichText::new(tr!("rv-way")).strong())
            .id_salt("way")
            .default_open(true)
            .show(ui, |ui| reset = path(ui, report, now_ms, dev));
        egui::CollapsingHeader::new(RichText::new(tr!("rv-by-day")).strong())
            .id_salt("by day")
            .default_open(true)
            .show(ui, |ui| by_day(ui, days));
        egui::CollapsingHeader::new(RichText::new(tr!("rv-how")).strong())
            .id_salt("how")
            .default_open(false)
            .show(ui, rules);
    });
    reset
}

fn summary(ui: &mut Ui, r: &Report) {
    let lesson = r
        .steps
        .get(r.level)
        .map_or_else(String::new, |s| names::lesson_at(s.lesson));
    ui.label(
        RichText::new(tr!(
            "rv-step-of",
            n = r.level.saturating_add(1),
            all = r.steps.len(),
            lesson = lesson
        ))
        .size(17.0)
        .strong(),
    );
    ui.label(
        RichText::new(tr!(
            "rv-read-counts",
            total = r.total_notes,
            today = r.today_notes,
            phrases = r.phrases
        ))
        .weak(),
    );
}

/// Notes in a row, by name: "C4, D4, E4".
fn item_list(items: &[Item]) -> String {
    items.iter().map(|&i| names::item(i)).collect::<Vec<_>>().join(", ")
}

/// What a step brings in: "C4, D4, E4 in steps", "F4", "skips (3rds)".
fn adds(a: &Adds) -> String {
    match a {
        Adds::Start { notes, moves } => tr!("rv-adds-start", notes = item_list(notes), moves = names::moves(*moves)),
        Adds::Notes(notes) => item_list(notes),
        Adds::Moves(m) => names::moves(*m),
        Adds::Beat => tr!("rv-adds-beat"),
    }
}

/// What comes next, and which notes it waits for, with the rule each one is short of.
fn next_step(ui: &mut Ui, r: &Report) {
    let Some(next) = r.steps.get(r.level.saturating_add(1)) else {
        ui.label(tr!("rv-last-step"));
        return;
    };
    let what = if r.steps.get(r.level).is_some_and(|s| s.lesson != next.lesson) {
        format!("{}: {}", names::lesson_at(next.lesson), adds(&next.adds))
    } else {
        adds(&next.adds)
    };
    ui.label(RichText::new(tr!("rv-next", what = what)).strong());
    if let Some(b) = r.beat {
        ui.label(tr!(
            "rv-beat-now",
            bpm = b.bpm(),
            clean = format!("{:.0}", BEAT_CLEAN * 100.0),
            goal = b.goal_bpm(),
            good = b.clean,
            missed = b.missed
        ));
        return;
    }
    let waiting: Vec<&ItemRow> = r.items.iter().filter(|i| i.in_step && !i.secure).collect();
    if waiting.is_empty() {
        ui.label(tr!("rv-after-next-phrase"));
        return;
    }
    ui.label(tr!("rv-comes-in-when"));
    for i in waiting {
        ui.horizontal_wrapped(|ui| {
            let name = format!("  {} {}", names::item(i.item), names::layer_after(i.layer));
            ui.label(RichText::new(name).strong());
            ui.label(RichText::new(short_of(i).join(", ")).color(short(ui)));
        });
    }
}

/// Every note against every layer read: a bar each (green when secure), the cells the step is
/// passed on marked. Shows at a glance which notes are known and which only followed.
fn layer_grid(ui: &mut Ui, r: &Report) {
    let used: Vec<Layer> = LAYERS
        .into_iter()
        .filter(|l| r.items.iter().any(|i| i.layer == *l))
        .collect();
    // The notes in the order they first appear (the step's first), each once per clef.
    let mut notes: Vec<(&str, Item, Clef)> = Vec::new();
    for i in &r.items {
        if !notes.iter().any(|n| n.0 == i.name && n.2 == i.clef) {
            notes.push((i.name.as_str(), i.item, i.clef));
        }
    }
    egui::Grid::new("layers").spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label(RichText::new(tr!("rv-col-after")).weak())
            .on_hover_text(tr!("rv-col-after-hint"));
        for l in &used {
            ui.label(RichText::new(names::layer(*l)).weak())
                .on_hover_text(names::layer_after(*l));
        }
        ui.end_row();
        for (name, item, clef) in notes {
            ui.label(RichText::new(names::item(item)).strong());
            for l in &used {
                match r
                    .items
                    .iter()
                    .find(|i| i.name == name && i.clef == clef && i.layer == *l)
                {
                    Some(i) => {
                        let colour = if i.secure { good(ui) } else { accent(ui) };
                        let cell = bar(ui, i.strength, colour);
                        if i.in_step {
                            ui.painter().rect_stroke(
                                cell.rect.expand(2.0),
                                3.0,
                                egui::Stroke::new(1.0, accent(ui)),
                                egui::StrokeKind::Outside,
                            );
                        }
                        let note = format!("{} {}", names::item(i.item), names::layer_after(i.layer));
                        cell.on_hover_text(if i.in_step {
                            tr!("rv-cell-waited", note = note, tries = i.tries)
                        } else {
                            tr!("rv-cell", note = note, tries = i.tries)
                        });
                    }
                    None => {
                        ui.label(RichText::new("–").weak());
                    }
                }
            }
            ui.end_row();
        }
    });
}

/// The rules a note is short of, as the player would say them.
fn short_of(i: &ItemRow) -> Vec<String> {
    let mut out = Vec::new();
    if i.counted < SECURE_MIN {
        out.push(tr!("rv-short-tries", n = i.counted, min = SECURE_MIN));
    }
    if let Some(right) = i.right.filter(|r| *r < SECURE_RIGHT) {
        out.push(tr!(
            "rv-short-right",
            right = format!("{:.0}", right * 100.0),
            need = percent(SECURE_RIGHT)
        ));
    }
    if let Some(s) = i.median_secs.filter(|s| *s > SECURE_SECS) {
        out.push(tr!("rv-short-time", secs = dec(s, 1), need = dec(SECURE_SECS, 1)));
    }
    out
}

/// A table of notes: each rule met (green) or not yet (amber), the strength bar, when it is
/// due for review, and how much the phrases pick it.
fn notes(ui: &mut Ui, id: &str, rows: &[&ItemRow]) {
    let most = rows.iter().map(|i| i.weight).fold(0.0f64, f64::max).max(1e-9);
    egui::Grid::new(id).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
        let head = |ui: &mut Ui, text: String, hover: String| {
            ui.label(RichText::new(text).weak()).on_hover_text(hover);
        };
        head(ui, tr!("rv-col-note"), tr!("rv-col-note-hint"));
        head(ui, tr!("rv-col-after"), tr!("rv-col-after-graded-hint"));
        head(
            ui,
            tr!("rv-col-tries"),
            tr!("rv-col-tries-hint", recent = RECENT, min = SECURE_MIN),
        );
        head(
            ui,
            tr!("rv-col-right"),
            tr!("rv-col-right-hint", need = percent(SECURE_RIGHT)),
        );
        head(
            ui,
            tr!("rv-col-time"),
            tr!("rv-col-time-hint", need = dec(SECURE_SECS, 1)),
        );
        head(ui, tr!("rv-col-strength"), tr!("rv-col-strength-hint"));
        head(ui, tr!("rv-col-review"), tr!("rv-col-review-hint"));
        head(ui, tr!("rv-col-picked"), tr!("rv-col-picked-hint"));
        ui.end_row();
        for i in rows {
            let name = ui.label(RichText::new(names::item(i.item)).strong());
            name.on_hover_text(tr!(
                "rv-note-hover",
                lesson = names::lesson_at(i.lesson),
                clef = clef(i.clef)
            ));
            ui.label(names::layer(i.layer))
                .on_hover_text(names::layer_after(i.layer));
            let tries = format!("{}", i.counted);
            ui.label(met(ui, tries, i.counted >= SECURE_MIN))
                .on_hover_text(tr!("rv-all-told", n = i.tries));
            ui.label(i.right.map_or_else(
                || RichText::new("–").weak(),
                |r| met(ui, format!("{:.0}%", r * 100.0), r >= SECURE_RIGHT),
            ));
            ui.label(i.median_secs.map_or_else(
                || RichText::new("–").weak(),
                |s| met(ui, format!("{} s", dec(s, 1)), s <= SECURE_SECS),
            ));
            bar(ui, i.strength, if i.secure { good(ui) } else { accent(ui) });
            let review = match i.due_in_ms {
                None => RichText::new(tr!("rv-review-new")).weak(),
                Some(ms) if ms <= 0 => RichText::new(tr!("rv-review-due")),
                Some(ms) => RichText::new(tr!("rv-review-in", span = span(ms))).weak(),
            };
            let interval = BOX_MINUTES.get(i.level).copied().unwrap_or(0);
            let after = if interval == 0 {
                tr!("rv-at-once")
            } else {
                span(interval.saturating_mul(60_000))
            };
            ui.label(review).on_hover_text(tr!(
                "rv-box",
                n = i.level,
                of = BOX_MINUTES.len().saturating_sub(1),
                after = after
            ));
            bar(ui, i.weight / most, ui.visuals().weak_text_color())
                .on_hover_text(tr!("rv-weight", weight = dec(i.weight, 1)));
            ui.end_row();
        }
    });
}

/// A clef's name: "treble clef", "Violinschlüssel".
fn clef(c: Clef) -> String {
    match c {
        Clef::Treble => tr!("clef-treble"),
        Clef::Bass => tr!("clef-bass"),
    }
}

/// `text` green when the rule is met, amber when not yet.
fn met(ui: &Ui, text: String, ok: bool) -> RichText {
    RichText::new(text).color(if ok { good(ui) } else { short(ui) })
}

/// A bar filled `share` (0 to 1) of the way.
fn bar(ui: &mut Ui, share: f64, colour: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(60.0, 8.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, crate::palette::of(ui.visuals().dark_mode).track);
    #[expect(clippy::cast_possible_truncation, reason = "0 to 1")]
    #[expect(clippy::as_conversions, reason = "no as-free f64 to f32 conversion")]
    let w = rect.width() * share.clamp(0.0, 1.0) as f32;
    p.rect_filled(
        egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())),
        3.0,
        colour,
    );
    response
}

/// A span of time, roughly: "8 min", "3 h", "2 days".
fn span(ms: i64) -> String {
    let min = ms / 60_000;
    if min < 1 {
        tr!("span-under-minute")
    } else if min < 60 {
        tr!("span-mins", n = min)
    } else if min < 48 * 60 {
        tr!("span-hours", n = min / 60)
    } else {
        tr!("span-days", n = min / (24 * 60))
    }
}

/// When, from now: "today", "yesterday", "5 days ago".
fn ago(ms: i64, now_ms: i64) -> String {
    match now_ms.saturating_sub(ms) / 86_400_000 {
        0 => tr!("ago-today"),
        1 => tr!("ago-yesterday"),
        d => tr!("ago-days", days = d),
    }
}

/// Every lesson with its steps: reached (and when), the current one, and those to come.
fn path(ui: &mut Ui, r: &Report, now_ms: i64, dev: bool) -> Option<usize> {
    let mut reset = None;
    let mut i = 0;
    while let Some(first) = r.steps.get(i) {
        let lesson = first.lesson;
        let end = r
            .steps
            .iter()
            .skip(i)
            .position(|s| s.lesson != lesson)
            .map_or(r.steps.len(), |n| i.saturating_add(n));
        let reached = i <= r.level;
        ui.horizontal_wrapped(|ui| {
            let name = RichText::new(names::lesson_at(lesson)).strong();
            ui.label(if reached { name } else { name.weak() });
            for (k, step) in r.steps.iter().enumerate().take(end).skip(i) {
                let what = adds(&step.adds);
                let text = match k.cmp(&r.level) {
                    std::cmp::Ordering::Less => RichText::new(format!("✔ {what}")).color(good(ui)),
                    std::cmp::Ordering::Equal => RichText::new(format!("▶ {what}")).color(accent(ui)).strong(),
                    std::cmp::Ordering::Greater => RichText::new(what).weak(),
                };
                let label = ui.label(text);
                if let Some(ms) = step.reached_ms {
                    label.on_hover_text(tr!("rv-reached", when = ago(ms, now_ms)));
                }
            }
            if dev && reached && reset_menu(ui) {
                reset = Some(lesson);
            }
        });
        i = end;
    }
    reset
}

/// For developers only, so in English and not translated: a menu, so that one click too many
/// resets nothing. True when the reset was clicked.
fn reset_menu(ui: &mut Ui) -> bool {
    ui.menu_button("Reset…", |ui| {
        ui.button("Back to the start of this lesson")
            .on_hover_text(
                "Everything read since it began, later lessons and reviews too, is taken out of \
                 the history (kept in the table readings_reset).",
            )
            .clicked()
    })
    .inner
    .unwrap_or(false)
}

/// A row a day, newest first.
fn by_day(ui: &mut Ui, days: &[Day]) {
    if days.is_empty() {
        ui.label(RichText::new(tr!("rv-nothing-read")).weak());
        return;
    }
    egui::Grid::new("days")
        .striped(true)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for h in [
                tr!("rv-day"),
                tr!("rv-day-waiting"),
                tr!("rv-day-right"),
                tr!("rv-day-time"),
                tr!("rv-day-along"),
                tr!("rv-day-on-time"),
            ] {
                ui.label(RichText::new(h).weak());
            }
            ui.end_row();
            let share = |a: u32, b: u32| {
                if b == 0 {
                    "–".to_owned()
                } else {
                    format!("{:.0}%", f64::from(a) * 100.0 / f64::from(b))
                }
            };
            for d in days.iter().take(30) {
                ui.label(&d.date);
                ui.label(d.waiting.to_string());
                ui.label(share(d.right, d.waiting));
                ui.label(
                    d.median_secs
                        .map_or_else(|| "–".to_owned(), |s| format!("{} s", dec(s, 1))),
                );
                ui.label(d.paced.to_string());
                ui.label(share(d.on_time, d.paced));
                ui.end_row();
            }
        });
}

/// The rules, in words, with the numbers the code uses.
fn rules(ui: &mut Ui) {
    let boxes: Vec<String> = BOX_MINUTES
        .iter()
        .skip(1)
        .map(|m| span(m.saturating_mul(60_000)))
        .collect();
    for line in [
        tr!(
            "rv-rule-secure",
            recent = RECENT,
            min = SECURE_MIN,
            right = percent(SECURE_RIGHT),
            secs = dec(SECURE_SECS, 1)
        ),
        tr!("rv-rule-next"),
        tr!("rv-rule-layers"),
        tr!("rv-rule-pause", secs = format!("{PAUSE_SECS:.0}")),
        tr!("rv-rule-review-share", share = format!("{:.0}", CURRENT_SHARE * 100.0)),
        tr!("rv-rule-picking"),
        tr!("rv-rule-boxes", boxes = boxes.join(", ")),
        tr!("rv-rule-away"),
    ] {
        ui.label(format!("• {line}"));
    }
}
