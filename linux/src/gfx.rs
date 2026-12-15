//! Drawing without the graphics card, like the Windows widget: its driver alone would take more memory
//! than this whole program. The functions are the same ones as there, so cards and pages look the same.

use crate::{emoji, icons};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use cosmic_text::{Align, Attrs, Buffer, CacheKey, CacheKeyFlags, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, LayoutGlyph, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap, fontdb};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::OnceLock;
use tiny_skia::{FillRule, FilterQuality, GradientStop, IntSize, LinearGradient, Mask, Paint, PathBuilder, Pattern, Pixmap, PixmapMut, PixmapPaint, PixmapRef, Point, Shader, SpreadMode, Stroke, Transform};
use unicode_segmentation::UnicodeSegmentation;

/// 0xAARRGGBB
pub type Color = u32;

pub fn fade(color: Color, opacity: f32) -> Color {
    let alpha = (color >> 24) as f32 * opacity.clamp(0.0, 1.0);
    (alpha.round() as u32) << 24 | color & 0xFFFFFF
}

/// Pixels are blue, green, red, alpha, because that's what the screen wants. The drawing library expects red
/// first. It treats all three the same, so it's enough to swap them in the colors that go in.
pub fn swapped(color: Color) -> tiny_skia::Color {
    let part = |shift: u32| (color >> shift & 0xFF) as u8;
    tiny_skia::Color::from_rgba8(part(0), part(8), part(16), part(24))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn grow(&self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }

    pub fn moved(&self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, self.w, self.h)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

fn add_rounded(path: &mut PathBuilder, rect: Rect, radius: f32) {
    /// How far the handles of a curve are from the corner, to look like a quarter of a circle.
    const ROUND: f32 = 0.447_715_2;
    let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
    let (x, y, right, bottom, k) = (rect.x, rect.y, rect.right(), rect.bottom(), r * ROUND);
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.cubic_to(right - k, y, right, y + k, right, y + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - k, right - k, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.cubic_to(x + k, bottom, x, bottom - k, x, bottom - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + k, x + k, y, x + r, y);
    path.close();
}

fn rounded(rect: Rect, radius: f32) -> Option<tiny_skia::Path> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    let mut path = PathBuilder::new();
    if radius > 0.0 {
        add_rounded(&mut path, rect, radius);
    } else {
        path.push_rect(tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.w, rect.h)?);
    }
    path.finish()
}

fn paint_with(shader: Shader<'_>) -> Paint<'_> {
    Paint { shader, anti_alias: true, ..Default::default() }
}

// Pictures

/// Pixels as blue, green, red, alpha, with the colors already multiplied by alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    /// An app icon or a photo, which the phone sends as a small PNG.
    pub fn from_base64(png: &str) -> Option<Self> {
        Self::from_png(&BASE64.decode(png).ok()?, 96)
    }

    /// The picture, made this wide.
    pub fn from_png(data: &[u8], width: u32) -> Option<Self> {
        Self::decode(data, width, 4096)
    }

    /// The picture, made smaller so that it's this wide. Wallpapers can be PNG, JPEG, WebP or JPEG XL.
    pub fn from_file(path: &Path, width: u32) -> Option<Self> {
        Self::decode(&std::fs::read(path).ok()?, width, 20_000)
    }

    fn decode(data: &[u8], width: u32, most: u32) -> Option<Self> {
        let image = if data.starts_with(&[0xFF, 0x0A]) || data.get(4..8) == Some(b"JXL ") {
            decode_jxl(data)?
        } else {
            let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
            let mut limits = image::Limits::default();
            (limits.max_image_width, limits.max_image_height) = (Some(most), Some(most));
            reader.limits(limits);
            reader.decode().ok()?.into_rgba8()
        };
        let (w, h) = image.dimensions();
        if w == 0 || h == 0 || width == 0 {
            return None;
        }
        let height = ((h as u64 * width as u64 / w as u64) as u32).clamp(1, width * 8);
        let mut pixels = image.into_raw();
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = pixel[3] as u32;
            let part = |value: u8| ((value as u32 * alpha + 127) / 255) as u8;
            (pixel[0], pixel[1], pixel[2]) = (part(pixel[2]), part(pixel[1]), part(pixel[0]));
        }
        Some(Self { w, h, pixels }.resized(width, height))
    }

    /// Averages the pixels, which looks better than picking some of them. A bigger size blends them.
    pub fn resized(&self, width: u32, height: u32) -> Self {
        if (width, height) == (self.w, self.h) || width == 0 || height == 0 {
            return self.clone();
        }
        // How much each source pixel counts for one target pixel.
        let spans = |from: u32, to: u32| -> Vec<Vec<(usize, f32)>> {
            let step = from as f32 / to as f32;
            let span = |i: u32| {
                if step < 1.0 {
                    let place = ((i as f32 + 0.5) * step - 0.5).clamp(0.0, (from - 1) as f32);
                    let next = (place as usize + 1).min(from as usize - 1);
                    return vec![(place as usize, 1.0 - place.fract()), (next, place.fract())];
                }
                let (start, end) = (i as f32 * step, (i + 1) as f32 * step);
                let counts = |p: u32| (end.min(p as f32 + 1.0) - start.max(p as f32)).max(0.0) / step;
                (start as u32..(end.ceil() as u32).min(from)).map(|p| (p as usize, counts(p))).collect()
            };
            (0..to).map(span).collect()
        };
        let (columns, rows) = (spans(self.w, width), spans(self.h, height));
        let stride = width as usize * 4;
        let mut pixels = vec![0; stride * height as usize];
        // First sideways, then down. For a big photo that's much faster than both at once.
        let (mut line, mut sums) = (vec![0.0f32; stride], vec![0.0f32; stride]);
        for (row, target) in rows.iter().zip(pixels.chunks_exact_mut(stride)) {
            sums.fill(0.0);
            for &(y, weight) in row {
                let source = &self.pixels[y * self.w as usize * 4..][..self.w as usize * 4];
                line.fill(0.0);
                for (column, sum) in columns.iter().zip(line.chunks_exact_mut(4)) {
                    for &(x, part) in column {
                        sum.iter_mut().zip(&source[x * 4..]).for_each(|(sum, value)| *sum += *value as f32 * part);
                    }
                }
                sums.iter_mut().zip(&line).for_each(|(sum, value)| *sum += value * weight);
            }
            target.iter_mut().zip(&sums).for_each(|(to, sum)| *to = sum.round().clamp(0.0, 255.0) as u8);
        }
        Self { w: width, h: height, pixels }
    }

    fn scaled(&self, size: u32) -> Self {
        if size >= self.w || size == 0 || self.w != self.h { self.clone() } else { self.resized(size, size) }
    }

    fn pixmap(&self) -> Option<Pixmap> {
        Pixmap::from_vec(self.pixels.clone(), IntSize::from_wh(self.w, self.h)?)
    }
}

