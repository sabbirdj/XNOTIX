//! Drawing with Direct2D in software. The graphics card would be faster, but its driver alone takes
//! more memory than this whole program.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use std::cell::OnceCell;
use std::path::Path;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

/// 0xAARRGGBB
pub type Color = u32;

pub fn fade(color: Color, opacity: f32) -> Color {
    let alpha = (color >> 24) as f32 * opacity.clamp(0.0, 1.0);
    (alpha.round() as u32) << 24 | color & 0xFFFFFF
}

fn d2d_color(color: Color) -> D2D1_COLOR_F {
    let part = |shift: u32| (color >> shift & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a: part(24) }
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

    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }

    fn rounded(&self, radius: f32) -> D2D1_ROUNDED_RECT {
        let radius = radius.min(self.w / 2.0).min(self.h / 2.0).max(0.0);
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: radius, radiusY: radius }
    }
}

struct Tools {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
    images: IWICImagingFactory,
    text_font: PCWSTR,
    icon_font: PCWSTR,
}

thread_local! {
    static TOOLS: OnceCell<Tools> = const { OnceCell::new() };
}

fn tools<T>(use_them: impl FnOnce(&Tools) -> T) -> T {
    TOOLS.with(|cell| {
        use_them(cell.get_or_init(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("no DirectWrite");
            let mut fonts = None;
            let _ = write.GetSystemFontCollection(&mut fonts, false);
            let has = |name: PCWSTR| {
                let (mut index, mut exists) = (0, BOOL(0));
                fonts.as_ref().is_some_and(|f| f.FindFamilyName(name, &mut index, &mut exists).is_ok() && exists.as_bool())
            };
            let first = |new: PCWSTR, old: PCWSTR| if has(new) { new } else { old };
            Tools {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("no Direct2D"),
                images: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("no image support"),
                // The first of each pair came with Windows 11.
                text_font: first(w!("Segoe UI Variable Text"), w!("Segoe UI")),
                icon_font: first(w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")),
                write,
            }
        }))
    })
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
        tools(|t| unsafe {
            let stream = t.images.CreateStream().ok()?;
            stream.InitializeFromMemory(data).ok()?;
            let decoder = t.images.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
            read(&t.images, &decoder, width)
        })
    }

    /// The picture, made smaller so that it's this wide.
    pub fn from_file(path: &Path, width: u32) -> Option<Self> {
        let path = crate::win::wide(&path.to_string_lossy());
        tools(|t| unsafe {
            let decoder = t.images.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
            read(&t.images, &decoder, width)
        })
    }

    /// Averages the pixels, which looks better than what Direct2D does for small sizes.
    fn scaled(&self, size: u32) -> Self {
        if size >= self.w || size == 0 || self.w != self.h {
            return self.clone();
        }
        let mut pixels = vec![0; (size * size * 4) as usize];
        let step = self.w as f32 / size as f32;
        // How much each source pixel counts for one target pixel.
        let spans: Vec<Vec<(u32, f32)>> = (0..size)
            .map(|i| {
                let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
                (from as u32..(to.ceil() as u32).min(self.w)).map(|p| (p, (to.min(p as f32 + 1.0) - from.max(p as f32)).max(0.0))).collect()
            })
            .collect();
        for y in 0..size as usize {
            for x in 0..size as usize {
                let mut sum = [0.0; 4];
                for (sy, wy) in &spans[y] {
                    for (sx, wx) in &spans[x] {
                        let at = ((sy * self.w + sx) * 4) as usize;
                        for c in 0..4 {
                            sum[c] += self.pixels[at + c] as f32 * wx * wy;
                        }
                    }
                }
                for c in 0..4 {
                    pixels[(y * size as usize + x) * 4 + c] = (sum[c] / (step * step)).round().min(255.0) as u8;
                }
            }
        }
        Self { w: size, h: size, pixels }
    }
}

unsafe fn read(images: &IWICImagingFactory, decoder: &IWICBitmapDecoder, width: u32) -> Option<Picture> {
    unsafe {
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let height = ((h as u64 * width as u64 / w as u64) as u32).clamp(1, width * 8);
        let scaler = images.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant).ok()?;
        let converter = images.CreateFormatConverter().ok()?;
        converter.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut pixels = vec![0; (width * height * 4) as usize];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels).ok()?;
        Some(Picture { w: width, h: height, pixels })
    }
}

