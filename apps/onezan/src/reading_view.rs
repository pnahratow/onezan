//! The sight-reading progress window's contents: where the player is, how each note stands
//! against the rules that decide what comes next, the way through the lessons, and the days
//! read ([`onezan_music::reading::Report`]).

use egui::{Color32, RichText, Ui};
use onezan_music::reading::{
    BEAT_CLEAN, BOX_MINUTES, CURRENT_SHARE, Day, ItemRow, LAYERS, Layer, PAUSE_SECS, RECENT, Report, SECURE_MIN,
    SECURE_RIGHT, SECURE_SECS,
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

/// The window's contents, at `now_ms`.
pub fn show(ui: &mut Ui, report: &Report, days: &[Day], now_ms: i64) {
    ui.vertical(|ui| {
        summary(ui, report);
        ui.add_space(8.0);
        next_step(ui, report);
        ui.add_space(8.0);
        ui.label(RichText::new("Each note, by how it was come to").strong())
            .on_hover_text(
                "A note right after a step may be the direction followed; after a skip or as a line's first note it \
             has to be known. Framed: what this step waits for.",
            );
        layer_grid(ui, report);
        ui.add_space(8.0);
        let (step, earlier): (Vec<&ItemRow>, Vec<&ItemRow>) = report.items.iter().partition(|i| i.in_step);
        ui.label(RichText::new("What this step waits for").strong());
        notes(ui, "step", &step);
        if !earlier.is_empty() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(RichText::new("Everything else read").strong())
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Earlier lessons are reviewed in about {:.0}% of phrases, the one most in need first.",
                            (1.0 - CURRENT_SHARE) * 100.0
                        ))
                        .weak(),
                    );
                    notes(ui, "earlier", &earlier);
                });
        }
        ui.add_space(8.0);
        egui::CollapsingHeader::new(RichText::new("The way through the lessons").strong())
            .default_open(true)
            .show(ui, |ui| path(ui, report, now_ms));
        egui::CollapsingHeader::new(RichText::new("By day").strong())
            .default_open(true)
            .show(ui, |ui| by_day(ui, days));
        egui::CollapsingHeader::new(RichText::new("How onezan decides").strong())
            .default_open(false)
            .show(ui, rules);
    });
}

fn summary(ui: &mut Ui, r: &Report) {
    let step = r.steps.get(r.level);
    ui.label(
        RichText::new(format!(
            "Step {} of {}: {}",
            r.level.saturating_add(1),
            r.steps.len(),
            step.map_or("", |s| s.lesson)
        ))
        .size(17.0)
        .strong(),
    );
    ui.label(
        RichText::new(format!(
            "{} notes read, {} today, in {} phrases",
            r.total_notes, r.today_notes, r.phrases
        ))
        .weak(),
    );
}