/// The wallpapers that come with GNOME have this format.
fn decode_jxl(data: &[u8]) -> Option<image::RgbaImage> {
    let picture = jxl_oxide::JxlImage::builder().read(std::io::Cursor::new(data)).ok()?;
    let frame = picture.render_frame(0).ok()?;
    let mut stream = frame.stream();
    let (w, h, channels) = (stream.width(), stream.height(), stream.channels() as usize);
    if channels == 0 {
        return None;
    }
    let mut values = vec![0.0f32; w as usize * h as usize * channels];
    stream.write_to_buffer(&mut values);
    let byte = |value: f32| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    let pixels = values.chunks_exact(channels).flat_map(|c| match c {
        [gray] => [byte(*gray), byte(*gray), byte(*gray), 255],
        [gray, alpha] => [byte(*gray), byte(*gray), byte(*gray), byte(*alpha)],
        [r, g, b] => [byte(*r), byte(*g), byte(*b), 255],
        [r, g, b, alpha, ..] => [byte(*r), byte(*g), byte(*b), byte(*alpha)],
        [] => [0; 4],
    });
    image::RgbaImage::from_raw(w, h, pixels.collect())
}

// Text

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Normal,
    Bold,
}

/// The letters, and where each one is.
#[derive(Clone)]
pub struct Text {
    /// The glyph, and how far down its line stands.
    glyphs: Rc<Vec<(LayoutGlyph, f32)>>,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy)]
pub struct TextStyle {
    pub font: Font,
    pub size: f32,
    /// 1 is a single line that ends in "…" if it doesn't fit. 0 means as many as it takes.
    pub lines: u32,
    /// 0 leaves it to the font.
    pub line_height: f32,
}

impl TextStyle {
    pub fn one(font: Font, size: f32) -> Self {
        Self { font, size, lines: 1, line_height: 0.0 }
    }

    pub fn many(font: Font, size: f32, lines: u32) -> Self {
        Self { font, size, lines, line_height: (size * 1.36).round() }
    }
}

type TextKey = (String, Font, u32, u32, u32, u32);

struct Fonts {
    system: FontSystem,
    glyphs: SwashCache,
    /// Which fonts have colors.
    colorful: HashMap<fontdb::ID, bool>,
    emoji: HashMap<CacheKey, Option<Rc<emoji::Glyph>>>,
    /// Pages are laid out again on every frame, mostly with the same texts.
    texts: HashMap<TextKey, Text>,
    family: &'static str,
    emoji_family: Option<&'static str>,
}

thread_local! {
    static FONTS: RefCell<Fonts> = RefCell::new(Fonts::new());
}

/// How high a line is, and where the letters stand in it. Segoe UI and Selawik both have these numbers.
const LINE: f32 = 1.33;
const BASELINE: f32 = 1.079;

/// The fonts that have emoji in color, best known first.
const EMOJI_FONTS: [&str; 8] = ["Noto Color Emoji", "Twemoji", "Twitter Color Emoji", "JoyPixels", "OpenMoji", "Blobmoji", "Segoe UI Emoji", "Apple Color Emoji"];

