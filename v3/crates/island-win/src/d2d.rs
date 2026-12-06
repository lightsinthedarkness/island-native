use crate::system::to_wide;
use island_core::geometry::RectF;
use island_core::motion::DirtyRegion;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use windows::core::{Interface, Result, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{COLORREF, GENERIC_WRITE, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RadialGradientBrush,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LAYER_PARAMETERS,
    D2D1_LINE_JOIN_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICImagingFactory, WICBitmapCacheOnDemand, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::WindowsAndMessaging::{
    UpdateLayeredWindow, UpdateLayeredWindowIndirect, ULW_ALPHA, UPDATELAYEREDWINDOWINFO,
};

pub fn color_rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

pub fn color_tuple(c: (f32, f32, f32, f32), alpha_mul: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.0.clamp(0.0, 1.0),
        g: c.1.clamp(0.0, 1.0),
        b: c.2.clamp(0.0, 1.0),
        a: (c.3 * alpha_mul).clamp(0.0, 1.0),
    }
}

pub fn color_hex(hex: &str, alpha_mul: f32) -> D2D1_COLOR_F {
    let (r, g, b, a) = island_core::settings::parse_hex_rgba(hex, 1.0);
    D2D1_COLOR_F {
        r,
        g,
        b,
        a: (a * alpha_mul).clamp(0.0, 1.0),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextFormatKey {
    is_icon: bool,
    size_tenths: u32,
    weight: i32,
    align: i32,
    wrap: bool,
    top_align: bool,
}

#[derive(Default)]
struct RtCaches {
    brushes: HashMap<usize, ID2D1SolidColorBrush>,
    bitmaps: HashMap<(usize, u64, usize), ID2D1Bitmap>,
    dynamic_bitmaps: HashMap<(usize, u64, u32, u32), ID2D1Bitmap>,
    radials: HashMap<(usize, [u32; 12]), ID2D1RadialGradientBrush>,
}

impl RtCaches {
    fn invalidate_rt_raw(&mut self, rt_key: usize) {
        self.brushes.remove(&rt_key);
        self.bitmaps.retain(|&(k, _, _), _| k != rt_key);
        self.dynamic_bitmaps.retain(|&(k, _, _, _), _| k != rt_key);
        self.radials.retain(|&(k, _), _| k != rt_key);
    }
}

pub struct D2dContext {
    pub d2d_factory: ID2D1Factory,
    pub dwrite_factory: IDWriteFactory,
    pub wic_factory: IWICImagingFactory,
    pub round_stroke: ID2D1StrokeStyle,
    pub tnum_typography: IDWriteTypography,
    pub ui_font_family: String,
    pub icon_font_family: String,
    format_cache: RefCell<HashMap<TextFormatKey, IDWriteTextFormat>>,
    caches: Rc<RefCell<RtCaches>>,
}

impl D2dContext {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic_factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            };
            let round_stroke = d2d_factory.CreateStrokeStyle(&stroke_props, None)?;

            let tnum_typography = dwrite_factory.CreateTypography()?;
            tnum_typography.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;

            // Pick best installed Windows 11 font family with clean fallback
            let ui_font_family = pick_font(
                &dwrite_factory,
                &["Segoe UI Variable Display", "Segoe UI Variable Text", "Segoe UI"],
            );
            let icon_font_family =
                pick_font(&dwrite_factory, &["Segoe Fluent Icons", "Segoe MDL2 Assets"]);

            Ok(Self {
                d2d_factory,
                dwrite_factory,
                wic_factory,
                round_stroke,
                tnum_typography,
                ui_font_family,
                icon_font_family,
                format_cache: RefCell::new(HashMap::new()),
                caches: Rc::new(RefCell::new(RtCaches::default())),
            })
        }
    }

    pub fn make_text_format(
        &self,
        family: &str,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        align: DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
    ) -> Result<IDWriteTextFormat> {
        let fam_w = to_wide(family);
        let loc_w = to_wide("en-US");
        unsafe {
            let fmt = self.dwrite_factory.CreateTextFormat(
                PCWSTR(fam_w.as_ptr()),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(loc_w.as_ptr()),
            )?;
            fmt.SetTextAlignment(align)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            let ellipsis = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            fmt.SetTrimming(&trimming, &ellipsis)?;
            Ok(fmt)
        }
    }

    fn cached_text_format(
        &self,
        is_icon: bool,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        align: DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
        top_align: bool,
    ) -> Result<IDWriteTextFormat> {
        let key = TextFormatKey {
            is_icon,
            size_tenths: (size.max(4.0) * 10.0).round() as u32,
            weight: weight.0,
            align: align.0,
            wrap,
            top_align,
        };
        if let Some(existing) = self.format_cache.borrow().get(&key) {
            return Ok(existing.clone());
        }
        let fam = if is_icon {
            &self.icon_font_family
        } else {
            &self.ui_font_family
        };
        let fmt = self.make_text_format(fam, size, weight, align, wrap)?;
        if top_align {
            unsafe {
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            }
        }
        let mut cache = self.format_cache.borrow_mut();
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(key, fmt.clone());
        Ok(fmt)
    }

    pub fn ui_format(
        &self,
        size: f32,
        semibold: bool,
        align: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat> {
        let weight = if semibold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_REGULAR
        };
        self.cached_text_format(false, size, weight, align, false, false)
    }

    pub fn ui_medium_format(
        &self,
        size: f32,
        align: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat> {
        self.cached_text_format(false, size, DWRITE_FONT_WEIGHT_MEDIUM, align, false, false)
    }

    pub fn icon_format(&self, size: f32) -> Result<IDWriteTextFormat> {
        self.cached_text_format(
            true,
            size,
            DWRITE_FONT_WEIGHT_REGULAR,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
            false,
        )
    }

    /// Evict cached per-RT COM resources so recycled heap addresses never alias stale state.
    pub fn invalidate_rt(&self, rt: &ID2D1RenderTarget) {
        self.caches.borrow_mut().invalidate_rt_raw(rt.as_raw() as usize);
    }

    /// Obtain a reusable `ID2D1SolidColorBrush` for `rt` updated in-place via `SetColor` (zero COM alloc per draw call).
    pub fn solid_brush(
        &self,
        rt: &ID2D1RenderTarget,
        color: D2D1_COLOR_F,
    ) -> Option<ID2D1SolidColorBrush> {
        let rt_key = rt.as_raw() as usize;
        if let Some(existing) = self.caches.borrow().brushes.get(&rt_key) {
            unsafe {
                existing.SetColor(&color);
            }
            return Some(existing.clone());
        }
        let created = unsafe { rt.CreateSolidColorBrush(&color, None).ok()? };
        let mut caches = self.caches.borrow_mut();
        if caches.brushes.len() >= 16 {
            caches.brushes.clear();
        }
        caches.brushes.insert(rt_key, created.clone());
        Some(created)
    }

    /// Fill a 3-stop optical radial gradient ellipse, reusing cached gradient brushes per RT and stop colors.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_radial_ellipse(
        &self,
        rt: &ID2D1RenderTarget,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        inner: D2D1_COLOR_F,
        mid: D2D1_COLOR_F,
        outer: D2D1_COLOR_F,
    ) {
        if !(rx > 0.1 && ry > 0.1) {
            return;
        }
        let max_a = inner.a.max(mid.a).max(outer.a).clamp(0.0, 1.0);
        if max_a <= 0.002 {
            return;
        }
        let inv = 1.0 / max_a;
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        let n_inner = D2D1_COLOR_F { r: inner.r, g: inner.g, b: inner.b, a: (inner.a * inv).clamp(0.0, 1.0) };
        let n_mid = D2D1_COLOR_F { r: mid.r, g: mid.g, b: mid.b, a: (mid.a * inv).clamp(0.0, 1.0) };
        let n_outer = D2D1_COLOR_F { r: outer.r, g: outer.g, b: outer.b, a: (outer.a * inv).clamp(0.0, 1.0) };
        let rt_key = rt.as_raw() as usize;
        // Factor out overall alpha into brush.SetOpacity(max_a) & quantize stops to u8 so animated fades reuse cached brushes!
        let stop_key = [
            q(n_inner.r), q(n_inner.g), q(n_inner.b), q(n_inner.a),
            q(n_mid.r), q(n_mid.g), q(n_mid.b), q(n_mid.a),
            q(n_outer.r), q(n_outer.g), q(n_outer.b), q(n_outer.a),
        ];
        unsafe {
            if let Some(existing) = self.caches.borrow().radials.get(&(rt_key, stop_key)) {
                existing.SetCenter(D2D_POINT_2F { x: cx, y: cy });
                existing.SetRadiusX(rx);
                existing.SetRadiusY(ry);
                existing.SetOpacity(max_a);
                let ell = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: rx,
                    radiusY: ry,
                };
                rt.FillEllipse(&ell, existing);
                return;
            }
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: n_inner },
                D2D1_GRADIENT_STOP { position: 0.45, color: n_mid },
                D2D1_GRADIENT_STOP { position: 1.0, color: n_outer },
            ];
            let Ok(coll) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else {
                return;
            };
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: rx,
                radiusY: ry,
            };
            if let Ok(brush) = rt.CreateRadialGradientBrush(&props, None, &coll) {
                brush.SetOpacity(max_a);
                let ell = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: rx,
                    radiusY: ry,
                };
                rt.FillEllipse(&ell, &brush);
                let mut caches = self.caches.borrow_mut();
                if caches.radials.len() >= 64 {
                    caches.radials.clear();
                }
                caches.radials.insert((rt_key, stop_key), brush);
            }
        }
    }

    /// Draw text with optional tabular figures (`tnum`) and clean ellipsis clipping.
    pub fn draw_text(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        rect: RectF,
        size: f32,
        semibold: bool,
        color: D2D1_COLOR_F,
        align: DWRITE_TEXT_ALIGNMENT,
        tabular: bool,
    ) {
        if text.is_empty() || rect.is_empty() {
            return;
        }
        let Ok(fmt) = self.ui_format(size, semibold, align) else {
            return;
        };
        let Some(brush) = self.solid_brush(rt, color) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            if tabular {
                if let Ok(layout) = self.dwrite_factory.CreateTextLayout(
                    &wide,
                    &fmt,
                    rect.width(),
                    rect.height(),
                ) {
                    let _ = layout.SetTypography(
                        &self.tnum_typography,
                        DWRITE_TEXT_RANGE {
                            startPosition: 0,
                            length: wide.len() as u32,
                        },
                    );
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: rect.left,
                            y: rect.top,
                        },
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                    return;
                }
            }
            let d2d_rect = D2D_RECT_F {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
            rt.DrawText(&wide, &fmt, &d2d_rect, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, Default::default());
        }
    }

    /// Measure single-line text width in DIP (for custom text input caret positioning).
    pub fn measure_text_width(&self, text: &str, size: f32, semibold: bool) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Ok(fmt) = self.ui_format(size, semibold, DWRITE_TEXT_ALIGNMENT_LEADING) else {
            return 0.0;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self
                .dwrite_factory
                .CreateTextLayout(&wide, &fmt, 2000.0, 64.0)
            else {
                return 0.0;
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                m.widthIncludingTrailingWhitespace
            } else {
                0.0
            }
        }
    }

    /// Draw wrapped multi-line text top-aligned inside `rect` with clean ellipsis clipping.
    pub fn draw_text_wrapped(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        rect: RectF,
        size: f32,
        semibold: bool,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() || rect.is_empty() {
            return;
        }
        let weight = if semibold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_REGULAR
        };
        let Ok(fmt) = self.cached_text_format(
            false,
            size,
            weight,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            true,
            true,
        ) else {
            return;
        };
        let Some(brush) = self.solid_brush(rt, color) else {
            return;
        };
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let d2d_rect = D2D_RECT_F {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
            rt.DrawText(
                &wide,
                &fmt,
                &d2d_rect,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                Default::default(),
            );
        }
    }

    /// Decode PNG/JPEG bytes via WIC into a D2D bitmap without inserting into the shared LRU cache.
    /// Ideal for large transient backdrops (e.g. fullscreen Lock Screen) where the caller owns the
    /// `ID2D1Bitmap` and frees the raw PNG byte buffer immediately after decode.
    pub fn decode_bitmap_once(&self, rt: &ID2D1RenderTarget, bytes: &[u8]) -> Option<ID2D1Bitmap> {
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let stream = self.wic_factory.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = self
                .wic_factory
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let conv = self.wic_factory.CreateFormatConverter().ok()?;
            conv.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            rt.CreateBitmapFromWicBitmap(&conv, None).ok()
        }
    }

    /// Decode PNG/JPEG bytes via WIC into a D2D bitmap for `rt` with bounded LRU-style caching.
    pub fn decode_bitmap(&self, rt: &ID2D1RenderTarget, bytes: &[u8]) -> Option<ID2D1Bitmap> {
        if bytes.is_empty() {
            return None;
        }
        let rt_key = rt.as_raw() as usize;
        let hash = fnv1a_bytes(bytes);
        let cache_key = (rt_key, hash, bytes.len());
        if let Some(existing) = self.caches.borrow().bitmaps.get(&cache_key) {
            return Some(existing.clone());
        }
        let bmp = self.decode_bitmap_once(rt, bytes)?;
        let mut caches = self.caches.borrow_mut();
        if caches.bitmaps.len() >= 48 {
            caches.bitmaps.clear();
        }
        caches.bitmaps.insert(cache_key, bmp.clone());
        Some(bmp)
    }

    /// Decode an encoded image asset (PNG/JPEG) once into a CPU premultiplied 32bpp BGRA buffer `(w, h, pbgra)`.
    pub fn decode_pbgra_pixels(&self, bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let stream = self.wic_factory.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = self
                .wic_factory
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let conv = self.wic_factory.CreateFormatConverter().ok()?;
            conv.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            let mut w = 0u32;
            let mut h = 0u32;
            conv.GetSize(&mut w, &mut h).ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            let pitch = w.checked_mul(4)?;
            let total = (pitch as usize).checked_mul(h as usize)?;
            let mut buf = vec![0u8; total];
            conv.CopyPixels(std::ptr::null(), pitch, &mut buf).ok()?;
            Some((w, h, buf))
        }
    }

    /// Upload or in-place update (`CopyFromMemory`) a cached per-RT `ID2D1Bitmap` from premultiplied 32bpp BGRA pixels.
    pub fn upload_dynamic_pbgra_bitmap(
        &self,
        rt: &ID2D1RenderTarget,
        id: u64,
        w: u32,
        h: u32,
        pbgra: &[u8],
    ) -> Option<ID2D1Bitmap> {
        let pitch = w.checked_mul(4)?;
        let expected = (pitch as usize).checked_mul(h as usize)?;
        if w == 0 || h == 0 || pbgra.len() < expected {
            return None;
        }
        let rt_key = rt.as_raw() as usize;
        let cache_key = (rt_key, id, w, h);
        unsafe {
            if let Some(existing) = self.caches.borrow().dynamic_bitmaps.get(&cache_key) {
                existing
                    .CopyFromMemory(None, pbgra.as_ptr() as *const _, pitch)
                    .ok()?;
                return Some(existing.clone());
            }
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let bmp = rt
                .CreateBitmap(
                    D2D_SIZE_U { width: w, height: h },
                    Some(pbgra.as_ptr() as *const _),
                    pitch,
                    &props,
                )
                .ok()?;
            let mut caches = self.caches.borrow_mut();
            if caches.dynamic_bitmaps.len() >= 24 {
                caches.dynamic_bitmaps.clear();
            }
            caches.dynamic_bitmaps.insert(cache_key, bmp.clone());
            Some(bmp)
        }
    }

    /// Draw a decoded D2D bitmap clipped cleanly inside a rounded rectangle.
    pub fn draw_rounded_bitmap(
        &self,
        rt: &ID2D1RenderTarget,
        bmp: &ID2D1Bitmap,
        rect: RectF,
        radius: f32,
        opacity: f32,
    ) {
        unsafe {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left,
                    top: rect.top,
                    right: rect.right,
                    bottom: rect.bottom,
                },
                radiusX: radius,
                radiusY: radius,
            };
            let Ok(geo) = self.d2d_factory.CreateRoundedRectangleGeometry(&rr) else {
                return;
            };
            let Ok(layer) = rt.CreateLayer(None) else {
                return;
            };
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: rr.rect,
                geometricMask: std::mem::ManuallyDrop::new(Some(geo.into())),
                maskAntialiasMode: Default::default(),
                maskTransform: windows::Foundation::Numerics::Matrix3x2::identity(),
                opacity: opacity.clamp(0.0, 1.0),
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: Default::default(),
            };
            rt.PushLayer(&params, &layer);
            rt.DrawBitmap(
                bmp,
                Some(&rr.rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            rt.PopLayer();
            // Drop ManuallyDrop field cleanly
            let mut params = params;
            std::mem::ManuallyDrop::drop(&mut params.geometricMask);
            std::mem::ManuallyDrop::drop(&mut params.opacityBrush);
        }
    }

    /// Draw a single Segoe Fluent Icons / MDL2 glyph centered inside `rect`.
    pub fn draw_glyph(
        &self,
        rt: &ID2D1RenderTarget,
        glyph: &str,
        rect: RectF,
        size: f32,
        color: D2D1_COLOR_F,
    ) {
        if let Ok(fmt) = self.icon_format(size) {
            if let Some(brush) = self.solid_brush(rt, color) {
                let wide: Vec<u16> = glyph.encode_utf16().collect();
                unsafe {
                    let d2d_rect = D2D_RECT_F {
                        left: rect.left,
                        top: rect.top,
                        right: rect.right,
                        bottom: rect.bottom,
                    };
                    rt.DrawText(
                        &wide,
                        &fmt,
                        &d2d_rect,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        Default::default(),
                    );
                }
            }
        }
    }

    /// Render a frame directly to an offscreen software WIC bitmap and encode as PNG.
    pub fn render_to_png<F>(&self, path: &Path, width_dip: u32, height_dip: u32, dpi_scale: f32, draw: F) -> Result<()>
    where
        F: FnOnce(&ID2D1RenderTarget, &D2dContext),
    {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let px_w = ((width_dip as f32) * dpi_scale).round().max(1.0) as u32;
        let px_h = ((height_dip as f32) * dpi_scale).round().max(1.0) as u32;
        unsafe {
            let wic_bmp = self.wic_factory.CreateBitmap(
                px_w,
                px_h,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnDemand,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * dpi_scale,
                dpiY: 96.0 * dpi_scale,
                ..Default::default()
            };
            let rt = self
                .d2d_factory
                .CreateWicBitmapRenderTarget(&wic_bmp, &props)?;
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            draw(&rt, self);
            rt.EndDraw(None, None)?;
            self.invalidate_rt(&rt);

            let stream = self.wic_factory.CreateStream()?;
            let wide_path = to_wide(&path.to_string_lossy());
            stream.InitializeFromFilename(PCWSTR(wide_path.as_ptr()), GENERIC_WRITE.0)?;
            let encoder = self
                .wic_factory
                .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            let mut props_bag = None;
            encoder.CreateNewFrame(&mut frame, &mut props_bag)?;
            let frame = frame.unwrap();
            frame.Initialize(None)?;
            frame.SetSize(px_w, px_h)?;
            let mut fmt = GUID_WICPixelFormat32bppPBGRA;
            frame.SetPixelFormat(&mut fmt)?;
            frame.WriteSource(&wic_bmp, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()?;
            Ok(())
        }
    }
}