/// What comes next, and which notes it waits for, with the rule each one is short of.
fn next_step(ui: &mut Ui, r: &Report) {
    let Some(next) = r.steps.get(r.level.saturating_add(1)) else {
        ui.label("The last step: every lesson is in. The notes keep coming back for review.");
        return;
    };
    let what = if r.steps.get(r.level).is_some_and(|s| s.lesson != next.lesson) {
        format!("{}: {}", next.lesson, next.adds)
    } else {
        next.adds.clone()
    };
    ui.label(RichText::new(format!("Next: {what}")).strong());
    if let Some(b) = r.beat {
        ui.label(format!(
            "On the beat now, at {} a minute. Two good lines in a row ({:.0}% on time or better) make the click \
             faster, two missed ones slower; two good lines at {} finish the lesson. Lines played waiting do \
             not count here. Now: {} good, {} missed in a row.",
            b.bpm(),
            BEAT_CLEAN * 100.0,
            b.goal_bpm(),
            b.clean,
            b.missed
        ));
        return;
    }
    let waiting: Vec<&ItemRow> = r.items.iter().filter(|i| i.in_step && !i.secure).collect();
    if waiting.is_empty() {
        ui.label("Comes in after the next phrase.");
        return;
    }
    ui.label(
        "It comes in once every note of this step is secure the way the step reads it: after a step, a 3rd, \
         ... (a note known after steps can still be a guess after skips). Still to go:",
    );
    for i in waiting {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("  {} {}", i.name, i.layer.after())).strong());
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
    let mut notes: Vec<(&str, onezan_music::notation::Clef)> = Vec::new();
    for i in &r.items {
        if !notes.contains(&(i.name.as_str(), i.clef)) {
            notes.push((i.name.as_str(), i.clef));
        }
    }
    egui::Grid::new("layers").spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label(RichText::new("After").weak())
            .on_hover_text("How the note was come to: the move into it, or as a line's first note");
        for l in &used {
            ui.label(RichText::new(l.name()).weak()).on_hover_text(l.after());
        }
        ui.end_row();
        for (name, clef) in notes {
            ui.label(RichText::new(name).strong());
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
                        cell.on_hover_text(format!(
                            "{} {}: {} tries{}",
                            i.name,
                            i.layer.after(),
                            i.tries,
                            if i.in_step { " (the step waits for this)" } else { "" }
                        ));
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
        out.push(format!("{} of {SECURE_MIN} tries", i.counted));
    }
    if let Some(right) = i.right.filter(|r| *r < SECURE_RIGHT) {
        out.push(format!(
            "{:.0}% right first time, needs {:.0}%",
            right * 100.0,
            SECURE_RIGHT * 100.0
        ));
    }
    if let Some(s) = i.median_secs.filter(|s| *s > SECURE_SECS) {
        out.push(format!("{s:.1} s a note, needs {SECURE_SECS:.1} s or less"));
    }
    out
}

/// A table of notes: each rule met (green) or not yet (amber), the strength bar, when it is
/// due for review, and how much the phrases pick it.
fn notes(ui: &mut Ui, id: &str, rows: &[&ItemRow]) {
    let most = rows.iter().map(|i| i.weight).fold(0.0f64, f64::max).max(1e-9);
    egui::Grid::new(id).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
        let head = |ui: &mut Ui, text: &str, hover: String| {
            ui.label(RichText::new(text).weak()).on_hover_text(hover);
        };
        head(ui, "Note", "The note, on its staff".to_owned());
        head(
            ui,
            "After",
            "How it was come to: the move into it, or as a line's first note. Each is graded apart".to_owned(),
        );
        head(
            ui,
            "Tries",
            format!("Counted: the last {RECENT} at most; secure needs at least {SECURE_MIN}"),
        );
        head(
            ui,
            "Right",
            format!(
                "First key right (waiting) or on time (playing along); secure needs {:.0}%",
                SECURE_RIGHT * 100.0
            ),
        );
        head(
            ui,
            "Time",
            format!("Median time to the first key, waiting; secure needs {SECURE_SECS:.1} s or less"),
        );
        head(
            ui,
            "Strength",
            "Right × speed × tries so far; green when secure".to_owned(),
        );
        head(
            ui,
            "Review",
            "Spaced repetition: when it is due again; a good answer once due moves it up a box, a wrong or slow one down two"
                .to_owned(),
        );
        head(
            ui,
            "Picked",
            "How often phrases pick it against the others: weak, barely tried and due notes more".to_owned(),
        );
        ui.end_row();
        for i in rows {
            let name = ui.label(RichText::new(&i.name).strong());
            name.on_hover_text(format!("{} ({:?} clef)", i.lesson, i.clef));
            ui.label(i.layer.name()).on_hover_text(i.layer.after());
            let tries = format!("{}", i.counted);
            ui.label(met(ui, tries, i.counted >= SECURE_MIN))
                .on_hover_text(format!("{} all told", i.tries));
            ui.label(i.right.map_or_else(
                || RichText::new("–").weak(),
                |r| met(ui, format!("{:.0}%", r * 100.0), r >= SECURE_RIGHT),
            ));
            ui.label(i.median_secs.map_or_else(
                || RichText::new("–").weak(),
                |s| met(ui, format!("{s:.1} s"), s <= SECURE_SECS),
            ));
            bar(ui, i.strength, if i.secure { good(ui) } else { accent(ui) });
            let review = match i.due_in_ms {
                None => RichText::new("new").weak(),
                Some(ms) if ms <= 0 => RichText::new("due"),
                Some(ms) => RichText::new(format!("in {}", span(ms))).weak(),
            };
            let interval = BOX_MINUTES.get(i.level).copied().unwrap_or(0);
            ui.label(review).on_hover_text(format!(
                "Box {} of {}: {} after a good answer",
                i.level,
                BOX_MINUTES.len().saturating_sub(1),
                if interval == 0 {
                    "at once".to_owned()
                } else {
                    span(interval.saturating_mul(60_000))
                }
            ));
            bar(ui, i.weight / most, ui.visuals().weak_text_color()).on_hover_text(format!("Weight {:.1}", i.weight));
            ui.end_row();
        }
    });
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
        "under a minute".to_owned()
    } else if min < 60 {
        format!("{min} min")
    } else if min < 48 * 60 {
        format!("{} h", min / 60)
    } else {
        format!("{} days", min / (24 * 60))
    }
}

