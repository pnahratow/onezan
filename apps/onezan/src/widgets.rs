//! Small pieces of the interface the shell and the features share.

use std::sync::{Arc, OnceLock};

/// A window of the app: its title, the app's id (the X11 class, which desktops match to
/// `onezan.desktop`) and the icon. The icon is 128 px: a 256 px one does not fit in one X11
/// request, and the window would have none.
pub fn window(title: &str) -> egui::ViewportBuilder {
    static ICON: OnceLock<Option<Arc<egui::IconData>>> = OnceLock::new();
    let icon = ICON.get_or_init(|| {
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon/onezan-128.png"))
            .map_err(|e| log::warn!("the window icon does not load: {e}"))
            .ok()
            .map(Arc::new)
    });
    let builder = egui::ViewportBuilder::default().with_title(title).with_app_id("onezan");
    match icon {
        Some(icon) => builder.with_icon(Arc::clone(icon)),
        None => builder,
    }
}

/// An on/off switch: the one look for every on/off control in onezan (no checkboxes, not
/// egui's frameless `toggle_value`). A button, filled in a strong colour while on, so its
/// state reads at a glance. Flips `on` when clicked. Not for a button that opens a window
/// ([`window_button`]).
pub fn toggle<'a>(ui: &mut egui::Ui, on: &mut bool, content: impl egui::IntoAtoms<'a>) -> egui::Response {
    let (layout, _) = switch(ui, *on, content);
    let mut r = layout.response;
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r
}

/// A [`toggle`] showing `on`, kept elsewhere: the caller switches it when clicked. Returns the
/// layout, for content drawn into an [`egui::Atom::custom`], and the colour to draw it in.
pub fn switch<'a>(
    ui: &mut egui::Ui,
    on: bool,
    content: impl egui::IntoAtoms<'a>,
) -> (egui::AtomLayoutResponse, egui::Color32) {
    let pal = crate::palette::of(ui.visuals().dark_mode);
    ui.scope(|ui| {
        let button = egui::Button::new(content);
        let button = if on {
            ui.visuals_mut().override_text_color = Some(pal.switch_on_text);
            button
                .fill(pal.switch_on)
                .stroke(egui::Stroke::new(1.0, pal.switch_on_edge))
        } else {
            button
        };
        let r = button.atom_ui(ui);
        let ink = if on {
            pal.switch_on_text
        } else {
            ui.style().interact(&r.response).fg_stroke.color
        };
        (r, ink)
    })
    .inner
}

/// A button that opens the window `viewport` (shown while `open`), or brings it to the front
/// when it is open already.
pub fn window_button(
    ui: &mut egui::Ui,
    open: &mut bool,
    viewport: &str,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let r = ui.button(text);
    if r.clicked() {
        if *open {
            ui.ctx()
                .send_viewport_cmd_to(egui::ViewportId::from_hash_of(viewport), egui::ViewportCommand::Focus);
        }
        *open = true;
    }
    r
}

/// A row of controls, all centred on one line. Use it for every row of controls.
pub fn row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let height = button_height(ui);
    let size = egui::vec2(ui.available_size_before_wrap().x, height);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        controls_line_up(ui);
        add(ui)
    })
}

/// Makes every control in `ui` from here on a button's height, so controls side by side line
/// up (a [`row`] does this; a grid of controls or a slider needs it called).
///
/// egui gives a control at least `interact_size.y` of height, and some (a combo box, a
/// slider's number) grow only downwards to reach it. That is shorter than onezan's buttons, so
/// they hang low next to a button, and each makes the row taller for the next.
pub fn controls_line_up(ui: &mut egui::Ui) {
    ui.spacing_mut().interact_size.y = button_height(ui);
}

/// The height of a button with one line of text.
fn button_height(ui: &egui::Ui) -> f32 {
    2.0f32.mul_add(
        ui.spacing().button_padding.y,
        ui.text_style_height(&egui::TextStyle::Button),
    )
}

/// One choice of several, as a single outlined control with the chosen part filled, so the
/// options read as alternatives and not as separate buttons. Each option is its value, label
/// and hover text (empty: none).
///
/// The outline is drawn on the buttons' edge, not around them: the control stays as tall as a
/// button, so a row it is in stays centred (egui places some controls, such as a combo box, at
/// the top of a row, and a taller neighbour would leave them high).
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str, &str)]) {
    let r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for &(option, label, tip) in options {
            let chosen = *value == option;
            let button = egui::Button::new(label).selected(chosen).frame_when_inactive(chosen);
            let r = ui.add(button);
            let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
            if r.clicked() {
                *value = option;
            }
        }
    });
    let visuals = ui.visuals();
    ui.painter().rect_stroke(
        r.response.rect,
        visuals.widgets.inactive.corner_radius,
        visuals.widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
}

/// A star to click: filled for a favorite. Returns whether it was clicked.
pub fn star(ui: &mut egui::Ui, is_fav: bool) -> bool {
    let (text, tip) = if is_fav {
        (
            egui::RichText::new("★").color(crate::palette::of(ui.visuals().dark_mode).star),
            crate::i18n::tr!("favorite-remove"),
        )
    } else {
        (egui::RichText::new("☆").weak(), crate::i18n::tr!("favorite-add"))
    };
    ui.add(egui::Button::new(text).frame(false))
        .on_hover_text(tip)
        .clicked()
}

/// Adds `id` to `favorites`, or removes it if it is there.
pub fn toggle_favorite(favorites: &mut Vec<String>, id: &str) {
    if let Some(i) = favorites.iter().position(|f| f == id) {
        favorites.remove(i);
    } else {
        favorites.push(id.to_owned());
    }
}
