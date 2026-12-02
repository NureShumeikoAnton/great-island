//! The look of an electronic clock (`ui::Digits::Segments`): seven-segment digits, slanted a
//! little, with the unlit segments faintly visible.
//!
//! Each character is a picture drawn once per page and kept as a brush; a changing time only
//! swaps a cell's brush, so a stopwatch's hundredths draw nothing per tick. The part after the
//! comma is half the height, as on a stopwatch.

use super::super::comp::{Comp, color, v2, v3};
use windows::{
    UI::Composition::{CompositionBrush, ContainerVisual, SpriteVisual},
    Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    core::Result,
};
use windows_numerics::Matrix3x2;

pub const HEIGHT: f32 = 62.0;
/// Room over and under the digits in their line.
pub const LINE: f32 = 74.0;
const ON: &str = "#F5F5F7";
const GHOST_ALPHA: f32 = 0.07;
/// tan(6°): the slant to the right, like a real display.
const SLANT: f32 = 0.105;

const SEGS: [&str; 10] = [
    "abcdef", "bc", "abged", "abgcd", "fgbc", "afgcd", "afgedc", "abc", "abcdefg", "abcdfg",
];

fn advance(c: char, h: f32) -> f32 {
    match c {
        ':' => h * 0.25,
        ',' => h * 0.22,
        _ => h * 0.68,
    }
}

/// Where each character of `text` goes and at what height: (char, x, top, height).
pub fn cells(text: &str) -> (Vec<(char, f32, f32, f32)>, f32) {
    let small = HEIGHT * 0.5;
    let mut x = 0.0;
    let mut out = Vec::new();
    let mut after_comma = false;
    for c in text.chars() {
        let (h, top) = if after_comma || c == ',' {
            (small, HEIGHT - small)
        } else {
            (HEIGHT, 0.0)
        };
        if c == ',' {
            after_comma = true;
        }
        out.push((c, x, top, h));
        x += advance(c, h);
    }
    // The last digit's gap isn't part of the width.
    (out, x - HEIGHT * 0.14)
}

/// The segments of a digit as polygons, for a digit `h` high with its left edge at 0.
fn polygons(h: f32) -> [(char, Vec<(f32, f32)>); 7] {
    let w = h * 0.54;
    let t = h * 0.12;
    let g = t * 0.28;
    let hx = |x: f32, y: f32, len: f32| {
        let k = t / 2.0;
        vec![
            (x, y),
            (x + k, y - k),
            (x + len - k, y - k),
            (x + len, y),
            (x + len - k, y + k),
            (x + k, y + k),
        ]
    };
    let vy = |x: f32, y: f32, len: f32| {
        let k = t / 2.0;
        vec![
            (x, y),
            (x + k, y + k),
            (x + k, y + len - k),
            (x, y + len),
            (x - k, y + len - k),
            (x - k, y + k),
        ]
    };
    let across = w - 2.0 * g - t;
    let down = h / 2.0 - t / 2.0 - 2.0 * g;
    [
        ('a', hx(g + t / 2.0, t / 2.0, across)),
        ('g', hx(g + t / 2.0, h / 2.0, across)),
        ('d', hx(g + t / 2.0, h - t / 2.0, across)),
        ('f', vy(t / 2.0, t / 2.0 + g, down)),
        ('b', vy(w - t / 2.0, t / 2.0 + g, down)),
        ('e', vy(t / 2.0, h / 2.0 + g, down)),
        ('c', vy(w - t / 2.0, h / 2.0 + g, down)),
    ]
}

fn d2d(hex: &str, alpha: f32) -> D2D1_COLOR_F {
    let c = color(hex, alpha);
    D2D1_COLOR_F {
        r: c.R as f32 / 255.0,
        g: c.G as f32 / 255.0,
        b: c.B as f32 / 255.0,
        a: c.A as f32 / 255.0,
    }
}