fn pick_font(dwrite: &IDWriteFactory, candidates: &[&str]) -> String {
    unsafe {
        if let Ok(mut coll) = {
            let mut c = None;
            dwrite.GetSystemFontCollection(&mut c, false).map(|_| c)
        } {
            if let Some(collection) = coll.take() {
                for &name in candidates {
                    let w = to_wide(name);
                    let mut idx = 0u32;
                    let mut exists = windows::Win32::Foundation::BOOL(0);
                    if collection
                        .FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut exists)
                        .is_ok()
                        && exists.as_bool()
                    {
                        return name.to_string();
                    }
                }
            }
        }
    }
    candidates.last().copied().unwrap_or("Segoe UI").to_string()
}

/// Premultiplied 32bpp DIB section + Software Direct2D DC Render Target for `UpdateLayeredWindow`.
pub struct LayeredSurface {
    dc_target: ID2D1DCRenderTarget,
    caches: Rc<RefCell<RtCaches>>,
    mem_dc: HDC,
    dib: HBITMAP,
    old_obj: HGDIOBJ,
    px_width: i32,
    px_height: i32,
    dpi_scale: f32,
    has_frame: bool,
    last_global_alpha: u8,
    last_win_pos_px: (i32, i32),
}

impl LayeredSurface {
    pub fn new(ctx: &D2dContext, width_dip: u32, height_dip: u32, dpi_scale: f32) -> Result<Self> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * dpi_scale,
            dpiY: 96.0 * dpi_scale,
            ..Default::default()
        };
        let dc_target = unsafe { ctx.d2d_factory.CreateDCRenderTarget(&props)? };
        let mut s = Self {
            dc_target,
            caches: Rc::clone(&ctx.caches),
            mem_dc: HDC::default(),
            dib: HBITMAP::default(),
            old_obj: HGDIOBJ::default(),
            px_width: 0,
            px_height: 0,
            dpi_scale,
            has_frame: false,
            last_global_alpha: 255,
            last_win_pos_px: (i32::MIN, i32::MIN),
        };
        s.ensure_size(width_dip, height_dip, dpi_scale)?;
        Ok(s)
    }

    pub fn ensure_size(&mut self, width_dip: u32, height_dip: u32, dpi_scale: f32) -> Result<()> {
        let px_w = ((width_dip as f32) * dpi_scale).round().max(1.0) as i32;
        let px_h = ((height_dip as f32) * dpi_scale).round().max(1.0) as i32;
        if px_w == self.px_width
            && px_h == self.px_height
            && (dpi_scale - self.dpi_scale).abs() < 0.001
            && !self.mem_dc.0.is_null()
        {
            return Ok(());
        }
        self.destroy_gdi();
        self.has_frame = false;
        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.0.is_null() {
                return Err(windows::core::Error::from_win32());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: px_w,
                    biHeight: -px_h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let dib = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(mem_dc);
                    return Err(e);
                }
            };
            let old_obj = SelectObject(mem_dc, dib);
            self.dc_target.SetDpi(96.0 * dpi_scale, 96.0 * dpi_scale);
            self.mem_dc = mem_dc;
            self.dib = dib;
            self.old_obj = old_obj;
            self.px_width = px_w;
            self.px_height = px_h;
            self.dpi_scale = dpi_scale;
        }
        Ok(())
    }

    /// Binds DC, executes `draw`, and presents via `UpdateLayeredWindow(ULW_ALPHA)`.
    pub fn render_and_present<F>(
        &mut self,
        hwnd: HWND,
        win_x_px: i32,
        win_y_px: i32,
        global_alpha: u8,
        ctx: &D2dContext,
        draw: F,
    ) -> Result<()>
    where
        F: FnOnce(&ID2D1RenderTarget, &D2dContext),
    {
        self.render_dirty_and_present(hwnd, win_x_px, win_y_px, global_alpha, None, ctx, draw)
    }

    /// Renders either the full surface or only `dirty` (DIP coordinates) when prior pixels are valid,
    /// then presents via `UpdateLayeredWindowIndirect` (`prcDirty`) for partial updates.
    #[allow(clippy::too_many_arguments)]
    pub fn render_dirty_and_present<F>(
        &mut self,
        hwnd: HWND,
        win_x_px: i32,
        win_y_px: i32,
        global_alpha: u8,
        dirty: Option<&DirtyRegion>,
        ctx: &D2dContext,
        draw: F,
    ) -> Result<()>
    where
        F: FnOnce(&ID2D1RenderTarget, &D2dContext),
    {
        let sc = self.dpi_scale.max(0.5);
        let same_target_pos =
            self.last_win_pos_px == (win_x_px, win_y_px) && self.last_global_alpha == global_alpha;
        let partial_px: Option<(D2D_RECT_F, RECT)> = if self.has_frame && same_target_pos {
            dirty.and_then(|d| d.bounds()).and_then(|b| {
                let x0 = ((b.x0 as f32 * sc).floor() as i32 - 1).clamp(0, self.px_width);
                let y0 = ((b.y0 as f32 * sc).floor() as i32 - 1).clamp(0, self.px_height);
                let x1 = ((b.x1 as f32 * sc).ceil() as i32 + 1).clamp(0, self.px_width);
                let y1 = ((b.y1 as f32 * sc).ceil() as i32 + 1).clamp(0, self.px_height);
                let area = ((x1 - x0).max(0) as i64) * ((y1 - y0).max(0) as i64);
                let full_area = (self.px_width.max(1) as i64) * (self.px_height.max(1) as i64);
                if area > 0 && area * 10 < full_area * 7 {
                    let clip_dip = D2D_RECT_F {
                        left: x0 as f32 / sc,
                        top: y0 as f32 / sc,
                        right: x1 as f32 / sc,
                        bottom: y1 as f32 / sc,
                    };
                    Some((
                        clip_dip,
                        RECT {
                            left: x0,
                            top: y0,
                            right: x1,
                            bottom: y1,
                        },
                    ))
                } else {
                    None
                }
            })
        } else {
            None
        };

        unsafe {
            let subrect = RECT {
                left: 0,
                top: 0,
                right: self.px_width,
                bottom: self.px_height,
            };
            self.dc_target.BindDC(self.mem_dc, &subrect)?;
            let rt: ID2D1RenderTarget = self.dc_target.cast()?;
            rt.BeginDraw();
            if let Some((clip_dip, _)) = partial_px {
                rt.PushAxisAlignedClip(&clip_dip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));
                draw(&rt, ctx);
                rt.PopAxisAlignedClip();
            } else {
                rt.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));
                draw(&rt, ctx);
            }
            rt.EndDraw(None, None)?;

            let dst = POINT {
                x: win_x_px,
                y: win_y_px,
            };
            let sz = SIZE {
                cx: self.px_width,
                cy: self.px_height,
            };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: global_alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if let Some((_, dirty_rc)) = partial_px {
                let info = UPDATELAYEREDWINDOWINFO {
                    cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                    hdcDst: HDC::default(),
                    pptDst: &dst,
                    psize: &sz,
                    hdcSrc: self.mem_dc,
                    pptSrc: &src,
                    crKey: COLORREF(0),
                    pblend: &blend,
                    dwFlags: ULW_ALPHA,
                    prcDirty: &dirty_rc,
                };
                if !UpdateLayeredWindowIndirect(hwnd, &info).as_bool() {
                    return Err(windows::core::Error::from_win32());
                }
            } else {
                UpdateLayeredWindow(
                    hwnd,
                    None,
                    Some(&dst),
                    Some(&sz),
                    self.mem_dc,
                    Some(&src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )?;
            }
        }
        self.has_frame = true;
        self.last_global_alpha = global_alpha;
        self.last_win_pos_px = (win_x_px, win_y_px);
        Ok(())
    }

    /// Binds DC and renders into the internal DIB buffer for regular non-layered `BitBlt` windows.
    pub fn render_to_buffer<F>(&mut self, ctx: &D2dContext, draw: F) -> Result<()>
    where
        F: FnOnce(&ID2D1RenderTarget, &D2dContext),
    {
        unsafe {
            let subrect = RECT {
                left: 0,
                top: 0,
                right: self.px_width,
                bottom: self.px_height,
            };
            self.dc_target.BindDC(self.mem_dc, &subrect)?;
            let rt: ID2D1RenderTarget = self.dc_target.cast()?;
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.08,
                g: 0.08,
                b: 0.09,
                a: 1.0,
            }));
            draw(&rt, ctx);
            rt.EndDraw(None, None)?;
        }
        self.has_frame = true;
        Ok(())
    }

    pub fn mem_dc_raw(&self) -> isize {
        self.mem_dc.0 as isize
    }

    pub fn width_px(&self) -> i32 {
        self.px_width
    }

    pub fn height_px(&self) -> i32 {
        self.px_height
    }

    fn destroy_gdi(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() {
                if !self.old_obj.0.is_null() {
                    SelectObject(self.mem_dc, self.old_obj);
                    self.old_obj = HGDIOBJ::default();
                }
                if !self.dib.0.is_null() {
                    let _ = DeleteObject(self.dib);
                    self.dib = HBITMAP::default();
                }
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        if let Ok(rt) = self.dc_target.cast::<ID2D1RenderTarget>() {
            self.caches.borrow_mut().invalidate_rt_raw(rt.as_raw() as usize);
        }
        self.destroy_gdi();
    }
}