impl Fonts {
    fn new() -> Self {
        let mut db = fontdb::Database::new();
        // Made by Microsoft with the same measurements as Segoe UI, so texts are as wide as on Windows.
        for font in [&include_bytes!("../assets/fonts/selawk.ttf")[..], include_bytes!("../assets/fonts/selawksb.ttf")] {
            db.load_font_data(font.to_vec());
        }
        db.load_system_fonts();
        let has = |name: &&str| db.faces().any(|f| f.families.iter().any(|(family, _)| family == name));
        // Somebody who has the real one wants it.
        let family = ["Segoe UI Variable Text", "Segoe UI"].into_iter().find(has).unwrap_or("Selawik");
        let emoji_family = EMOJI_FONTS.into_iter().find(has);
        let locale = crate::desktop::language();
        let system = FontSystem::new_with_locale_and_db(locale, db);
        Self { system, glyphs: SwashCache::new(), colorful: HashMap::new(), emoji: HashMap::new(), texts: HashMap::new(), family, emoji_family }
    }

    fn lay_out(&mut self, content: &str, style: TextStyle, width: f32) -> Text {
        let (line, baseline) = if style.line_height > 0.0 { (style.line_height, style.line_height * 0.78) } else { (style.size * LINE, style.size * BASELINE) };
        let content = content.replace('\r', "");
        let joined = content.replace('\n', " ");
        let paragraphs: Vec<&str> = if style.lines == 1 { vec![&joined] } else { content.split('\n').collect() };
        let most = if style.lines == 0 { usize::MAX } else { style.lines as usize };
        let (mut glyphs, mut used, mut widest) = (vec![], 0, 0.0f32);
        for (i, paragraph) in paragraphs.iter().enumerate() {
            if used >= most {
                break;
            }
            let mut lines = self.paragraph(paragraph, style, width, most - used);
            // The last line that fits also has to say that there's more below it.
            if used + lines.len() >= most && i + 1 < paragraphs.len() {
                lines = self.paragraph(&format!("{paragraph}…"), style, width, most - used);
            }
            for (row, (line_width, line_glyphs)) in lines.iter().enumerate() {
                widest = widest.max(*line_width);
                let down = (used + row) as f32 * line + baseline;
                glyphs.extend(line_glyphs.iter().map(|g| (g.clone(), down)));
            }
            used += lines.len().max(1);
        }
        Text { glyphs: Rc::new(glyphs), w: widest.min(width).ceil(), h: (used.max(1) as f32 * line).ceil() }
    }

    /// The lines of a text without line breaks: how wide each one is, and its glyphs.
    fn paragraph(&mut self, content: &str, style: TextStyle, width: f32, most: usize) -> Vec<(f32, Vec<LayoutGlyph>)> {
        let mut buffer = Buffer::new_empty(Metrics::new(style.size, style.size * LINE));
        buffer.set_wrap(if style.lines == 1 { Wrap::None } else { Wrap::WordOrGlyph });
        if most != usize::MAX {
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(most)));
        }
        buffer.set_size(Some(width), None);
        let weight = if style.font == Font::Bold { Weight::SEMIBOLD } else { Weight::NORMAL };
        let normal = Attrs::new().family(Family::Name(self.family)).weight(weight).cache_key_flags(CacheKeyFlags::DISABLE_HINTING);
        let spans = emoji_spans(content).into_iter().map(|(part, is_emoji)| match self.emoji_family {
            Some(family) if is_emoji => (part, normal.clone().family(Family::Name(family)).weight(Weight::NORMAL)),
            _ => (part, normal.clone()),
        });
        buffer.set_rich_text(spans, &normal, Shaping::Advanced, Some(Align::Left));
        buffer.shape_until_scroll(&mut self.system, false);
        let line = |(row, run): (usize, cosmic_text::LayoutRun)| {
            let mut glyphs = run.glyphs.to_vec();
            // A space that doesn't fit any more comes down with the next word. It mustn't push it aside.
            let spaces = if row == 0 { 0 } else { glyphs.iter().take_while(|g| run.text[g.start..g.end].trim().is_empty()).count() };
            let before: f32 = glyphs.drain(..spaces).map(|g| g.w).sum();
            glyphs.iter_mut().for_each(|g| g.x -= before);
            (run.line_w - before, glyphs)
        };
        buffer.layout_runs().take(most).enumerate().map(line).collect()
    }

    /// Nothing if it's a normal letter.
    fn emoji(&mut self, mut key: CacheKey) -> Option<Option<Rc<emoji::Glyph>>> {
        let system = &mut self.system;
        if !*self.colorful.entry(key.font_id).or_insert_with(|| emoji::has_color(system, &key)) {
            return None;
        }
        // They stand on whole pixels.
        (key.x_bin, key.y_bin) = (cosmic_text::SubpixelBin::Zero, cosmic_text::SubpixelBin::Zero);
        if self.emoji.len() > 400 {
            self.emoji.clear();
        }
        let glyph = self.emoji.entry(key).or_insert_with(|| emoji::draw(system, &key).map(Rc::new));
        Some(glyph.clone())
    }
}

