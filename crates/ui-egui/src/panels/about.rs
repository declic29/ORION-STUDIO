use super::{SoundApp, bold, vec2};

/// The name and version of the app. The licences it is under come with it as files (LICENSE-MIT, LICENSE-APACHE, NOTICE).
pub(super) fn about(app: &mut SoundApp, ctx: &egui::Context) {
    let mut open = app.ui.show_about;
    if !open {
        return;
    }
    let shown = crate::window_style::window(crate::localization::text("About Orion-Studio"))
        .id(egui::Id::unique("About Orion-Studio"))
        .open(&mut open)
        .default_size(vec2(360.0, 120.0))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                let (r, resp) = ui.allocate_exact_size(vec2(200.0 * 760.0 / 802.0, 200.0), egui::Sense::hover());
                let logo = include_bytes!("../../../../assets/app-icon/orion-studio-logo.png");
                crate::dashboard::paint_picture(ui.painter(), "full logo", logo, r, egui::Color32::WHITE);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Orion-Studio"));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(crate::localized_format!("Version {}", crate::build_version())).font(bold(13.0)));
                ui.add_space(4.0);
            });
            #[cfg(not(target_arch = "wasm32"))]
            crate::app_update::section(app, ui);
        });
    super::escape::window(ctx, &shown, &mut open);
    app.ui.show_about = open;
}