// Text

#[derive(Clone, Copy, PartialEq)]
pub enum Font {
    Normal,
    Bold,
    Icon,
}

#[derive(Clone)]
pub struct Text {
    layout: IDWriteTextLayout,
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

pub fn text(content: &str, style: TextStyle, width: f32) -> Text {
    let characters: Vec<u16> = content.encode_utf16().collect();
    tools(|t| unsafe {
        let font = if style.font == Font::Icon { t.icon_font } else { t.text_font };
        let weight = if style.font == Font::Bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let format = t
            .write
            .CreateTextFormat(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, style.size, w!(""))
            .expect("no text");
        let height = if style.lines > 1 && style.line_height > 0.0 { style.lines as f32 * style.line_height + 1.0 } else { 1e6 };
        let layout = t.write.CreateTextLayout(&characters, &format, width.max(1.0), height).expect("no text");
        if style.lines == 1 {
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        if style.line_height > 0.0 {
            let _ = layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, style.line_height, style.line_height * 0.78);
        }
        if style.lines > 0 {
            if let Ok(dots) = t.write.CreateEllipsisTrimmingSign(&format) {
                let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                let _ = layout.SetTrimming(&trimming, &dots);
            }
        }
        let mut size = DWRITE_TEXT_METRICS::default();
        let _ = layout.GetMetrics(&mut size);
        let least = if style.line_height > 0.0 { style.line_height } else { 0.0 };
        Text { layout, w: size.widthIncludingTrailingWhitespace.min(width).ceil(), h: size.height.min(height - 1.0).max(least).ceil() }
    })
}

// Canvas

pub struct Canvas {
    target: ID2D1RenderTarget,
    pub scale: f32,
    pub color_emoji: bool,
}

pub type Bitmap = ID2D1Bitmap;

impl Canvas {
    fn brush(&self, color: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&d2d_color(color), None) }.ok()
    }

    pub fn fill(&self, rect: Rect, radius: f32, color: Color) {
        if color >> 24 == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(brush) = self.brush(color) else { return };
        unsafe {
            if radius > 0.0 {
                self.target.FillRoundedRectangle(&rect.rounded(radius), &brush);
            } else {
                self.target.FillRectangle(&rect.d2d(), &brush);
            }
        }
    }

    /// A line of this width along the inside of the edge.
    pub fn stroke(&self, rect: Rect, radius: f32, width: f32, color: Color) {
        let Some(brush) = self.brush(color) else { return };
        let inside = rect.grow(-width / 2.0);
        unsafe { self.target.DrawRoundedRectangle(&inside.rounded(radius - width / 2.0), &brush, width, None) };
    }

    pub fn circle(&self, x: f32, y: f32, radius: f32, color: Color) {
        self.fill(Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, color);
    }

    fn gradient(&self, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        let stops: Vec<_> = stops.iter().map(|(position, color)| D2D1_GRADIENT_STOP { position: *position, color: d2d_color(*color) }).collect();
        unsafe {
            let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: from.0, y: from.1 }, endPoint: Vector2 { x: to.0, y: to.1 } };
            self.target.CreateLinearGradientBrush(&ends, None, &stops).ok()
        }
    }

    pub fn fill_gradient(&self, rect: Rect, radius: f32, stops: &[(f32, Color)]) {
        let Some(brush) = self.gradient(stops, (rect.x, rect.y), (rect.x, rect.bottom())) else { return };
        unsafe { self.target.FillRoundedRectangle(&rect.rounded(radius), &brush) };
    }

    pub fn stroke_gradient(&self, rect: Rect, radius: f32, stops: &[(f32, Color)]) {
        let Some(brush) = self.gradient(stops, (rect.x, rect.y), (rect.right(), rect.bottom())) else { return };
        unsafe { self.target.DrawRoundedRectangle(&rect.grow(-0.5).rounded(radius - 0.5), &brush, 1.0, None) };
    }

    /// Soft layers around the rectangle, leaving out the inside.
    pub fn shadow(&self, rect: Rect, radius: f32, color: Color) {
        let Some(brush) = self.brush(color) else { return };
        tools(|t| unsafe {
            let Ok(inside) = t.d2d.CreateRoundedRectangleGeometry(&rect.rounded(radius)) else { return };
            for layer in 1..=6 {
                let spread = layer as f32 * 1.5;
                let outer = rect.grow(spread).moved(0.0, spread.min(3.0));
                let Ok(outer) = t.d2d.CreateRoundedRectangleGeometry(&outer.rounded(radius + spread)) else { return };
                let parts = [Some(outer.into()), Some(inside.cast().unwrap())];
                if let Ok(ring) = t.d2d.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &parts) {
                    self.target.FillGeometry(&ring, &brush, None);
                }
            }
        });
    }

    pub fn text(&self, text: &Text, x: f32, y: f32, color: Color) {
        let Some(brush) = self.brush(color) else { return };
        let options = if self.color_emoji { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT } else { D2D1_DRAW_TEXT_OPTIONS_NONE };
        // On whole pixels it's sharper.
        let snap = |v: f32| (v * self.scale).round() / self.scale;
        unsafe { self.target.DrawTextLayout(Vector2 { x: snap(x), y: snap(y) }, &text.layout, &brush, options) };
    }

    pub fn text_centered(&self, text: &Text, rect: Rect, color: Color) {
        self.text(text, rect.x + (rect.w - text.w) / 2.0, rect.y + (rect.h - text.h) / 2.0, color);
    }

    pub fn icon(&self, glyph: char, size: f32, rect: Rect, color: Color) {
        self.text_centered(&text(&glyph.to_string(), TextStyle::one(Font::Icon, size), 100.0), rect, color);
    }

    pub fn bitmap(&self, picture: &Picture) -> Option<Bitmap> {
        let size = D2D_SIZE_U { width: picture.w, height: picture.h };
        let properties = D2D1_BITMAP_PROPERTIES { pixelFormat: pixel_format(), dpiX: 96.0, dpiY: 96.0 };
        unsafe { self.target.CreateBitmap(size, Some(picture.pixels.as_ptr() as *const _), picture.w * 4, &properties) }.ok()
    }

    /// Fills the shape with a square picture.
    pub fn picture(&self, picture: &Picture, rect: Rect, radius: f32) {
        let picture = picture.scaled((rect.w * self.scale).round() as u32);
        let Some(bitmap) = self.bitmap(&picture) else { return };
        let scale = rect.w / picture.w as f32;
        self.fill_bitmap(&bitmap, rect, radius, Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: rect.x, m32: rect.y }, 1.0);
    }

    /// Shows the part of the bitmap that's behind the shape when the bitmap covers `whole`.
    pub fn window_onto(&self, bitmap: &Bitmap, whole: Rect, rect: Rect, radius: f32, opacity: f32) {
        let size = unsafe { bitmap.GetSize() };
        let place = Matrix3x2 { m11: whole.w / size.width, m12: 0.0, m21: 0.0, m22: whole.h / size.height, m31: whole.x, m32: whole.y };
        self.fill_bitmap(bitmap, rect, radius, place, opacity);
    }

    fn fill_bitmap(&self, bitmap: &Bitmap, rect: Rect, radius: f32, place: Matrix3x2, opacity: f32) {
        let tiling = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        };
        let look = D2D1_BRUSH_PROPERTIES { opacity, transform: place };
        unsafe {
            if let Ok(brush) = self.target.CreateBitmapBrush(bitmap, Some(&tiling), Some(&look)) {
                self.target.FillRoundedRectangle(&rect.rounded(radius), &brush);
            }
        }
    }

    /// Copies a prepared drawing. `visible` is the height of it to show.
    pub fn stamp(&self, stamp: &Stamp, x: f32, y: f32, scale: f32, visible: f32, opacity: f32) {
        let visible = visible.min(stamp.h);
        if visible <= 0.0 || opacity <= 0.0 {
            return;
        }
        let from = Rect::new(0.0, 0.0, stamp.w, visible).d2d();
        let to = Rect::new(x, y, stamp.w * scale, visible * scale).d2d();
        let exact = scale == 1.0 && (x * self.scale).fract() == 0.0 && (y * self.scale).fract() == 0.0;
        let mode = if exact { D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
        unsafe { self.target.DrawBitmap(&stamp.bitmap, Some(&to), opacity.min(1.0), mode, Some(&from)) };
    }

    /// Draws something once so that it can be copied quickly on every frame.
    pub fn prepare(&self, w: f32, h: f32, draw: impl FnOnce(&Canvas)) -> Option<Stamp> {
        unsafe {
            // Whole pixels, so that copying it doesn't blur.
            let (w, h) = ((w * self.scale).ceil().max(1.0) / self.scale, (h * self.scale).ceil().max(1.0) / self.scale);
            let size = D2D_SIZE_F { width: w, height: h };
            let part = self.target.CreateCompatibleRenderTarget(Some(&size), None, Some(&pixel_format()), D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE).ok()?;
            part.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            part.BeginDraw();
            part.Clear(None);
            draw(&Canvas { target: part.cast().ok()?, scale: self.scale, color_emoji: self.color_emoji });
            part.EndDraw(None, None).ok()?;
            Some(Stamp { bitmap: part.GetBitmap().ok()?, w, h })
        }
    }

    pub fn clip(&self, rect: Rect, draw: impl FnOnce()) {
        unsafe { self.target.PushAxisAlignedClip(&rect.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
        draw();
        unsafe { self.target.PopAxisAlignedClip() };
    }
}

pub struct Stamp {
    bitmap: Bitmap,
    pub w: f32,
    pub h: f32,
}

fn pixel_format() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }
}