/// When, from now: "today", "yesterday", "5 days ago".
fn ago(ms: i64, now_ms: i64) -> String {
    match now_ms.saturating_sub(ms) / 86_400_000 {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        d => format!("{d} days ago"),
    }
}

/// Every lesson with its steps: reached (and when), the current one, and those to come.
fn path(ui: &mut Ui, r: &Report, now_ms: i64) {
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
            let name = RichText::new(lesson).strong();
            ui.label(if reached { name } else { name.weak() });
            for (k, step) in r.steps.iter().enumerate().take(end).skip(i) {
                let text = match k.cmp(&r.level) {
                    std::cmp::Ordering::Less => RichText::new(format!("✔ {}", step.adds)).color(good(ui)),
                    std::cmp::Ordering::Equal => RichText::new(format!("▶ {}", step.adds)).color(accent(ui)).strong(),
                    std::cmp::Ordering::Greater => RichText::new(&step.adds).weak(),
                };
                let label = ui.label(text);
                if let Some(ms) = step.reached_ms {
                    label.on_hover_text(format!("Reached {}", ago(ms, now_ms)));
                }
            }
        });
        i = end;
    }
}

/// A row a day, newest first.
fn by_day(ui: &mut Ui, days: &[Day]) {
    if days.is_empty() {
        ui.label(RichText::new("Nothing read yet").weak());
        return;
    }
    egui::Grid::new("days")
        .striped(true)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for h in ["Day", "Waiting", "Right", "Time", "Along", "On time"] {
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
                ui.label(d.median_secs.map_or_else(|| "–".to_owned(), |s| format!("{s:.1} s")));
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
        format!(
            "A note is secure when, over its last {RECENT} tries (at least {SECURE_MIN}), the first key was right \
             {:.0}% of the time and the median time to it was {SECURE_SECS:.1} s or less. Played along, on time \
             counts as right and fast enough.",
            SECURE_RIGHT * 100.0
        ),
        "The next note (or lesson, or larger move) comes in once every note of the step is secure, one at \
         a time, in the order the method books use."
            .to_owned(),
        "Each note is graded apart by how it was come to: after a step (or the same note), a 3rd, a 4th, a 5th, \
         a 6th or more, or as a line's first note. Right after a step can be the direction followed; a larger \
         move asks which note it is. A step is passed when every note is secure on the layer it teaches: after \
         a step at first, after a 3rd once skips come in, after a 5th (or as far as the position allows) at \
         5ths. Phrases bring a note weak on a layer more often that way."
            .to_owned(),
        format!(
            "Waiting, a note that took over {PAUSE_SECS:.0} s was a pause: it counts as right or wrong, its time \
             does not."
        ),
        format!(
            "About {:.0}% of phrases come from the current step, the rest review an earlier lesson, the one \
             most in need.",
            CURRENT_SHARE * 100.0
        ),
        "Within a phrase, notes are picked in proportion to how much they need practice: weak (wrong, slow \
         or barely tried) and due for review come up more, the weakest about seven times as often as a secure \
         one. A note just come in appears at least twice."
            .to_owned(),
        format!(
            "Review boxes: {}. A good answer once a note is due moves it up a box (more in the same sitting do not); a wrong or slow one drops it two.",
            boxes.join(", ")
        ),
        "A line played along with no key struck is not counted (you were away, not wrong).".to_owned(),
    ] {
        ui.label(format!("• {line}"));
    }
}
