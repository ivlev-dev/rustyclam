use gpui::{
    Div, IntoElement, LineCap, LineJoin, Path, PathBuilder, PathStyle, Rgba, StrokeOptions, canvas,
    div, point, prelude::*, px,
};
use std::f32::consts::PI;

#[derive(Clone, Copy)]
pub struct RingSpec {
    pub progress: f32,
    pub color: Rgba,
    pub track: Rgba,
    pub width: f32,
}

const RING_GAP: f32 = 17.0;

fn arc_path(
    center_x: f32,
    center_y: f32,
    radius: f32,
    start_deg: f32,
    sweep_deg: f32,
    width: f32,
) -> Option<Path> {
    if radius <= 0.0 || sweep_deg.abs() < 0.01 {
        return None;
    }
    let mut builder = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    }));
    let steps = ((sweep_deg.abs() / 360.0) * 96.0).ceil().max(8.0) as usize;
    for index in 0..=steps {
        let fraction = index as f32 / steps as f32;
        let angle = (start_deg + sweep_deg * fraction) * PI / 180.0;
        let x = center_x + radius * angle.sin();
        let y = center_y - radius * angle.cos();
        let position = point(px(x), px(y));
        if index == 0 {
            builder.move_to(position);
        } else {
            builder.line_to(position);
        }
    }
    builder.build().ok()
}

pub fn ring_gauge(side: f32, rings: [RingSpec; 3], center: impl IntoElement) -> Div {
    let inner = side / 2.0 - 6.0;
    let radii = [
        inner - rings[0].width / 2.0,
        inner - rings[0].width / 2.0 - RING_GAP,
        inner - rings[0].width / 2.0 - RING_GAP * 2.0,
    ];
    let side_px = px(side);
    div()
        .relative()
        .flex_none()
        .size(side_px)
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let width = f32::from(bounds.size.width);
                    let height = f32::from(bounds.size.height);
                    let cx = f32::from(bounds.origin.x) + width / 2.0;
                    let cy = f32::from(bounds.origin.y) + height / 2.0;
                    for (index, ring) in rings.iter().enumerate() {
                        let radius = radii[index];
                        if let Some(track) = arc_path(cx, cy, radius, -90.0, 359.9, ring.width) {
                            window.paint_path(track, ring.track);
                        }
                        let clamped = ring.progress.clamp(0.0, 1.0);
                        if clamped > 0.0 {
                            let sweep = 359.9 * clamped;
                            if let Some(path) = arc_path(cx, cy, radius, -90.0, sweep, ring.width) {
                                window.paint_path(path, ring.color);
                            }
                        }
                    }
                },
            )
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size(side_px),
        )
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(center),
        )
}
