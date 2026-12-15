//! Emoji in color. Fonts have them as small pictures or as shapes with gradients, depending on the font.

use crate::gfx::{Picture, swapped};
use cosmic_text::{CacheKey, FontSystem};
use skrifa::bitmap::{BitmapData, BitmapStrikes, Origin};
use skrifa::color::{Brush, ColorPainter, ColorStop};
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::BoundingBox;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::tables::colr::{CompositeMode, Extend};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{BlendMode, FillRule, FilterQuality, GradientStop, IntSize, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Shader, SpreadMode, SweepGradient, Transform};

/// What has color even without being asked for it. The numbers are Unicode's "Emoji_Presentation".
#[rustfmt::skip]
const COLORFUL: &[(u32, u32)] = &[
    (0x231A, 0x231B), (0x23E9, 0x23EC), (0x23F0, 0x23F0), (0x23F3, 0x23F3), (0x25FD, 0x25FE), (0x2614, 0x2615), (0x2648, 0x2653),
    (0x267F, 0x267F), (0x2693, 0x2693), (0x26A1, 0x26A1), (0x26AA, 0x26AB), (0x26BD, 0x26BE), (0x26C4, 0x26C5), (0x26CE, 0x26CE),
    (0x26D4, 0x26D4), (0x26EA, 0x26EA), (0x26F2, 0x26F3), (0x26F5, 0x26F5), (0x26FA, 0x26FA), (0x26FD, 0x26FD), (0x2705, 0x2705),
    (0x270A, 0x270B), (0x2728, 0x2728), (0x274C, 0x274C), (0x274E, 0x274E), (0x2753, 0x2755), (0x2757, 0x2757), (0x2795, 0x2797),
    (0x27B0, 0x27B0), (0x27BF, 0x27BF), (0x2B1B, 0x2B1C), (0x2B50, 0x2B50), (0x2B55, 0x2B55), (0x1F004, 0x1F004), (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E), (0x1F191, 0x1F19A), (0x1F1E6, 0x1F1FF), (0x1F201, 0x1F201), (0x1F21A, 0x1F21A), (0x1F22F, 0x1F22F),
    (0x1F232, 0x1F236), (0x1F238, 0x1F23A), (0x1F250, 0x1F251), (0x1F300, 0x1F320), (0x1F32D, 0x1F335), (0x1F337, 0x1F37C),
    (0x1F37E, 0x1F393), (0x1F3A0, 0x1F3CA), (0x1F3CF, 0x1F3D3), (0x1F3E0, 0x1F3F0), (0x1F3F4, 0x1F3F4), (0x1F3F8, 0x1F43E),
    (0x1F440, 0x1F440), (0x1F442, 0x1F4FC), (0x1F4FF, 0x1F53D), (0x1F54B, 0x1F54E), (0x1F550, 0x1F567), (0x1F57A, 0x1F57A),
    (0x1F595, 0x1F596), (0x1F5A4, 0x1F5A4), (0x1F5FB, 0x1F64F), (0x1F680, 0x1F6C5), (0x1F6CC, 0x1F6CC), (0x1F6D0, 0x1F6D2),
    (0x1F6D5, 0x1F6D8), (0x1F6DC, 0x1F6DF), (0x1F6EB, 0x1F6EC), (0x1F6F4, 0x1F6FC), (0x1F7E0, 0x1F7EB), (0x1F7F0, 0x1F7F0),
    (0x1F90C, 0x1F93A), (0x1F93C, 0x1F945), (0x1F947, 0x1F9FF), (0x1FA70, 0x1FAFF),
];

pub fn is_emoji(cluster: &str) -> bool {
    let Some(first) = cluster.chars().next() else { return false };
    // Most text ends here.
    if cluster.len() == 1 {
        return false;
    }
    match cluster.chars().find(|c| matches!(c, '\u{FE0E}' | '\u{FE0F}')) {
        Some('\u{FE0F}') => true,
        Some(_) => false,
        None => COLORFUL.iter().any(|(from, to)| (*from..=*to).contains(&(first as u32))),
    }
}