// =========================================================================
// Low-level D2D drawing primitives
// =========================================================================

pub fn solid_brush(rt: &ID2D1RenderTarget, color: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(&color, None).ok() }
}

pub fn fill_rounded_rect(rt: &ID2D1RenderTarget, rect: RectF, radius: f32, color: D2D1_COLOR_F) {
    if let Some(brush) = solid_brush(rt, color) {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            rt.FillRoundedRectangle(&rr, &brush);
        }
    }
}

pub fn stroke_rounded_rect(
    rt: &ID2D1RenderTarget,
    rect: RectF,
    radius: f32,
    width: f32,
    color: D2D1_COLOR_F,
) {
    if let Some(brush) = solid_brush(rt, color) {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            rt.DrawRoundedRectangle(&rr, &brush, width, None);
        }
    }
}

pub fn fill_circle(rt: &ID2D1RenderTarget, cx: f32, cy: f32, r: f32, color: D2D1_COLOR_F) {
    if let Some(brush) = solid_brush(rt, color) {
        let ell = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            rt.FillEllipse(&ell, &brush);
        }
    }
}

pub fn fill_ellipse(rt: &ID2D1RenderTarget, cx: f32, cy: f32, rx: f32, ry: f32, color: D2D1_COLOR_F) {
    if let Some(brush) = solid_brush(rt, color) {
        let ell = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: rx,
            radiusY: ry,
        };
        unsafe {
            rt.FillEllipse(&ell, &brush);
        }
    }
}