// Surface

/// The picture of a whole window. It exists only while the window is visible.
pub struct Surface {
    memory: HDC,
    dib: HBITMAP,
    original: HGDIOBJ,
    bits: *mut u8,
    target: ID2D1DCRenderTarget,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        let (w, h) = (w.max(1), h.max(1));
        let properties = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: pixel_format(), ..Default::default() };
        unsafe {
            let target = tools(|t| t.d2d.CreateDCRenderTarget(&properties))?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let dib = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let memory = CreateCompatibleDC(None);
            let original = SelectObject(memory, dib.into());
            Ok(Self { memory, dib, original, bits: bits as *mut u8, target, w, h })
        }
    }

    pub fn draw(&self, scale: f32, color_emoji: bool, draw: impl FnOnce(&Canvas)) -> Result<()> {
        unsafe {
            self.target.BindDC(self.memory, &RECT { left: 0, top: 0, right: self.w, bottom: self.h })?;
            self.target.SetDpi(96.0 * scale, 96.0 * scale);
            self.target.BeginDraw();
            self.target.Clear(None);
            draw(&Canvas { target: self.target.cast()?, scale, color_emoji });
            self.target.EndDraw(None, None)
        }
    }

    /// Makes rows more see-through. `opacity` goes from 0 at the first row to 1 at the last, or back.
    pub fn fade_rows(&mut self, from: i32, count: i32, upwards: bool, strength: f32) {
        for i in 0..count {
            let row = from + i;
            if row < 0 || row >= self.h {
                continue;
            }
            let along = (i as f32 + 0.5) / count as f32;
            let opacity = 1.0 - strength * (1.0 - if upwards { 1.0 - along } else { along });
            let factor = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
            let stride = self.w as usize * 4;
            let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits.add(row as usize * stride), stride) };
            for value in pixels {
                *value = (*value as u32 * factor >> 8) as u8;
            }
        }
    }

    /// Puts the picture on the screen. Windows passes clicks through where it's fully transparent.
    pub fn show_layered(&self, window: HWND, x: i32, y: i32) -> Result<()> {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        unsafe {
            let _ = GdiFlush();
            UpdateLayeredWindow(
                window,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: self.w, cy: self.h }),
                Some(self.memory),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    /// Its size and pixels, for tests.
    #[cfg(feature = "snapshots")]
    pub fn save(&self, path: &Path) {
        let pixels = unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) };
        let _ = std::fs::write(path, [&self.w.to_le_bytes(), &self.h.to_le_bytes(), pixels].concat());
    }

    /// Copies the picture into a normal window.
    pub fn paint(&self, to: HDC) {
        let _ = unsafe { BitBlt(to, 0, 0, self.w, self.h, Some(self.memory), 0, 0, SRCCOPY) };
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory, self.original);
            let _ = DeleteObject(self.dib.into());
            let _ = DeleteDC(self.memory);
        }
    }
}
