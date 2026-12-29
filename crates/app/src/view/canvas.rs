use super::{Drag, Tool, View};
use crate::pointer::Aim;
use gpui::{
    App, Bounds, ContentMask, CursorStyle, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    LayoutId, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, ScrollEvent, Style, Window, relative,
};
use vibeview_core::doc::Kind;

pub struct Canvas(pub Entity<View>);

impl Element for Canvas {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.0.update(cx, |view, cx| view.arrange(bounds, window, cx));
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.set_cursor_style(self.0.read(cx).cursor(), hitbox);
        let inside = hitbox.is_hovered(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.0.update(cx, |view, cx| {
                view.inside = inside;
                view.paint(window, cx);
            });
        });
        let view = self.0.read(cx);
        let mouse = matches!(view.tool, Tool::Hand | Tool::Text | Tool::Place | Tool::Veil | Tool::Seal | Tool::Spot);
        let (draws, hides) = (view.is_ready() && !mouse && view.sheet.is_none(), view.has_mark());
        crate::pointer::aim(Aim { view: self.0.downgrade(), area: bounds, scale: window.scale_factor(), draws, hides });
        self.listen(hitbox, window);
    }
}

impl Canvas {
    fn listen(&self, hitbox: &Hitbox, window: &mut Window) {
        let (view, area) = (self.0.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                view.update(cx, |view, cx| view.down(event, window, cx));
                cx.stop_propagation();
            }
        });
        let (view, area) = (self.0.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && (view.read(cx).drag.is_some() || area.is_hovered(window)) {
                view.update(cx, |view, cx| view.moved(event, cx));
            } else if view.read(cx).inside && !area.is_hovered(window) {
                view.update(cx, |view, cx| {
                    view.inside = false;
                    cx.notify();
                });
            }
        });
        let view = self.0.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble && view.read(cx).drag.is_some() {
                view.update(cx, |view, cx| view.release(event.position, cx));
            }
        });
        let (view, area) = (self.0.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && area.should_handle_scroll(window) {
                view.update(cx, |view, cx| view.wheel(event, cx));
                cx.stop_propagation();
            }
        });
        let (view, area) = (self.0.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                view.update(cx, |view, cx| view.zoom_to(view.zoom * (1. + event.delta), event.position, cx));
            }
        });
    }
}

impl View {
    pub(super) fn has_mark(&self) -> bool {
        let own =
            matches!(self.tool, Tool::Pen | Tool::Rub) || crate::pointer::near() && matches!(self.tool, Tool::Point | Tool::Lasso | Tool::Form(_));
        own && self.is_ready() && !matches!(self.drag, Some(Drag::Pan { .. } | Drag::Bar(_)))
    }

    fn cursor(&self) -> CursorStyle {
        if !self.is_ready() {
            return CursorStyle::Arrow;
        }
        match (&self.drag, self.tool) {
            (Some(Drag::Pan { .. } | Drag::Change(_)), _) => return CursorStyle::ClosedHand,
            (Some(Drag::Bar(_)), _) => return CursorStyle::Arrow,
            (Some(Drag::Select(_)), _) => return CursorStyle::IBeam,
            _ if self.on_bar(self.mouse) => return CursorStyle::Arrow,
            _ if self.has_mark() => return CursorStyle::Arrow,
            (_, Tool::Hand) => return CursorStyle::OpenHand,
            (_, Tool::Form(_) | Tool::Veil | Tool::Seal | Tool::Spot) => return CursorStyle::Crosshair,
            (_, Tool::Text) => return CursorStyle::IBeam,
            (_, Tool::Place) => return CursorStyle::ClosedHand,
            _ => {}
        }
        match self.corner_at(self.mouse) {
            Some(corner) if corner % 2 == 0 => return CursorStyle::ResizeUpLeftDownRight,
            Some(_) => return CursorStyle::ResizeUpRightDownLeft,
            None => {}
        }
        let (page, spot) = self.leaf(self.mouse);
        if self.holds(page, spot) {
            return CursorStyle::OpenHand;
        }
        if self.tool == Tool::Lasso {
            return CursorStyle::Crosshair;
        }
        if let Some(field) = self.field_at(page, spot).filter(|_| self.tool == Tool::Point) {
            return if matches!(field.kind, Kind::Text { .. }) { CursorStyle::IBeam } else { CursorStyle::PointingHand };
        }
        if self.link_at(page, spot).is_some() {
            return CursorStyle::PointingHand;
        }
        let over = self.texts.get(&page).is_some_and(|text| text.over(spot, 3.));
        if over { CursorStyle::IBeam } else { CursorStyle::Arrow }
    }
}