/// The picture of an emoji, and where it is from the start of the base line.
pub struct Glyph {
    pub pixels: Pixmap,
    pub left: i32,
    pub top: i32,
}

pub fn has_color(system: &mut FontSystem, key: &CacheKey) -> bool {
    let Some((data, index)) = font_of(system, key) else { return false };
    FontRef::from_index(data.data(), index).is_ok_and(|font| font.colr().is_ok() || font.cbdt().is_ok() || font.sbix().is_ok())
}

fn font_of(system: &mut FontSystem, key: &CacheKey) -> Option<(std::sync::Arc<cosmic_text::Font>, u32)> {
    let index = system.db().face(key.font_id)?.index;
    Some((system.get_font(key.font_id, key.font_weight)?, index))
}

/// Nothing if the font has no colors for this glyph.
pub fn draw(system: &mut FontSystem, key: &CacheKey) -> Option<Glyph> {
    let (data, index) = font_of(system, key)?;
    let font = FontRef::from_index(data.data(), index).ok()?;
    let (glyph, size) = (GlyphId::new(key.glyph_id as u32), f32::from_bits(key.font_size_bits));
    shapes(&font, glyph, size).or_else(|| picture(&font, glyph, size))
}

fn picture(font: &FontRef, glyph: GlyphId, size: f32) -> Option<Glyph> {
    // The biggest one is made smaller here, which looks better than a small one made bigger.
    let found = BitmapStrikes::new(font).glyph_for_size(Size::new(size.max(64.0)), glyph)?;
    let scale = size / found.ppem_y;
    let width = ((found.width as f32 * scale).round() as u32).max(1);
    let picture = match found.data {
        BitmapData::Png(png) => Picture::from_png(png, width)?,
        BitmapData::Bgra(pixels) => Picture { w: found.width, h: found.height, pixels: pixels.to_vec() }.resized(width, ((found.height as f32 * scale).round() as u32).max(1)),
        BitmapData::Mask(_) => return None,
    };
    let height = picture.h as f32;
    // The font gives the outer distances in its own units, and the inner ones in pixels of this picture.
    let unit = size / font.head().ok()?.units_per_em() as f32;
    let left = found.bearing_x * unit + found.inner_bearing_x * scale;
    let top = found.bearing_y * unit + found.inner_bearing_y * scale + if found.placement_origin == Origin::BottomLeft { height } else { 0.0 };
    let pixels = Pixmap::from_vec(picture.pixels, IntSize::from_wh(picture.w, picture.h)?)?;
    Some(Glyph { pixels, left: left.round() as i32, top: top.round() as i32 })
}

fn shapes(font: &FontRef, glyph: GlyphId, size: f32) -> Option<Glyph> {
    let colored = font.color_glyphs().get(glyph)?;
    // Emoji are a little wider and higher than the letters.
    let (w, h) = ((size * 1.6).ceil(), (size * 1.6).ceil());
    let (left, top) = ((size * 0.15).ceil(), (size * 1.25).ceil());
    let scale = size / font.head().ok()?.units_per_em() as f32;
    let colors = font.color_palettes().get(0).map(|p| p.colors().iter().map(|c| (c.red, c.green, c.blue, c.alpha)).collect()).unwrap_or_default();
    let mut painter = Painter {
        font,
        colors,
        places: vec![Transform::from_row(scale, 0.0, 0.0, -scale, left, top)],
        clips: vec![],
        layers: vec![(Pixmap::new(w as u32, h as u32)?, BlendMode::SourceOver)],
    };
    colored.paint(LocationRef::default(), &mut painter).ok()?;
    let (pixels, _) = painter.layers.into_iter().next()?;
    Some(Glyph { pixels, left: -left as i32, top: top as i32 })
}

