// SPDX-License-Identifier: GPL-3.0-only
//! Rounded-corner Wayland background blur regions (`ext_background_effect_v1`) for layer-shell
//! surfaces rendered via `iced_exwlshell`.

use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay,
        renderer::Style,
        widget::{Operation, Tree},
    },
    border::Radius,
};
use iced_exwlshell::{BlurRegions, reexport::BlurRegion};

/// Builds a scanline `BlurRegion` list covering `area` with independent per-corner radii.
///
/// Coordinates are rounded inward (`ceil` on left/top, `floor` on right/bottom) and corner insets
/// round up so blurred pixels stay strictly inside the drawn quad's border and never poke past
/// anti-aliased rounded corners.
pub fn rounded_region(area: Rectangle, radius: Radius) -> Vec<BlurRegion> {
    let x0 = area.x.ceil() as i32;
    let y0 = area.y.ceil() as i32;
    let x1 = (area.x + area.width).floor() as i32;
    let y1 = (area.y + area.height).floor() as i32;
    let width = x1 - x0;
    let height = y1 - y0;
    if width <= 0 || height <= 0 {
        return Vec::new();
    }

    let limit = (width as f32 / 2.0).min(height as f32 / 2.0);
    let clamp_r = |r: f32| r.clamp(0.0, limit).round() as i32;
    let tl = clamp_r(radius.top_left);
    let tr = clamp_r(radius.top_right);
    let br = clamp_r(radius.bottom_right);
    let bl = clamp_r(radius.bottom_left);

    if tl == 0 && tr == 0 && br == 0 && bl == 0 {
        return vec![BlurRegion {
            x: x0,
            y: y0,
            width,
            height,
        }];
    }

    let top_r = tl.max(tr);
    let bottom_r = bl.max(br);
    let mut region = Vec::with_capacity((top_r + bottom_r + 1) as usize);

    let mid_height = height - top_r - bottom_r;
    if mid_height > 0 {
        region.push(BlurRegion {
            x: x0,
            y: y0 + top_r,
            width,
            height: mid_height,
        });
    }

    for row in 0..top_r {
        let left = corner_inset(row, tl);
        let right = corner_inset(row, tr);
        let row_width = width - left - right;
        if row_width > 0 {
            region.push(BlurRegion {
                x: x0 + left,
                y: y0 + row,
                width: row_width,
                height: 1,
            });
        }
    }

    for row in 0..bottom_r {
        let left = corner_inset(row, bl);
        let right = corner_inset(row, br);
        let row_width = width - left - right;
        if row_width > 0 {
            region.push(BlurRegion {
                x: x0 + left,
                y: y1 - 1 - row,
                width: row_width,
                height: 1,
            });
        }
    }

    region
}

/// Scales a `Rectangle` into Wayland surface-local coordinates when the app sets a custom iced
/// scale factor (such as `bluecosm-panel`).
pub fn scale_rect(area: Rectangle, scale: f32) -> Rectangle {
    Rectangle {
        x: area.x * scale,
        y: area.y * scale,
        width: area.width * scale,
        height: area.height * scale,
    }
}

/// Scales each corner radius by `scale`.
pub fn scale_radius(radius: Radius, scale: f32) -> Radius {
    Radius {
        top_left: radius.top_left * scale,
        top_right: radius.top_right * scale,
        bottom_right: radius.bottom_right * scale,
        bottom_left: radius.bottom_left * scale,
    }
}

/// Emits `regions` to `iced_exwlshell`, substituting a zero-area `BlurRegion` when empty so the
/// compositor clears any previous blur region instead of keeping it stale.
pub fn submit(operation: &mut dyn Operation, bounds: Rectangle, mut regions: Vec<BlurRegion>) {
    if regions.is_empty() {
        regions.push(BlurRegion::default());
    }
    operation.custom(None, bounds, &mut BlurRegions(regions));
}

/// Horizontal inset in pixels for `row` counted inward from the outer edge of a corner of `radius`.
fn corner_inset(row: i32, radius: i32) -> i32 {
    if radius <= 0 || row >= radius {
        return 0;
    }
    let r = radius as f32;
    let up = r - row as f32 - 0.5;
    (r - (r * r - up * up).max(0.0).sqrt()).ceil() as i32
}

/// Wraps any element in an `iced_exwlshell` surface and reports its rounded layout bounds as a
/// compositor blur region while `active` is true (or clears it when false).
pub struct BlurFrame<'a, M> {
    content: Element<'a, M>,
    radius: Radius,
    scale: f32,
    active: bool,
}

impl<'a, M> BlurFrame<'a, M> {
    pub fn new(
        content: impl Into<Element<'a, M>>,
        radius: impl Into<Radius>,
        active: bool,
    ) -> Self {
        Self {
            content: content.into(),
            radius: radius.into(),
            scale: 1.0,
            active,
        }
    }

    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
}

impl<M> Widget<M, Theme, Renderer> for BlurFrame<'_, M> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        let regions = if self.active {
            rounded_region(
                scale_rect(bounds, self.scale),
                scale_radius(self.radius, self.scale),
            )
        } else {
            Vec::new()
        };
        submit(operation, bounds, regions);
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: 'a> From<BlurFrame<'a, M>> for Element<'a, M> {
    fn from(frame: BlurFrame<'a, M>) -> Self {
        Element::new(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_corners_emit_single_rect() {
        let area = Rectangle::new(iced::Point::new(10.0, 20.0), Size::new(200.0, 40.0));
        let regions = rounded_region(area, Radius::from(0.0));
        assert_eq!(
            regions,
            vec![BlurRegion {
                x: 10,
                y: 20,
                width: 200,
                height: 40,
            }]
        );
    }

    #[test]
    fn symmetric_round_ends_stay_inside_bounds() {
        let area = Rectangle::new(iced::Point::new(10.0, 4.0), Size::new(120.0, 34.0));
        let regions = rounded_region(area, Radius::from(17.0));
        assert!(regions.len() > 20);
        for r in &regions {
            assert!(r.width > 0 && r.height > 0);
            assert!(r.x >= 10 && r.x + r.width <= 130);
            assert!(r.y >= 4 && r.y + r.height <= 38);
        }
        // Top-most row is narrower than the middle
        let top = regions.iter().find(|r| r.y == 4).unwrap();
        let mid = regions.iter().find(|r| r.y == 20).unwrap();
        assert!(top.width < mid.width);
    }

    #[test]
    fn asymmetric_corners_keep_square_edge_full_width() {
        let area = Rectangle::new(iced::Point::new(0.0, 0.0), Size::new(160.0, 34.0));
        let notch = Radius {
            top_left: 0.0,
            top_right: 0.0,
            bottom_right: 17.0,
            bottom_left: 17.0,
        };
        let regions = rounded_region(area, notch);
        let top = regions
            .iter()
            .find(|r| r.y == 0)
            .expect("top band covers y=0");
        assert_eq!((top.x, top.width), (0, 160));
        let bottom = regions
            .iter()
            .find(|r| r.y == 33)
            .expect("bottom row exists");
        assert!(bottom.x > 0 && bottom.width < 160);
    }

    #[test]
    fn tiny_and_empty_areas_never_produce_invalid_regions() {
        let empty = Rectangle::new(iced::Point::ORIGIN, Size::new(0.0, 10.0));
        assert!(rounded_region(empty, Radius::from(14.0)).is_empty());

        let tiny = Rectangle::new(iced::Point::new(5.4, 5.4), Size::new(3.0, 3.0));
        for r in rounded_region(tiny, Radius::from(20.0)) {
            assert!(r.width > 0 && r.height > 0);
        }
    }
}
