//! Moved out of crates/bios-ui/src/feature_card.rs with the sign-up sheet, its only user
//! (extras/ui/bios-ui/signup.rs imports it as `crate::feature_card::input_frame`).

/// `.panel-input`: a hairline box at `--radius-sm`, 2px of ink round it while it has the keys.
pub(crate) fn input_frame(painter: &egui::Painter, rect: Rect, focused: bool) {
    let r = CornerRadius::same(theme::TOKENS.radius.sm as u8);
    if focused {
        painter.rect_stroke(rect, r, Stroke::new(2.0, theme::TOKENS.color.accent), StrokeKind::Middle);
    } else {
        painter.rect_stroke(rect, r, Stroke::new(1.0, theme::TOKENS.color.hairline), StrokeKind::Inside);
    }
}