struct Painter<'a> {
    font: &'a FontRef<'a>,
    colors: Vec<(u8, u8, u8, u8)>,
    places: Vec<Transform>,
    clips: Vec<Option<Mask>>,
    layers: Vec<(Pixmap, BlendMode)>,
}

impl Painter<'_> {
    fn place(&self) -> Transform {
        self.places.last().copied().unwrap_or_default()
    }

    fn outline(&self, glyph: GlyphId) -> Option<Path> {
        let mut pen = Pen(PathBuilder::new());
        self.font.outline_glyphs().get(glyph)?.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
        pen.0.finish()
    }

    fn clip_to(&mut self, path: Option<Path>) {
        let place = self.place();
        let (w, h) = self.layers.last().map_or((1, 1), |(pixels, _)| (pixels.width(), pixels.height()));
        let mask = match (self.clips.last(), path) {
            (Some(Some(before)), Some(path)) => {
                let mut mask = before.clone();
                mask.intersect_path(&path, FillRule::Winding, true, place);
                Some(mask)
            }
            // Nothing is visible in an empty shape.
            (_, None) => Mask::new(w, h),
            (_, Some(path)) => Mask::new(w, h).map(|mut mask| {
                mask.fill_path(&path, FillRule::Winding, true, place);
                mask
            }),
        };
        self.clips.push(mask);
    }

    fn color(&self, index: u16, alpha: f32) -> tiny_skia::Color {
        // One number stands for the color of the text. Emoji hardly ever use it.
        let (r, g, b, a) = self.colors.get(index as usize).copied().unwrap_or((0, 0, 0, 255));
        let alpha = (a as f32 * alpha.clamp(0.0, 1.0)).round() as u32;
        swapped(alpha << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
    }

    fn stops(&self, stops: &[ColorStop]) -> Vec<GradientStop> {
        stops.iter().map(|s| GradientStop::new(s.offset, self.color(s.palette_index, s.alpha))).collect()
    }

    fn shader(&self, brush: Brush<'_>, inner: Transform) -> Option<Shader<'static>> {
        let point = |p: skrifa::raw::types::Point<f32>| Point::from_xy(p.x, p.y);
        let spread = |extend: Extend| match extend {
            Extend::Repeat => SpreadMode::Repeat,
            Extend::Reflect => SpreadMode::Reflect,
            _ => SpreadMode::Pad,
        };
        match brush {
            Brush::Solid { palette_index, alpha } => Some(Shader::SolidColor(self.color(palette_index, alpha))),
            Brush::LinearGradient { p0, p1, color_stops, extend } => LinearGradient::new(point(p0), point(p1), self.stops(color_stops), spread(extend), inner),
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => RadialGradient::new(point(c0), r0.max(0.0), point(c1), r1.max(0.0), self.stops(color_stops), spread(extend), inner),
            // Its angles go clockwise, but here up is positive.
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
                let flipped = Transform::from_row(1.0, 0.0, 0.0, -1.0, c0.x, c0.y).post_concat(inner);
                SweepGradient::new(Point::zero(), start_angle, end_angle, self.stops(color_stops), spread(extend), flipped)
            }
        }
    }

    fn fill_shape(&mut self, path: &Path, shader: Shader) {
        let place = self.place();
        let clip = self.clips.last().and_then(Option::as_ref);
        let Some((pixels, _)) = self.layers.last_mut() else { return };
        let paint = Paint { shader, anti_alias: true, ..Default::default() };
        pixels.fill_path(path, &paint, FillRule::Winding, place, clip);
    }
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, t: skrifa::color::Transform) {
        self.places.push(self.place().pre_concat(Transform::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy)));
    }

    fn pop_transform(&mut self) {
        self.places.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let path = self.outline(glyph);
        self.clip_to(path);
    }

    fn push_clip_box(&mut self, area: BoundingBox) {
        let path = tiny_skia::Rect::from_ltrb(area.x_min, area.y_min, area.x_max, area.y_max).map(PathBuilder::from_rect);
        self.clip_to(path);
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        // Everything, so the clip decides.
        let Some(back) = self.place().invert() else { return };
        let Some((w, h)) = self.layers.last().map(|(pixels, _)| (pixels.width() as f32, pixels.height() as f32)) else { return };
        let Some(whole) = tiny_skia::Rect::from_xywh(0.0, 0.0, w, h).and_then(|r| PathBuilder::from_rect(r).transform(back)) else { return };
        if let Some(shader) = self.shader(brush, Transform::identity()) {
            self.fill_shape(&whole, shader);
        }
    }

    fn fill_glyph(&mut self, glyph: GlyphId, inner: Option<skrifa::color::Transform>, brush: Brush<'_>) {
        let inner = inner.map_or(Transform::identity(), |t| Transform::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy));
        if let (Some(path), Some(shader)) = (self.outline(glyph), self.shader(brush, inner)) {
            self.fill_shape(&path, shader);
        }
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        let mode = match mode {
            CompositeMode::Clear => BlendMode::Clear,
            CompositeMode::Src => BlendMode::Source,
            CompositeMode::Dest => BlendMode::Destination,
            CompositeMode::DestOver => BlendMode::DestinationOver,
            CompositeMode::SrcIn => BlendMode::SourceIn,
            CompositeMode::DestIn => BlendMode::DestinationIn,
            CompositeMode::SrcOut => BlendMode::SourceOut,
            CompositeMode::DestOut => BlendMode::DestinationOut,
            CompositeMode::SrcAtop => BlendMode::SourceAtop,
            CompositeMode::DestAtop => BlendMode::DestinationAtop,
            CompositeMode::Xor => BlendMode::Xor,
            CompositeMode::Plus => BlendMode::Plus,
            CompositeMode::Screen => BlendMode::Screen,
            CompositeMode::Overlay => BlendMode::Overlay,
            CompositeMode::Darken => BlendMode::Darken,
            CompositeMode::Lighten => BlendMode::Lighten,
            CompositeMode::ColorDodge => BlendMode::ColorDodge,
            CompositeMode::ColorBurn => BlendMode::ColorBurn,
            CompositeMode::HardLight => BlendMode::HardLight,
            CompositeMode::SoftLight => BlendMode::SoftLight,
            CompositeMode::Difference => BlendMode::Difference,
            CompositeMode::Exclusion => BlendMode::Exclusion,
            CompositeMode::Multiply => BlendMode::Multiply,
            _ => BlendMode::SourceOver,
        };
        let size = self.layers.last().map_or((1, 1), |(pixels, _)| (pixels.width(), pixels.height()));
        if let Some(pixels) = Pixmap::new(size.0, size.1) {
            self.layers.push((pixels, mode));
        }
    }

    fn pop_layer(&mut self) {
        if self.layers.len() < 2 {
            return;
        }
        let Some((top, blend_mode)) = self.layers.pop() else { return };
        let clip = self.clips.last().and_then(Option::as_ref);
        if let Some((below, _)) = self.layers.last_mut() {
            let paint = PixmapPaint { blend_mode, quality: FilterQuality::Nearest, ..Default::default() };
            below.draw_pixmap(0, 0, top.as_ref(), &paint, Transform::identity(), clip);
        }
    }
}

struct Pen(PathBuilder);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx, cy, x, y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.cubic_to(ax, ay, bx, by, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_emoji() {
        for emoji in ["😀", "👍🏽", "👨‍👩‍👧", "🇧🇩", "❤️", "1️⃣", "⌚"] {
            assert!(is_emoji(emoji), "{emoji}");
        }
        for other in ["a", "1", "é", "❤", "✓", "→", "❤\u{FE0E}", "অ"] {
            assert!(!is_emoji(other), "{other}");
        }
    }
}