/// Splits a text where emoji begin and end. Otherwise a heart would come from the first font that has a
/// black one.
fn emoji_spans(content: &str) -> Vec<(&str, bool)> {
    let mut spans: Vec<(usize, usize, bool)> = vec![];
    for (start, cluster) in content.grapheme_indices(true) {
        let (end, is_emoji) = (start + cluster.len(), emoji::is_emoji(cluster));
        match spans.last_mut() {
            Some(last) if last.2 == is_emoji => last.1 = end,
            _ => spans.push((start, end, is_emoji)),
        }
    }
    spans.into_iter().map(|(start, end, is_emoji)| (&content[start..end], is_emoji)).collect()
}

pub fn text(content: &str, style: TextStyle, width: f32) -> Text {
    let width = width.max(1.0);
    let key = (content.to_owned(), style.font, style.size.to_bits(), style.lines, style.line_height.to_bits(), width.to_bits());
    FONTS.with_borrow_mut(|fonts| {
        if let Some(text) = fonts.texts.get(&key) {
            return text.clone();
        }
        let text = fonts.lay_out(content, style, width);
        if fonts.texts.len() > 800 {
            fonts.texts.clear();
        }
        fonts.texts.insert(key, text.clone());
        text
    })
}

/// Where the caret can be in a line: before which byte, and how far from the left. For text fields.
pub fn carets(content: &str, size: f32) -> Vec<(usize, f32)> {
    let whole = text(content, TextStyle::one(Font::Normal, size), 100_000.0);
    let mut places = vec![];
    for (start, cluster) in content.grapheme_indices(true) {
        // Several letters can be one glyph, and one letter can be several.
        let inside = whole.glyphs.iter().map(|(g, _)| g).filter(|g| g.start <= start && start < g.end);
        let along = |g: &LayoutGlyph| (start - g.start) as f32 / (g.end - g.start).max(1) as f32;
        let x = inside.map(|g| if g.level.is_rtl() { g.x + g.w * (1.0 - along(g)) } else { g.x + g.w * along(g) }).reduce(f32::min);
        places.push((start, x.unwrap_or_else(|| places.last().map_or(0.0, |(_, x)| *x))));
        debug_assert!(!cluster.is_empty());
    }
    let end = whole.glyphs.iter().map(|(g, _)| g).max_by_key(|g| g.end).map_or(0.0, |g| if g.level.is_rtl() { g.x } else { g.x + g.w });
    places.push((content.len(), end));
    places
}

// Canvas

/// A part of the picture in whole pixels. Nothing is drawn outside.
#[derive(Clone, Copy)]
struct Clip {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

pub struct Canvas {
    pixels: RefCell<Pixmap>,
    clip: Cell<Clip>,
    pub scale: f32,
    pub color_emoji: bool,
}

pub type Bitmap = Rc<Pixmap>;

impl Canvas {
    fn new(pixels: Pixmap, scale: f32, color_emoji: bool) -> Self {
        let clip = Clip { left: 0, top: 0, right: pixels.width() as i32, bottom: pixels.height() as i32 };
        Self { pixels: RefCell::new(pixels), clip: Cell::new(clip), scale, color_emoji }
    }

    /// Hands out the rows that may change, and how units become pixels in them.
    fn paint(&self, work: impl FnOnce(&mut PixmapMut, Transform, Option<&Mask>)) {
        let clip = self.clip.get();
        if clip.right <= clip.left || clip.bottom <= clip.top {
            return;
        }
        let mut pixels = self.pixels.borrow_mut();
        let (w, rows) = (pixels.width(), (clip.bottom - clip.top) as u32);
        let stride = w as usize * 4;
        let part = &mut pixels.data_mut()[clip.top as usize * stride..clip.bottom as usize * stride];
        let Some(mut part) = PixmapMut::from_bytes(part, w, rows) else { return };
        // Mostly only rows are left out, and that needs no mask.
        let mask = if clip.left > 0 || clip.right < w as i32 { Mask::new(w, rows) } else { None };
        let mask = mask.map(|mut mask| {
            mask.data_mut().chunks_exact_mut(w as usize).for_each(|row| row[clip.left as usize..clip.right as usize].fill(255));
            mask
        });
        work(&mut part, Transform::from_scale(self.scale, self.scale).post_translate(0.0, -clip.top as f32), mask.as_ref());
    }

    fn fill_path(&self, path: &tiny_skia::Path, paint: &Paint, rule: FillRule) {
        self.paint(|pixels, place, mask| pixels.fill_path(path, paint, rule, place, mask));
    }

    fn stroke_path(&self, path: &tiny_skia::Path, paint: &Paint, stroke: &Stroke) {
        self.paint(|pixels, place, mask| pixels.stroke_path(path, paint, stroke, place, mask));
    }