pub fn stroke_ellipse(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    width: f32,
    color: D2D1_COLOR_F,
) {
    if let Some(brush) = solid_brush(rt, color) {
        let ell = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: rx,
            radiusY: ry,
        };
        unsafe {
            rt.DrawEllipse(&ell, &brush, width, None);
        }
    }
}

pub fn mat_mul(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

pub fn mat_translate(tx: f32, ty: f32) -> Matrix3x2 {
    Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: tx, M32: ty }
}

pub fn mat_scale(sx: f32, sy: f32) -> Matrix3x2 {
    Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: 0.0, M32: 0.0 }
}

pub fn mat_rotate_deg(deg: f32) -> Matrix3x2 {
    let (s, c) = deg.to_radians().sin_cos();
    Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: 0.0, M32: 0.0 }
}

/// Fill an ellipse with a smooth 3-stop radial optical gradient (Gaussian-like soft glow / bokeh).
#[allow(clippy::too_many_arguments)]
pub fn fill_radial_ellipse(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    inner: D2D1_COLOR_F,
    mid: D2D1_COLOR_F,
    outer: D2D1_COLOR_F,
) {
    if !(rx > 0.1 && ry > 0.1) {
        return;
    }
    unsafe {
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: inner },
            D2D1_GRADIENT_STOP { position: 0.45, color: mid },
            D2D1_GRADIENT_STOP { position: 1.0, color: outer },
        ];
        if let Ok(coll) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: rx,
                radiusY: ry,
            };
            if let Ok(brush) = rt.CreateRadialGradientBrush(&props, None, &coll) {
                let ell = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: rx,
                    radiusY: ry,
                };
                rt.FillEllipse(&ell, &brush);
            }
        }
    }
}

