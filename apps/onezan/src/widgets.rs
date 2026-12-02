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

/// A button that stays pressed while `on` (egui's `toggle_value` has no frame until hovered,
/// so it does not look like a button).
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let r = ui.add(egui::Button::new(text).selected(*on));
    if r.clicked() {
        *on = !*on;
    }
    r
}

/// A star to click: filled for a favorite. Returns whether it was clicked.
pub fn star(ui: &mut egui::Ui, is_fav: bool) -> bool {
    let (text, tip) = if is_fav {
        (
            egui::RichText::new("★").color(crate::palette::of(ui.visuals().dark_mode).star),
            "Remove from favorites",
        )
    } else {
        (egui::RichText::new("☆").weak(), "Add to favorites")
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