    pub fn fill(&self, rect: Rect, radius: f32, color: Color) {
        if color >> 24 == 0 {
            return;
        }
        if let Some(path) = rounded(rect, radius) {
            self.fill_path(&path, &paint_with(Shader::SolidColor(swapped(color))), FillRule::Winding);
        }
    }

    /// A line of this width along the inside of the edge.
    pub fn stroke(&self, rect: Rect, radius: f32, width: f32, color: Color) {
        let Some(path) = rounded(rect.grow(-width / 2.0), radius - width / 2.0) else { return };
        self.stroke_path(&path, &paint_with(Shader::SolidColor(swapped(color))), &Stroke { width, ..Default::default() });
    }

    pub fn circle(&self, x: f32, y: f32, radius: f32, color: Color) {
        self.fill(Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, color);
    }

    fn gradient(stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) -> Option<Paint<'static>> {
        let stops = stops.iter().map(|(position, color)| GradientStop::new(*position, swapped(*color))).collect();
        LinearGradient::new(Point::from_xy(from.0, from.1), Point::from_xy(to.0, to.1), stops, SpreadMode::Pad, Transform::identity()).map(paint_with)
    }

    pub fn fill_gradient(&self, rect: Rect, radius: f32, stops: &[(f32, Color)]) {
        if let (Some(paint), Some(path)) = (Self::gradient(stops, (rect.x, rect.y), (rect.x, rect.bottom())), rounded(rect, radius)) {
            self.fill_path(&path, &paint, FillRule::Winding);
        }
    }

    pub fn stroke_gradient(&self, rect: Rect, radius: f32, stops: &[(f32, Color)]) {
        if let (Some(paint), Some(path)) = (Self::gradient(stops, (rect.x, rect.y), (rect.right(), rect.bottom())), rounded(rect.grow(-0.5), radius - 0.5)) {
            self.stroke_path(&path, &paint, &Stroke { width: 1.0, ..Default::default() });
        }
    }

    /// Soft layers around the rectangle, leaving out the inside.
    pub fn shadow(&self, rect: Rect, radius: f32, color: Color) {
        let paint = paint_with(Shader::SolidColor(swapped(color)));
        for layer in 1..=6 {
            let spread = layer as f32 * 1.5;
            let mut ring = PathBuilder::new();
            add_rounded(&mut ring, rect.grow(spread).moved(0.0, spread.min(3.0)), radius + spread);
            add_rounded(&mut ring, rect, radius);
            if let Some(ring) = ring.finish() {
                self.fill_path(&ring, &paint, FillRule::EvenOdd);
            }
        }
    }

    pub fn text(&self, text: &Text, x: f32, y: f32, color: Color) {
        if color >> 24 == 0 {
            return;
        }
        // On whole pixels it's sharper.
        let (left, top) = ((x * self.scale).round(), (y * self.scale).round());
        FONTS.with_borrow_mut(|fonts| {
            if fonts.glyphs.image_cache.len() > 3000 {
                fonts.glyphs.image_cache.clear();
            }
            for (glyph, down) in text.glyphs.iter() {
                let placed = glyph.physical((left, 0.0), self.scale);
                let baseline = placed.y + (top + down * self.scale).round() as i32;
                if let Some(emoji) = fonts.emoji(placed.cache_key) {
                    if let Some(emoji) = emoji {
                        self.blend_emoji(&emoji, placed.x + emoji.left, baseline - emoji.top, color);
                    }
                    continue;
                }
                let Some(image) = fonts.glyphs.get_image(&mut fonts.system, placed.cache_key) else { continue };
                if image.content == SwashContent::Mask {
                    let place = image.placement;
                    self.blend_mask(&image.data, place.width as i32, place.height as i32, placed.x + place.left, baseline - place.top, color);
                }
            }
        });
    }

    /// The part of a small picture that's inside the clip, as its first and last column and row.
    fn visible(&self, w: i32, h: i32, left: i32, top: i32) -> Option<(i32, i32, i32, i32)> {
        let clip = self.clip.get();
        let (from_x, from_y) = ((clip.left - left).max(0), (clip.top - top).max(0));
        let (to_x, to_y) = ((clip.right - left).min(w), (clip.bottom - top).min(h));
        (from_x < to_x && from_y < to_y).then_some((from_x, from_y, to_x, to_y))
    }

    fn blend_mask(&self, mask: &[u8], w: i32, h: i32, left: i32, top: i32, color: Color) {
        let Some((from_x, from_y, to_x, to_y)) = self.visible(w, h, left, top) else { return };
        let (alpha, strength) = (color >> 24, strength(color));
        let parts = [color & 0xFF, color >> 8 & 0xFF, color >> 16 & 0xFF, 255];
        let mut pixels = self.pixels.borrow_mut();
        let stride = pixels.width() as i32;
        let data = pixels.data_mut();
        for y in from_y..to_y {
            for x in from_x..to_x {
                let cover = strength[mask[(y * w + x) as usize] as usize] as u32 * alpha / 255;
                if cover == 0 {
                    continue;
                }
                let at = (((top + y) * stride + left + x) * 4) as usize;
                for (to, part) in data[at..at + 4].iter_mut().zip(parts) {
                    *to = ((part * cover + *to as u32 * (255 - cover) + 127) / 255) as u8;
                }
            }
        }
    }