pub fn draw_line(
    rt: &ID2D1RenderTarget,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: f32,
    color: D2D1_COLOR_F,
    style: Option<&ID2D1StrokeStyle>,
) {
    if let Some(brush) = solid_brush(rt, color) {
        unsafe {
            rt.DrawLine(
                D2D_POINT_2F { x: x1, y: y1 },
                D2D_POINT_2F { x: x2, y: y2 },
                &brush,
                width,
                style,
            );
        }
    }
}

/// Smooth 10-layer concentric rounded-rect soft shadow (used only for open Dynamic Island states, never Tucked).
pub fn draw_soft_shadow(rt: &ID2D1RenderTarget, rect: RectF, radius: f32, opacity_mul: f32) {
    const LAYERS: [(f32, f32, f32); 10] = [
        (9.5, 5.5, 0.014),
        (8.2, 4.8, 0.018),
        (7.0, 4.1, 0.022),
        (5.8, 3.4, 0.027),
        (4.7, 2.8, 0.032),
        (3.7, 2.2, 0.038),
        (2.8, 1.7, 0.044),
        (2.0, 1.2, 0.050),
        (1.2, 0.7, 0.058),
        (0.5, 0.3, 0.068),
    ];
    for &(spread, y_off, alpha) in &LAYERS {
        let r = RectF::new(
            rect.left - spread,
            rect.top + y_off - spread * 0.35,
            rect.right + spread,
            rect.bottom + y_off + spread * 0.65,
        );
        fill_rounded_rect(rt, r, radius + spread * 0.65, color_rgba(0, 0, 0, alpha * opacity_mul));
    }
}

/// Ensure we can reference DWRITE_TEXT_ALIGNMENT variants cleanly from callers.
pub const ALIGN_LEFT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_LEADING;
pub const ALIGN_CENTER: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_CENTER;
pub const ALIGN_RIGHT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_TRAILING;
pub type TextLayout = IDWriteTextLayout;

fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    // Fast sample-stride for large images (>4KB) + full hash for small icons
    let step = if bytes.len() > 4096 { bytes.len() / 512 } else { 1 };
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += step;
    }
    h ^ (bytes.len() as u64)
}
