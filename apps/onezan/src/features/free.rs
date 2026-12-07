//! Free play: what is played is written down as it comes (see `free_play`), rising from the
//! keys or as quarters on the staff, at its own tempo. Nothing is judged or counted as practice.

use serde::{Deserialize, Serialize};

use super::practice;
use super::{Cx, Feature, Press, View};
use crate::i18n::tr;
use crate::waterfall;
use onezan_music::free_play::Take;

#[derive(Default)]
pub struct FreePlay {
    take: Take,
    view: View,
    bpm: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    bpm: u32,
    view: View,
}

impl Feature for FreePlay {
    fn id(&self) -> &'static str {
        "free"
    }

    fn name(&self) -> String {
        tr!("free-name")
    }

    fn hint(&self) -> String {
        tr!("free-hint")
    }

    fn load(&mut self, saved: Option<&serde_json::Value>, old: &crate::settings::Settings) {
        let s: Saved = super::section(saved, || Saved {
            bpm: old.metronome.bpm.unwrap_or(super::DEFAULT_BPM),
            view: if old.staff { View::Staff } else { View::Falling },
        });
        self.bpm = super::saved_bpm(s.bpm);
        self.view = s.view;
    }

    fn save(&self) -> serde_json::Value {
        super::to_section(&Saved {
            bpm: self.bpm,
            view: self.view,
        })
    }

    /// Each time with nothing written.
    fn enter(&mut self, _cx: &mut Cx<'_>) {
        self.take = Take::default();
    }

    fn tick(&mut self, cx: &mut Cx<'_>, presses: &[Press]) {
        self.take.advance(cx.time, cx.bpm);
        for p in presses {
            self.take.press(p.key, p.ago, cx.bpm);
        }
        let held = &cx.held;
        self.take.release_up(|k| held.contains(&k));
        cx.ctx.request_repaint();
    }

    fn controls(&mut self, ui: &mut egui::Ui, _cx: &mut Cx<'_>) {
        if ui
            .add_enabled(!self.take.is_empty(), egui::Button::new(tr!("free-clear")))
            .on_hover_text(tr!("free-clear-hint"))
            .clicked()
        {
            self.take = Take::default();
        }
        ui.label(egui::RichText::new(tr!("free-nothing-judged")).weak());
    }

    fn draw(&self, painter: &egui::Painter, area: egui::Rect, spans: &[(u8, f32, f32)], cx: &Cx<'_>) {
        let take = &self.take;
        match self.view {
            View::Staff => {
                // No key: C major's, accidentals as played.
                practice::page(painter, area, &take.staff(), None, 0, take.next_slot(), 0.0);
            }
            View::Falling => {
                waterfall::draw(
                    painter,
                    area,
                    spans,
                    &take.rising(),
                    None,
                    take.beat(),
                    cx.bpm,
                    cx.time,
                    true,
                );
            }
        }
        if take.is_empty() {
            let text = match self.view {
                View::Staff => tr!("free-play-staff"),
                View::Falling => tr!("free-play-falling"),
            };
            practice::say(painter, area, self.view, &text);
        }
    }

    fn view(&mut self) -> Option<&mut View> {
        Some(&mut self.view)
    }

    fn tempo(&mut self) -> Option<&mut u32> {
        Some(&mut self.bpm)
    }
}