    fn blend_emoji(&self, emoji: &emoji::Glyph, left: i32, top: i32, color: Color) {
        let (w, h) = (emoji.pixels.width() as i32, emoji.pixels.height() as i32);
        let Some((from_x, from_y, to_x, to_y)) = self.visible(w, h, left, top) else { return };
        let opacity = color >> 24;
        // Without colors, its light or dark parts are drawn in the color of the text.
        let parts = [color & 0xFF, color >> 8 & 0xFF, color >> 16 & 0xFF];
        let is_dark_text = parts.iter().sum::<u32>() < 384;
        let mut pixels = self.pixels.borrow_mut();
        let stride = pixels.width() as i32;
        let data = pixels.data_mut();
        for y in from_y..to_y {
            for x in from_x..to_x {
                let from = &emoji.pixels.data()[((y * w + x) * 4) as usize..][..4];
                let mut source = [from[0] as u32, from[1] as u32, from[2] as u32, from[3] as u32];
                if source[3] == 0 {
                    continue;
                }
                if !self.color_emoji {
                    let light = (source[0] * 29 + source[1] * 150 + source[2] * 77) / 256;
                    let cover = if is_dark_text { source[3] - light.min(source[3]) } else { light };
                    let cover = (cover + source[3] / 5).min(source[3]);
                    source = [parts[0] * cover / 255, parts[1] * cover / 255, parts[2] * cover / 255, cover];
                }
                let at = (((top + y) * stride + left + x) * 4) as usize;
                let rest = 255 - source[3] * opacity / 255;
                for (to, part) in data[at..at + 4].iter_mut().zip(source) {
                    *to = ((part * opacity + *to as u32 * rest + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    pub fn text_centered(&self, text: &Text, rect: Rect, color: Color) {
        self.text(text, rect.x + (rect.w - text.w) / 2.0, rect.y + (rect.h - text.h) / 2.0, color);
    }

    /// The icons have the numbers that they have in Windows' icon font.
    pub fn icon(&self, glyph: char, size: f32, rect: Rect, color: Color) {
        if color >> 24 == 0 {
            return;
        }
        // It's drawn like a letter, with a little room for its lines.
        let pixels = size * self.scale;
        let side = pixels.ceil() as u32 + 4;
        let (left, top) = (((rect.x + (rect.w - size) / 2.0) * self.scale).round() as i32 - 2, ((rect.y + (rect.h - size) / 2.0) * self.scale).round() as i32 - 2);
        let Some(mut mask) = Mask::new(side, side) else { return };
        let place = Transform::from_scale(pixels / icons::GRID, pixels / icons::GRID).post_translate(2.0, 2.0);
        for (path, line) in icons::paths(glyph) {
            match line {
                Some(width) => {
                    let stroke = Stroke { width, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
                    if let Some(line) = path.stroke(&stroke, pixels / icons::GRID) {
                        mask.fill_path(&line, FillRule::Winding, true, place);
                    }
                }
                None => mask.fill_path(&path, FillRule::EvenOdd, true, place),
            }
        }
        self.blend_mask(mask.data(), side as i32, side as i32, left, top, color);
    }

    pub fn bitmap(&self, picture: &Picture) -> Option<Bitmap> {
        picture.pixmap().map(Rc::new)
    }

    /// Fills the shape with a square picture.
    pub fn picture(&self, picture: &Picture, rect: Rect, radius: f32) {
        let picture = picture.scaled((rect.w * self.scale).round() as u32);
        let Some(bitmap) = picture.pixmap() else { return };
        let scale = rect.w / picture.w as f32;
        self.fill_bitmap(&bitmap, rect, radius, Transform::from_row(scale, 0.0, 0.0, scale, rect.x, rect.y), 1.0);
    }

    /// Shows the part of the bitmap that's behind the shape when the bitmap covers `whole`.
    pub fn window_onto(&self, bitmap: &Bitmap, whole: Rect, rect: Rect, radius: f32, opacity: f32) {
        let place = Transform::from_row(whole.w / bitmap.width() as f32, 0.0, 0.0, whole.h / bitmap.height() as f32, whole.x, whole.y);
        self.fill_bitmap(bitmap, rect, radius, place, opacity);
    }

    fn fill_bitmap(&self, bitmap: &Pixmap, rect: Rect, radius: f32, place: Transform, opacity: f32) {
        let Some(path) = rounded(rect, radius) else { return };
        let shader = Pattern::new(bitmap.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, opacity.clamp(0.0, 1.0), place);
        self.fill_path(&path, &paint_with(shader), FillRule::Winding);
    }

    /// Copies a prepared drawing. `visible` is the height of it to show.
    pub fn stamp(&self, stamp: &Stamp, x: f32, y: f32, scale: f32, visible: f32, opacity: f32) {
        let visible = visible.min(stamp.h);
        if visible <= 0.0 || opacity <= 0.0 {
            return;
        }
        let opacity = opacity.min(1.0);
        let (w, h) = (stamp.pixels.width(), stamp.pixels.height());
        let rows = ((visible * self.scale).round() as u32).clamp(1, h);
        let (left, top) = (x * self.scale, y * self.scale);
        if scale == 1.0 && left.fract() == 0.0 && top.fract() == 0.0 {
            return self.copy(stamp.pixels.data(), w as i32, rows as i32, left as i32, top as i32, opacity);
        }
        let Some(part) = PixmapRef::from_bytes(&stamp.pixels.data()[..w as usize * rows as usize * 4], w, rows) else { return };
        let paint = PixmapPaint { opacity, quality: FilterQuality::Bilinear, ..Default::default() };
        let place = Transform::from_scale(scale / self.scale, scale / self.scale).post_translate(x, y);
        self.paint(|pixels, units, mask| pixels.draw_pixmap(0, 0, part, &paint, place.post_concat(units), mask));
    }

    fn copy(&self, from: &[u8], w: i32, h: i32, left: i32, top: i32, opacity: f32) {
        let Some((from_x, from_y, to_x, to_y)) = self.visible(w, h, left, top) else { return };
        let opacity = (opacity * 256.0) as u32;
        let mut pixels = self.pixels.borrow_mut();
        let stride = pixels.width() as i32;
        let data = pixels.data_mut();
        for y in from_y..to_y {
            let source = &from[((y * w + from_x) * 4) as usize..((y * w + to_x) * 4) as usize];
            let start = (((top + y) * stride + left + from_x) * 4) as usize;
            for (to, from) in data[start..start + source.len()].chunks_exact_mut(4).zip(source.chunks_exact(4)) {
                if from[3] == 0 {
                    continue;
                }
                let rest = 255 - (from[3] as u32 * opacity >> 8);
                for (to, from) in to.iter_mut().zip(from) {
                    *to = ((*from as u32 * opacity >> 8) + (*to as u32 * rest + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// Draws something once so that it can be copied quickly on every frame.
    pub fn prepare(&self, w: f32, h: f32, draw: impl FnOnce(&Canvas)) -> Option<Stamp> {
        // Whole pixels, so that copying it doesn't blur.
        let (w, h) = ((w * self.scale).ceil().max(1.0), (h * self.scale).ceil().max(1.0));
        let canvas = Canvas::new(Pixmap::new(w as u32, h as u32)?, self.scale, self.color_emoji);
        draw(&canvas);
        Some(Stamp { pixels: canvas.pixels.into_inner(), h: h / self.scale })
    }

    pub fn clip(&self, rect: Rect, draw: impl FnOnce()) {
        let before = self.clip.get();
        let pixel = |v: f32| (v * self.scale).round() as i32;
        self.clip.set(Clip {
            left: before.left.max(pixel(rect.x)),
            top: before.top.max(pixel(rect.y)),
            right: before.right.min(pixel(rect.right())),
            bottom: before.bottom.min(pixel(rect.bottom())),
        });
        draw();
        self.clip.set(before);
    }
}

/// How many steps there are between dark and light text.
const SHADES: usize = 16;

/// How much of a pixel's part under a letter counts. Windows makes light text stronger and dark text finer,
/// so both look equally bold. These are its numbers for a gamma of 1.8 and no colors at the edges.
fn strength(color: Color) -> &'static [u8; 256] {
    static TABLES: OnceLock<Vec<[u8; 256]>> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        let table = |shade: usize| {
            let light = shade as f32 / SHADES as f32;
            let contrast = (3.0 - 4.0 * light).clamp(0.0, 1.0);
            std::array::from_fn(|i| {
                let part = i as f32 / 255.0;
                let part = part * (contrast + 1.0) / (part * contrast + 1.0);
                let curve = (0.1469 * light - 0.8911) * part + 1.4644 * light - 0.3234;
                ((part + part * (1.0 - part) * curve).clamp(0.0, 1.0) * 255.0).round() as u8
            })
        };
        (0..=SHADES).map(table).collect()
    });
    let light = ((color >> 16 & 0xFF) + 2 * (color >> 8 & 0xFF) + (color & 0xFF)) as usize;
    &tables[(light * SHADES + 510) / 1020]
}

pub struct Stamp {
    pixels: Pixmap,
    pub h: f32,
}

// Surface

/// The picture of a whole window. It exists only while the window is visible.
pub struct Surface {
    pixels: Pixmap,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        let (w, h) = (w.clamp(1, 16_000), h.clamp(1, 16_000));
        Some(Self { pixels: Pixmap::new(w as u32, h as u32)?, w, h })
    }

    pub fn draw(&mut self, scale: f32, color_emoji: bool, draw: impl FnOnce(&Canvas)) {
        let Some(empty) = Pixmap::new(1, 1) else { return };
        let mut pixels = std::mem::replace(&mut self.pixels, empty);
        pixels.data_mut().fill(0);
        let canvas = Canvas::new(pixels, scale, color_emoji);
        draw(&canvas);
        self.pixels = canvas.pixels.into_inner();
    }

    /// Makes rows more see-through. `opacity` goes from 0 at the first row to 1 at the last, or back.
    pub fn fade_rows(&mut self, from: i32, count: i32, upwards: bool, strength: f32) {
        let stride = self.w as usize * 4;
        for i in 0..count {
            let row = from + i;
            if row < 0 || row >= self.h {
                continue;
            }
            let along = (i as f32 + 0.5) / count as f32;
            let opacity = 1.0 - strength * (1.0 - if upwards { 1.0 - along } else { along });
            let factor = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
            for value in &mut self.pixels.data_mut()[row as usize * stride..][..stride] {
                *value = (*value as u32 * factor >> 8) as u8;
            }
        }
    }

    pub fn pixels(&self) -> &[u8] {
        self.pixels.data()
    }

    /// Its size and pixels, for tests.
    #[cfg(feature = "snapshots")]
    pub fn save(&self, path: &Path) {
        let _ = std::fs::write(path, [&self.w.to_le_bytes(), &self.h.to_le_bytes(), self.pixels()].concat());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_end_in_dots() {
        let wide = text("A long line that never ends", TextStyle::one(Font::Normal, 14.0), 1000.0);
        let short = text("A long line that never ends", TextStyle::one(Font::Normal, 14.0), 80.0);
        assert!(wide.w > 120.0 && short.w <= 80.0 && short.glyphs.len() < wide.glyphs.len());
        assert_eq!(wide.h, short.h);
        let many = |lines| text(&"word ".repeat(60), TextStyle::many(Font::Normal, 14.0, lines), 200.0).h;
        assert_eq!((many(2), many(4)), (38.0, 76.0));
        assert!(many(0) > 100.0);
        assert_eq!(text("one\ntwo\nthree", TextStyle::many(Font::Normal, 14.0, 2), 200.0).h, 38.0);
    }

    #[test]
    fn lines_never_begin_with_a_space() {
        let style = TextStyle { size: 12.0, font: Font::Normal, lines: 0, line_height: 0.0 };
        for width in 60..200 {
            let text = text("Below 100%, windows behind the cards shine through. Text can get harder to read.", style, width as f32);
            let mut rows: Vec<(f32, f32)> = vec![];
            for (glyph, down) in text.glyphs.iter() {
                match rows.last_mut() {
                    Some((row, x)) if row == down => *x = x.min(glyph.x),
                    _ => rows.push((*down, glyph.x)),
                }
            }
            assert!(rows.len() > 1 && rows.iter().all(|(_, x)| x.abs() < 0.01), "at {width}: {rows:?}");
        }
    }

    #[test]
    fn emoji_are_their_own_parts() {
        assert_eq!(emoji_spans("Hi 😀🎉 and ❤️!"), [("Hi ", false), ("😀🎉", true), (" and ", false), ("❤️", true), ("!", false)]);
        assert_eq!(emoji_spans("12:30 – 4 © ✓"), [("12:30 – 4 © ✓", false)]);
    }

    #[test]
    fn carets_go_from_left_to_right() {
        let places = carets("Wide office", 14.0);
        assert_eq!((places.len(), places[0]), (12, (0, 0.0)));
        assert!(places.windows(2).all(|p| p[0].0 < p[1].0 && p[0].1 < p[1].1));
        assert_eq!(carets("", 14.0), [(0, 0.0)]);
    }

    #[test]
    fn fills_whole_pixels() {
        let mut surface = Surface::new(4, 4).unwrap();
        surface.draw(1.0, true, |canvas| {
            canvas.fill(Rect::new(1.0, 1.0, 2.0, 2.0), 0.0, 0xFF112233);
            canvas.clip(Rect::new(0.0, 0.0, 4.0, 1.0), || canvas.fill(Rect::new(0.0, 0.0, 4.0, 4.0), 0.0, 0xFFFFFFFF));
            canvas.clip(Rect::new(0.0, 3.0, 2.0, 1.0), || canvas.fill(Rect::new(0.0, 0.0, 4.0, 4.0), 0.0, 0xFFFF0000));
        });
        let pixel = |x: usize, y: usize| surface.pixels()[(y * 4 + x) * 4..][..4].to_vec();
        assert_eq!((pixel(1, 1), pixel(0, 1)), (vec![0x33, 0x22, 0x11, 255], vec![0; 4]));
        assert_eq!((pixel(3, 0), pixel(1, 3), pixel(3, 3)), (vec![255; 4], vec![0, 0, 255, 255], vec![0; 4]));
    }

    #[test]
    fn pictures_keep_their_colors() {
        let picture = Picture { w: 4, h: 4, pixels: [10, 20, 30, 255].repeat(16) };
        assert!(picture.resized(2, 2).pixels.chunks(4).all(|p| p == [10, 20, 30, 255]));
        assert!(picture.resized(7, 3).pixels.chunks(4).all(|p| p == [10, 20, 30, 255]));
    }
}