/// One character as a picture: a digit with its ghost segments, a colon, a comma's dot.
fn picture(comp: &Comp, c: char, h: f32, scale: f32) -> Result<SpriteVisual> {
    // Room for the slant at the top.
    let pad = h * SLANT;
    let width = advance(c, h) + pad;
    comp.picture(width, h, scale, |dc, base| unsafe {
        let slant = Matrix3x2 {
            M11: 1.0,
            M12: 0.0,
            M21: -SLANT,
            M22: 1.0,
            M31: pad,
            M32: 0.0,
        } * *base;
        dc.SetTransform(&slant);
        let lit = dc.CreateSolidColorBrush(&d2d(ON, 1.0), None)?;
        let ghost = dc.CreateSolidColorBrush(&d2d("#FFFFFF", GHOST_ALPHA), None)?;
        let factory = dc.GetFactory()?;
        match c {
            ':' => {
                let s = h * 0.11;
                for y in [h * 0.27, h * 0.66] {
                    let dot = super::super::glyph::polygon(
                        &factory,
                        &[
                            (h * 0.06, y),
                            (h * 0.06 + s, y),
                            (h * 0.06 + s, y + s),
                            (h * 0.06, y + s),
                        ],
                    )?;
                    dc.FillGeometry(&dot, &lit, None);
                }
            }
            ',' => {
                let s = h * 0.13;
                let dot = super::super::glyph::polygon(
                    &factory,
                    &[(0.0, h - s), (s, h - s), (s, h), (0.0, h)],
                )?;
                dc.FillGeometry(&dot, &lit, None);
            }
            _ => {
                let on = c.to_digit(10).map_or("", |d| SEGS[d as usize]);
                for (name, points) in polygons(h) {
                    let shape = super::super::glyph::polygon(&factory, &points)?;
                    let brush = if on.contains(name) { &lit } else { &ghost };
                    dc.FillGeometry(&shape, brush, None);
                }
            }
        }
        dc.SetTransform(base);
        Ok(())
    })
}

/// A drawn time: its cells, and the brushes of every character at both heights.
pub struct Display {
    cells: Vec<(char, SpriteVisual)>,
    brushes: Vec<(char, bool, CompositionBrush)>,
}

fn brush_for(
    comp: &Comp,
    brushes: &mut Vec<(char, bool, CompositionBrush)>,
    c: char,
    small: bool,
    scale: f32,
) -> Result<CompositionBrush> {
    if let Some((_, _, b)) = brushes.iter().find(|(k, s, _)| *k == c && *s == small) {
        return Ok(b.clone());
    }
    let h = if small { HEIGHT * 0.5 } else { HEIGHT };
    let b = picture(comp, c, h, scale)?.Brush()?;
    brushes.push((c, small, b.clone()));
    Ok(b)
}

impl Display {
    /// `x`, `y`: the top left of the digits in `parent`.
    pub fn new(
        comp: &Comp,
        parent: &ContainerVisual,
        text: &str,
        x: f32,
        y: f32,
        scale: f32,
    ) -> Result<Self> {
        let mut brushes = Vec::new();
        let mut shown = Vec::new();
        let (laid, _) = cells(text);
        for (c, cx, top, h) in laid {
            let small = h < HEIGHT;
            let brush = brush_for(comp, &mut brushes, c, small, scale)?;
            let cell = comp.compositor.CreateSpriteVisual()?;
            cell.SetBrush(&brush)?;
            cell.SetSize(v2(advance(c, h) + h * SLANT, h))?;
            cell.SetOffset(v3(x + cx, y + top))?;
            parent.Children()?.InsertAtTop(&cell)?;
            shown.push((c, cell));
        }
        Ok(Self {
            cells: shown,
            brushes,
        })
    }

    /// The same layout (the shape key holds it): only the changed cells take another brush.
    pub fn set(&mut self, comp: &Comp, text: &str, scale: f32) -> Result<()> {
        let (laid, _) = cells(text);
        for ((c, _, _, h), (shown, cell)) in laid.into_iter().zip(self.cells.iter_mut()) {
            if c != *shown {
                let brush = brush_for(comp, &mut self.brushes, c, h < HEIGHT, scale)?;
                cell.SetBrush(&brush)?;
                *shown = c;
            }
        }
        Ok(())
    }
}

/// Where the separators stand: a time that gains an hour is a new layout.
pub fn pattern(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_after_the_comma_is_half_as_high() {
        let (laid, width) = cells("03:25,47");
        let heights: Vec<f32> = laid.iter().map(|c| c.3).collect();
        assert_eq!(heights[..5], [HEIGHT; 5]);
        assert_eq!(heights[5..], [HEIGHT * 0.5; 3]);
        assert!(laid[6].2 > 0.0, "the small digits sit on the line");
        assert!(width > 0.0 && width < 290.0, "fits the page: {width}");
    }

    #[test]
    fn an_hour_is_another_layout_a_second_is_not() {
        assert_eq!(pattern("04:59"), pattern("05:00"));
        assert_ne!(pattern("59:59"), pattern("1:00:00"));
    }
}
