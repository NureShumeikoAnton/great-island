//! The analog dial (`ui::Node::Dial`), the "Scale" look the user chose: long ticks around the
//! edge, blunt hands, an orange seconds hand through the center, the weekday and the date below,
//! graphite and orange.
//!
//! The face and each hand are pictures drawn once; the hands turn by the compositor's own
//! animation from the time the page was built, so a running dial costs the island nothing. The
//! seconds hand ticks eight times a second, the beat of a mechanical movement.

use super::super::comp::{Comp, TextStyle, color, v3};
use super::super::glyph::polygon;
use windows::{
    UI::Composition::ContainerVisual,
    Win32::Graphics::Direct2D::{
        Common::{D2D_RECT_F, D2D1_COLOR_F},
        D2D1_ELLIPSE, D2D1_ROUNDED_RECT, ID2D1DeviceContext,
    },
    core::Result,
};
use windows_numerics::{Matrix3x2, Vector2};

pub const LARGE: f32 = 124.0;
pub const SMALL: f32 = 36.0;

const RIM: &str = "#3A3B3F";
const FACE: &str = "#202124";
const INK: &str = "#E9E6DF";
const DIM: &str = "#6C6D72";
const ACCENT: &str = "#FF6B1A";

/// The drawing is made in a 200-unit square around the center.
const UNITS: f32 = 200.0;
const BEATS_PER_MINUTE: i32 = 60 * 8;

fn d2d(hex: &str) -> D2D1_COLOR_F {
    let c = color(hex, 1.0);
    D2D1_COLOR_F {
        r: c.R as f32 / 255.0,
        g: c.G as f32 / 255.0,
        b: c.B as f32 / 255.0,
        a: 1.0,
    }
}

/// The context's transform for 200 units around the center of a `size` square.
fn units(dc: &ID2D1DeviceContext, base: &Matrix3x2, size: f32) {
    let k = size / UNITS;
    let m = Matrix3x2 {
        M11: k,
        M12: 0.0,
        M21: 0.0,
        M22: k,
        M31: size / 2.0,
        M32: size / 2.0,
    } * *base;
    unsafe { dc.SetTransform(&m) };
}

fn circle(dc: &ID2D1DeviceContext, r: f32, hex: &str) -> Result<()> {
    unsafe {
        let brush = dc.CreateSolidColorBrush(&d2d(hex), None)?;
        dc.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: 0.0, Y: 0.0 },
                radiusX: r,
                radiusY: r,
            },
            &brush,
        );
    }
    Ok(())
}

/// A bar standing up from the center: from `y0` to `y1` (negative is up), `w` wide.
fn bar(dc: &ID2D1DeviceContext, w: f32, y0: f32, y1: f32, r: f32, hex: &str) -> Result<()> {
    unsafe {
        let brush = dc.CreateSolidColorBrush(&d2d(hex), None)?;
        dc.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: -w / 2.0,
                    top: y1.min(y0),
                    right: w / 2.0,
                    bottom: y1.max(y0),
                },
                radiusX: r,
                radiusY: r,
            },
            &brush,
        );
    }
    Ok(())
}

/// A tick: a bar from radius `outer` inward by `length`, turned to `deg`.
fn tick(
    dc: &ID2D1DeviceContext,
    deg: f32,
    outer: f32,
    length: f32,
    w: f32,
    hex: &str,
) -> Result<()> {
    let (s, c) = deg.to_radians().sin_cos();
    let at = |r: f32, side: f32| (r * s + side * c, -r * c + side * s);
    let h = w / 2.0;
    let points = [
        at(outer, -h),
        at(outer, h),
        at(outer - length, h),
        at(outer - length, -h),
    ];
    unsafe {
        let factory = dc.GetFactory()?;
        let shape = polygon(&factory, &points)?;
        let brush = dc.CreateSolidColorBrush(&d2d(hex), None)?;
        dc.FillGeometry(&shape, &brush, None);
    }
    Ok(())
}

/// Where the hands point, in degrees from 12, for a time of day in ms.
pub fn angles(day_ms: i64) -> (f32, f32, f32) {
    let ms = day_ms.rem_euclid(86_400_000) as f64;
    let seconds = (ms / 125.0).floor() * 0.125 % 60.0;
    let minutes = ms / 60_000.0 % 60.0;
    let hours = ms / 3_600_000.0 % 12.0;
    (
        (hours * 30.0) as f32,
        (minutes * 6.0) as f32,
        (seconds * 6.0) as f32,
    )
}

