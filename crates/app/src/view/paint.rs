use super::strokes::{color_of, lighten};
use super::{Drag, Tool, View};
use crate::theme::{Colors, colors};
use gpui::{App, Bounds, Context, Corners, Window, fill, outline, point, px, size};
use vibeview_core::model::Nib;

pub const NIGHT: gpui::Rgba = gpui::Rgba { r: 0.106, g: 0.114, b: 0.125, a: 1. };

impl View {
    pub(super) fn paint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = colors(cx);
        window.paint_quad(fill(self.area, c.desk));
        if !self.is_ready() {
            return;
        }
        for page in self.seen() {
            self.paint_page(page, &c, window);
        }
        self.paint_picked(&c, window);
        self.paint_rail(&c, window);
        self.paint_mark(&c, window, cx);
    }

    fn paint_page(&mut self, page: usize, c: &Colors, window: &mut Window) {
        let scale = window.scale_factor();
        let sheet = self.place(page, scale);
        window.paint_quad(fill(sheet, if self.night { NIGHT.into() } else { gpui::white() }));
        window.with_content_mask(Some(gpui::ContentMask { bounds: sheet.intersect(&self.area) }), |window| {
            window.paint_layer(|window| {
                self.paint_fields(page, c, window);
                self.paint_strokes(page, Nib::Marker, window);
                self.paint_drag(page, Nib::Marker, c, window);
                self.paint_found(page, c, window);
                self.paint_chosen(page, c, window);
            });
            window.paint_layer(|window| {
                let tiles: Vec<_> = self.tiles(page, scale).into_iter().map(|(wish, place)| (self.tile_image(&wish), place)).collect();
                if tiles.is_empty() || tiles.iter().any(|(image, _)| image.is_none()) {
                    if let Some(image) = self.sheet_image(page, scale) {
                        let _ = window.paint_image(sheet, sheet, Corners::default(), image, 0, false);
                    }
                    return;
                }
                for (image, place) in tiles {
                    if let Some(image) = image {
                        let _ = window.paint_image(place, place, Corners::default(), image, 0, false);
                    }
                }
            });
            window.paint_layer(|window| {
                self.paint_strokes(page, Nib::Pen, window);
                self.paint_drag(page, Nib::Pen, c, window);
                self.paint_veils(page, c, window);
                self.paint_held(page, window);
            });
        });
        window.paint_quad(outline(sheet, c.edge, gpui::BorderStyle::Solid));
    }

    fn paint_held(&mut self, page: usize, window: &mut Window) {
        let (under, spot) = self.leaf(self.mouse);
        if under == page && self.inside && self.drag.is_none() && !self.on_bar(self.mouse) {
            let strokes = self.held_strokes(page, spot).unwrap_or_default();
            strokes.iter().for_each(|stroke| self.paint_stroke(page, stroke, 0.6, window));
        }
    }

    fn paint_drag(&mut self, page: usize, nib: Nib, c: &Colors, window: &mut Window) {
        let drag = self.drag.take();
        match &drag {
            Some(Drag::Draw(draw)) if draw.page == page && draw.stroke.tool == nib => self.paint_stroke(page, &draw.stroke, 1., window),
            Some(Drag::Lasso(at, spots)) if *at == page && nib == Nib::Pen => self.paint_line(page, spots, c.main.into(), window),
            Some(Drag::Change(change)) if change.page == page => {
                change.strokes.iter().filter(|stroke| stroke.tool == nib).for_each(|stroke| self.paint_stroke(page, stroke, 1., window));
            }
            _ => {}
        }
        self.drag = drag;
    }

    fn paint_rail(&self, c: &Colors, window: &mut Window) {
        let Some(rail) = self.rail() else { return };
        let on = matches!(self.drag, Some(Drag::Bar(_))) || self.inside && self.on_bar(self.mouse);
        let area = if on { Bounds::new(rail.origin - point(px(1.), px(0.)), rail.size + size(px(2.), px(0.))) } else { rail };
        window.paint_quad(fill(area, gpui::Hsla::from(c.low).opacity(if on { 0.8 } else { 0.42 })).corner_radii(px(4.)));
    }

    fn paint_mark(&self, c: &Colors, window: &mut Window, cx: &App) {
        let rubbing = matches!(self.drag, Some(Drag::Rub { .. }));
        if !(self.inside && self.has_mark() && !self.on_bar(self.mouse) || rubbing) {
            return;
        }
        let round = |side: f32| Bounds::centered_at(self.mouse, size(px(side), px(side)));
        if self.tool == Tool::Rub || rubbing {
            let side = self.rub_reach() * 2. * self.zoom;
            window.paint_quad(fill(round(side), gpui::white().opacity(0.4)).corner_radii(px(side / 2.)));
            return window.paint_quad(outline(round(side), gpui::rgb(0x5c5c5c), gpui::BorderStyle::Solid).corner_radii(px(side / 2.)));
        }
        let saved = &self.shelf.read(cx).saved;
        let Some(quill) = saved.quills.get(saved.quill).filter(|_| self.tool == Tool::Pen) else {
            let side = 5.;
            return window.paint_quad(fill(round(side), c.main).corner_radii(px(side / 2.)));
        };
        let side = (quill.width * self.zoom).max(5.);
        let color = color_of(&quill.color);
        let color = if self.night && quill.nib == Nib::Pen { lighten(color) } else { color };
        let color = color.opacity(if quill.nib == Nib::Marker { 0.45 } else { 1. });
        window.paint_quad(fill(round(side + 2.), gpui::white()).corner_radii(px(side / 2. + 1.)));
        window.paint_quad(fill(round(side), color).corner_radii(px(side / 2.)));
    }
}