#[allow(clippy::too_many_arguments)]
/// The dial in `parent` at `x`, `y`; `day_ms`: the time of day it shows, `date`: the weekday and
/// the date under the center (large only).
pub fn build(
    comp: &Comp,
    parent: &ContainerVisual,
    x: f32,
    y: f32,
    size: f32,
    day_ms: i64,
    date: &str,
    scale: f32,
) -> Result<()> {
    let small = size < LARGE;
    let face = comp.picture(size, size, scale, |dc, base| {
        units(dc, base, size);
        circle(dc, 98.0, RIM)?;
        circle(dc, 94.0, FACE)?;
        for i in 0..60 {
            let deg = i as f32 * 6.0;
            match (small, i % 5 == 0) {
                (true, true) => tick(dc, deg, 88.0, 16.0, 7.0, DIM)?,
                (true, false) => {}
                (false, true) => tick(dc, deg, 89.0, 24.0, 1.6, INK)?,
                (false, false) => tick(dc, deg, 89.0, 9.0, 1.0, DIM)?,
            }
        }
        unsafe { dc.SetTransform(base) };
        Ok(())
    })?;
    place(parent, &face, x, y)?;
    if !small && !date.is_empty() {
        let st = TextStyle {
            size: 8.5,
            bold: false,
            color: color(DIM, 1.0),
            tabular: true,
        };
        let text = comp.text(date, st, scale)?;
        let k = size / UNITS;
        place(
            parent,
            &text.visual,
            x + (size - text.width) / 2.0,
            y + size / 2.0 + 50.0 * k - text.height / 2.0,
        )?;
    }

    let (hour, minute, second) = angles(day_ms);
    let hand = |draw: &dyn Fn(&ID2D1DeviceContext) -> Result<()>| {
        let visual = comp.picture(size, size, scale, |dc, base| {
            units(dc, base, size);
            draw(dc)?;
            unsafe { dc.SetTransform(base) };
            Ok(())
        })?;
        visual.SetCenterPoint(v3(size / 2.0, size / 2.0))?;
        place(parent, &visual, x, y)?;
        Ok::<_, windows::core::Error>(visual)
    };
    let (hour_hand, minute_hand) = if small {
        (
            hand(&|dc| bar(dc, 12.0, 6.0, -50.0, 6.0, INK))?,
            hand(&|dc| bar(dc, 10.0, 6.0, -80.0, 5.0, INK))?,
        )
    } else {
        (
            hand(&|dc| {
                bar(dc, 2.0, 0.0, -12.0, 0.0, INK)?;
                bar(dc, 6.8, -12.0, -52.0, 1.5, INK)
            })?,
            hand(&|dc| {
                bar(dc, 2.0, 0.0, -12.0, 0.0, INK)?;
                bar(dc, 4.8, -12.0, -82.0, 1.2, INK)
            })?,
        )
    };
    comp.turn_forever(&hour_hand, hour, 12 * 3_600_000, None)?;
    comp.turn_forever(&minute_hand, minute, 3_600_000, None)?;
    if !small {
        let second_hand = hand(&|dc| bar(dc, 1.3, 90.0, -90.0, 0.0, ACCENT))?;
        comp.turn_forever(&second_hand, second, 60_000, Some(BEATS_PER_MINUTE))?;
    }
    hand(&|dc| circle(dc, if small { 9.0 } else { 3.6 }, ACCENT))?;
    Ok(())
}

fn place(
    parent: &ContainerVisual,
    visual: &windows::UI::Composition::SpriteVisual,
    x: f32,
    y: f32,
) -> Result<()> {
    visual.SetOffset(v3(x, y))?;
    parent.Children()?.InsertAtTop(visual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hands_point_where_the_time_says() {
        let at = |h: i64, m: i64, s: i64, ms: i64| angles(((h * 60 + m) * 60 + s) * 1000 + ms);
        assert_eq!(at(0, 0, 0, 0), (0.0, 0.0, 0.0));
        let (h, m, s) = at(15, 30, 15, 0);
        assert!(
            (h - 105.125).abs() < 1e-3,
            "a quarter minute past half past three: {h}"
        );
        assert!((m - 181.5).abs() < 1e-3, "{m}");
        assert!((s - 90.0).abs() < 1e-3, "{s}");
        // The seconds hand moves in eighths: 100 ms is still the same beat.
        assert_eq!(at(0, 0, 1, 100).2, at(0, 0, 1, 0).2);
        assert_eq!(at(0, 0, 1, 125).2, 6.0 * 1.125);
    }
}
