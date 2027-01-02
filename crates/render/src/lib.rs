pub mod callout_text;
pub mod cursor_atlas;

pub const MAX_PRIVACY_MASKS: usize = 4;
pub const MAX_ANNOTATIONS: usize = 4;

pub const PRELUDE_WEB: &str = include_str!("../../../shaders/prelude_web.wgsl");
pub const PRELUDE_NATIVE: &str = include_str!("../../../shaders/prelude_native.wgsl");
pub const COMMON_COMPOSITOR: &str = include_str!("../../../shaders/common/compositor.wgsl");

pub const DEFAULT_RCAS_SHARPNESS: f32 = 0.35;

pub const ONE_TO_ONE_EPSILON: f32 = 1e-4;

pub fn assemble_shader(prelude: &str, common: &str) -> String {
    format!("{prelude}\n{common}")
}

pub fn srgb_to_linear_channel(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn parse_hex_color_linear(hex: &str) -> [f32; 3] {
    let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    let (r, g, b) = if s.len() == 6 {
        let Ok(r) = u8::from_str_radix(&s[0..2], 16) else {
            return [0.0, 0.0, 0.0];
        };
        let Ok(g) = u8::from_str_radix(&s[2..4], 16) else {
            return [0.0, 0.0, 0.0];
        };
        let Ok(b) = u8::from_str_radix(&s[4..6], 16) else {
            return [0.0, 0.0, 0.0];
        };
        (r, g, b)
    } else if s.len() == 3 {
        let Ok(r) = u8::from_str_radix(&s[0..1], 16) else {
            return [0.0, 0.0, 0.0];
        };
        let Ok(g) = u8::from_str_radix(&s[1..2], 16) else {
            return [0.0, 0.0, 0.0];
        };
        let Ok(b) = u8::from_str_radix(&s[2..3], 16) else {
            return [0.0, 0.0, 0.0];
        };
        (r * 17, g * 17, b * 17)
    } else {
        return [0.0, 0.0, 0.0];
    };
    [
        srgb_to_linear_channel(r as f32 / 255.0),
        srgb_to_linear_channel(g as f32 / 255.0),
        srgb_to_linear_channel(b as f32 / 255.0),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum UpscaleMode {
    #[default]
    CatmullRom = 0,

    Fsr1Easu = 1,

    Fsr1EasuRcas = 2,
}

impl UpscaleMode {
    pub fn as_f32(self) -> f32 {
        match self {
            Self::CatmullRom => 0.0,
            Self::Fsr1Easu => 1.0,
            Self::Fsr1EasuRcas => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum BackgroundKind {
    #[default]
    Solid = 0,
    Gradient = 1,
    Image = 2,
}

impl BackgroundKind {
    pub fn as_f32(self) -> f32 {
        match self {
            Self::Solid => 0.0,
            Self::Gradient => 1.0,
            Self::Image => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearGradientStop {
    pub rgb: [f32; 3],
    pub offset: f32,
}

impl Default for LinearGradientStop {
    fn default() -> Self {
        Self {
            rgb: [0.0, 0.0, 0.0],
            offset: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackgroundParams {
    pub kind: BackgroundKind,

    pub angle_deg: f32,

    pub stops: [LinearGradientStop; 4],
    pub stop_count: u8,

    pub image_width: u32,
    pub image_height: u32,
    pub image_max_mip: u32,
}

impl Default for BackgroundParams {
    fn default() -> Self {
        Self {
            kind: BackgroundKind::Solid,
            angle_deg: 135.0,
            stops: [LinearGradientStop::default(); 4],
            stop_count: 1,
            image_width: 1,
            image_height: 1,
            image_max_mip: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShadowParams {
    pub blur_px: f32,
    pub opacity: f32,
    pub offset_y_px: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum ClickEffectStyle {
    #[default]
    Ripple = 0,
    DoubleRing = 1,
    Spotlight = 2,
    Burst = 3,
}

impl ClickEffectStyle {
    pub fn as_f32(self) -> f32 {
        match self {
            Self::Ripple => 0.0,
            Self::DoubleRing => 1.0,
            Self::Spotlight => 2.0,
            Self::Burst => 3.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorOverlayParams {
    pub src_x: f32,
    pub src_y: f32,

    pub base_size_src_px: f32,

    pub scale: f32,

    pub alpha: f32,

    pub hotspot_norm_x: f32,
    pub hotspot_norm_y: f32,

    pub uv_rect: [f32; 4],

    pub is_premultiplied: bool,

    pub keep_size_constant_on_zoom: bool,

    pub sway_rad: f32,

    pub vel_src_x: f32,

    pub vel_src_y: f32,

    pub motion_blur_strength: f32,
}

impl Default for CursorOverlayParams {
    fn default() -> Self {
        Self {
            src_x: 0.0,
            src_y: 0.0,
            base_size_src_px: cursor_atlas::VECTOR_CURSOR_VIEWBOX_PX,
            scale: 1.0,
            alpha: 0.0,
            hotspot_norm_x: 0.0,
            hotspot_norm_y: 0.0,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            is_premultiplied: true,
            keep_size_constant_on_zoom: true,
            sway_rad: 0.0,
            vel_src_x: 0.0,
            vel_src_y: 0.0,
            motion_blur_strength: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RippleOverlayParams {
    pub src_x: f32,
    pub src_y: f32,

    pub radius_src_px: f32,

    pub alpha: f32,

    pub style: ClickEffectStyle,

    pub color_linear: [f32; 3],

    pub progress: f32,
}

impl Default for RippleOverlayParams {
    fn default() -> Self {
        Self {
            src_x: 0.0,
            src_y: 0.0,
            radius_src_px: 0.0,
            alpha: 0.0,
            style: ClickEffectStyle::Ripple,
            color_linear: [1.0, 1.0, 1.0],
            progress: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResamplingRegime {
    DownscaleMipCatmullRom,

    StaticOneToOnePoint,

    UpscaleCatmullRom,

    UpscaleFsr1Easu,

    UpscaleFsr1EasuRcas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum AspectRatioPreset {
    #[default]
    Auto = 0,
    Ratio16x9 = 1,
    Ratio9x16 = 2,
    Ratio1x1 = 3,
    Ratio4x5 = 4,
    Ratio4x3 = 5,
}

fn align_even_min_16(v: f64) -> u32 {
    let rounded = (v.round().max(16.0)) as u32;
    (rounded & !1).max(16)
}

pub fn resolve_aspect_dimensions(
    preset: AspectRatioPreset,
    base_w: u32,
    base_h: u32,
) -> (u32, u32) {
    let w = base_w.max(16);
    let h = base_h.max(16);
    let ref_short = w.min(h) as f64;
    match preset {
        AspectRatioPreset::Auto => ((w & !1).max(16), (h & !1).max(16)),
        AspectRatioPreset::Ratio16x9 => (
            align_even_min_16(ref_short * 16.0 / 9.0),
            align_even_min_16(ref_short),
        ),
        AspectRatioPreset::Ratio9x16 => (
            align_even_min_16(ref_short),
            align_even_min_16(ref_short * 16.0 / 9.0),
        ),
        AspectRatioPreset::Ratio1x1 => (align_even_min_16(ref_short), align_even_min_16(ref_short)),
        AspectRatioPreset::Ratio4x5 => (
            align_even_min_16(ref_short),
            align_even_min_16(ref_short * 5.0 / 4.0),
        ),
        AspectRatioPreset::Ratio4x3 => (
            align_even_min_16(ref_short * 4.0 / 3.0),
            align_even_min_16(ref_short),
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum DeviceFrameKind {
    #[default]
    None = 0,
    WindowDark = 1,
    WindowLight = 2,
    Browser = 3,
    Phone = 4,
}

impl DeviceFrameKind {
    pub fn as_f32(self) -> f32 {
        self as u8 as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SourceCropNorm {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

pub fn compute_cropped_source_rect(
    src_w: u32,
    src_h: u32,
    crop: SourceCropNorm,
) -> (f32, f32, f32, f32) {
    let w = src_w.max(16) as f32;
    let h = src_h.max(16) as f32;
    let mut left = if crop.left.is_finite() {
        crop.left.clamp(0.0, 0.9)
    } else {
        0.0
    };
    let mut right = if crop.right.is_finite() {
        crop.right.clamp(0.0, 0.9)
    } else {
        0.0
    };
    let mut top = if crop.top.is_finite() {
        crop.top.clamp(0.0, 0.9)
    } else {
        0.0
    };
    let mut bottom = if crop.bottom.is_finite() {
        crop.bottom.clamp(0.0, 0.9)
    } else {
        0.0
    };
    let max_sum_x = (1.0 - 16.0 / w).clamp(0.0, 0.99);
    let sum_x = left + right;
    if sum_x > max_sum_x && sum_x > 1e-6 {
        let scale = max_sum_x / sum_x;
        left *= scale;
        right *= scale;
    }
    let max_sum_y = (1.0 - 16.0 / h).clamp(0.0, 0.99);
    let sum_y = top + bottom;
    if sum_y > max_sum_y && sum_y > 1e-6 {
        let scale = max_sum_y / sum_y;
        top *= scale;
        bottom *= scale;
    }
    let x0 = (left * w).round().clamp(0.0, w - 16.0);
    let y0 = (top * h).round().clamp(0.0, h - 16.0);
    let cw = (w - x0 - (right * w).round()).clamp(16.0, w - x0);
    let ch = (h - y0 - (bottom * h).round()).clamp(16.0, h - y0);
    (x0, y0, cw, ch)
}

pub fn compute_cropped_lossless_zoom_limit(
    capture_w: u32,
    capture_h: u32,
    crop: SourceCropNorm,
    output_w: u32,
    output_h: u32,
) -> f32 {
    if output_w == 0 || output_h == 0 {
        return 1.0;
    }
    let (_, _, eff_w, eff_h) = compute_cropped_source_rect(capture_w, capture_h, crop);
    (eff_w / output_w as f32)
        .min(eff_h / output_h as f32)
        .max(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PaddingInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl PaddingInsets {
    pub fn uniform(p: f32) -> Self {
        Self {
            top: p,
            right: p,
            bottom: p,
            left: p,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum PrivacyMaskKind {
    #[default]
    None = 0,
    Pixelate = 1,
    Blur = 2,
    Solid = 3,
}

impl PrivacyMaskKind {
    pub fn as_f32(self) -> f32 {
        self as u8 as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrivacyMaskOverlayParams {
    pub kind: PrivacyMaskKind,
    /// Normalized `[x, y, width, height]` in source coordinates (`0..=1`).
    pub norm_rect: [f32; 4],
    pub strength_px: f32,
    pub corner_radius_px: f32,
    pub color_linear: [f32; 3],
}

impl Default for PrivacyMaskOverlayParams {
    fn default() -> Self {
        Self {
            kind: PrivacyMaskKind::None,
            norm_rect: [0.0; 4],
            strength_px: 18.0,
            corner_radius_px: 8.0,
            color_linear: [0.01, 0.01, 0.012],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum AnnotationKind {
    #[default]
    None = 0,
    Arrow = 1,
    Box = 2,
    Callout = 3,
}

impl AnnotationKind {
    pub fn as_f32(self) -> f32 {
        self as u8 as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnnotationOverlayParams {
    pub kind: AnnotationKind,
    pub norm_p0: [f32; 2],
    pub norm_p1: [f32; 2],
    pub stroke_width_px: f32,
    pub color_linear: [f32; 3],
    pub opacity: f32,
}

impl Default for AnnotationOverlayParams {
    fn default() -> Self {
        Self {
            kind: AnnotationKind::None,
            norm_p0: [0.0; 2],
            norm_p1: [0.0; 2],
            stroke_width_px: 4.0,
            color_linear: [1.0, 1.0, 1.0],
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum WebcamShape {
    #[default]
    None = 0,
    Circle = 1,
    RoundedRect = 2,
    Square = 3,
}

impl WebcamShape {
    pub fn as_f32(self) -> f32 {
        self as u8 as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum WebcamZoomBehavior {
    Keep = 0,
    #[default]
    Shrink = 1,
    Dodge = 2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebcamOverlayParams {
    pub enabled: bool,
    pub shape: WebcamShape,
    pub pos_x: f32,
    pub pos_y: f32,
    pub size_ratio: f32,
    pub corner_radius_px: f32,
    pub mirror_x: bool,
    pub crop_zoom: f32,
    pub border_width_px: f32,
    pub border_color_linear: [f32; 3],
    pub shadow_opacity: f32,
    pub zoom_behavior: WebcamZoomBehavior,
    pub shrink_scale: f32,
}

impl Default for WebcamOverlayParams {
    fn default() -> Self {
        Self {
            enabled: false,
            shape: WebcamShape::Circle,
            pos_x: 0.88,
            pos_y: 0.84,
            size_ratio: 0.22,
            corner_radius_px: 18.0,
            mirror_x: true,
            crop_zoom: 1.0,
            border_width_px: 2.0,
            border_color_linear: [1.0, 1.0, 1.0],
            shadow_opacity: 0.45,
            zoom_behavior: WebcamZoomBehavior::Shrink,
            shrink_scale: 0.65,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositorParams {
    pub src_width: u32,
    pub src_height: u32,
    pub out_width: u32,
    pub out_height: u32,
    pub zoom_scale: f32,

    pub center_norm_x: f32,

    pub center_norm_y: f32,

    pub padding_px: f32,

    pub padding_sides: Option<PaddingInsets>,

    pub crop: SourceCropNorm,

    pub device_frame: DeviceFrameKind,

    pub corner_radius_px: f32,

    pub shadow: ShadowParams,

    pub background: BackgroundParams,

    pub cursor: CursorOverlayParams,

    pub ripple: RippleOverlayParams,

    pub privacy_masks: [PrivacyMaskOverlayParams; MAX_PRIVACY_MASKS],

    pub privacy_mask_count: u8,

    pub annotations: [AnnotationOverlayParams; MAX_ANNOTATIONS],

    pub annotation_count: u8,

    pub has_callout_overlay_tex: bool,

    pub webcam: WebcamOverlayParams,

    pub is_static: bool,

    pub max_mip: u32,

    pub upscale_mode: UpscaleMode,

    pub rcas_sharpness: f32,
}

impl Default for CompositorParams {
    fn default() -> Self {
        Self {
            src_width: 1920,
            src_height: 1080,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 1.0,
            center_norm_x: 0.5,
            center_norm_y: 0.5,
            padding_px: 0.0,
            padding_sides: None,
            crop: SourceCropNorm::default(),
            device_frame: DeviceFrameKind::None,
            corner_radius_px: 0.0,
            shadow: ShadowParams::default(),
            background: BackgroundParams::default(),
            cursor: CursorOverlayParams::default(),
            ripple: RippleOverlayParams::default(),
            privacy_masks: [PrivacyMaskOverlayParams::default(); MAX_PRIVACY_MASKS],
            privacy_mask_count: 0,
            annotations: [AnnotationOverlayParams::default(); MAX_ANNOTATIONS],
            annotation_count: 0,
            has_callout_overlay_tex: false,
            webcam: WebcamOverlayParams::default(),
            is_static: true,
            max_mip: 0,
            upscale_mode: UpscaleMode::CatmullRom,
            rcas_sharpness: DEFAULT_RCAS_SHARPNESS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct CompositorUniforms {
    pub dims: [f32; 4],
    pub content_rect: [f32; 4],
    pub xform_row0: [f32; 4],
    pub xform_row1: [f32; 4],
    pub flags: [f32; 4],
    pub frame_style: [f32; 4],
    pub bg_params: [f32; 4],
    pub bg_img_dims: [f32; 4],
    pub bg_stop0: [f32; 4],
    pub bg_stop1: [f32; 4],
    pub bg_stop2: [f32; 4],
    pub bg_stop3: [f32; 4],
    pub cursor_rect: [f32; 4],
    pub cursor_uv: [f32; 4],
    pub cursor_style: [f32; 4],
    pub ripple_params: [f32; 4],
    pub ripple_color: [f32; 4],
    pub cursor_motion: [f32; 4],
    pub device_frame: [f32; 4],
    pub overlay_counts: [f32; 4],
    pub mask_rects: [[f32; 4]; MAX_PRIVACY_MASKS],
    pub mask_styles: [[f32; 4]; MAX_PRIVACY_MASKS],
    pub mask_colors: [[f32; 4]; MAX_PRIVACY_MASKS],
    pub annot_geom: [[f32; 4]; MAX_ANNOTATIONS],
    pub annot_style: [[f32; 4]; MAX_ANNOTATIONS],
    pub annot_color: [[f32; 4]; MAX_ANNOTATIONS],
    pub webcam_rect: [f32; 4],
    pub webcam_style: [f32; 4],
    pub webcam_border: [f32; 4],
}

impl CompositorUniforms {
    pub const BYTE_SIZE: usize = 752;

    pub fn to_f32_array(&self) -> [f32; 188] {
        let mut out = [0.0f32; 188];
        let header: [[f32; 4]; 20] = [
            self.dims,
            self.content_rect,
            self.xform_row0,
            self.xform_row1,
            self.flags,
            self.frame_style,
            self.bg_params,
            self.bg_img_dims,
            self.bg_stop0,
            self.bg_stop1,
            self.bg_stop2,
            self.bg_stop3,
            self.cursor_rect,
            self.cursor_uv,
            self.cursor_style,
            self.ripple_params,
            self.ripple_color,
            self.cursor_motion,
            self.device_frame,
            self.overlay_counts,
        ];
        for (i, row) in header.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(row);
        }
        let mut cursor = 80usize;
        for group in [
            &self.mask_rects,
            &self.mask_styles,
            &self.mask_colors,
            &self.annot_geom,
            &self.annot_style,
            &self.annot_color,
        ] {
            for row in group {
                out[cursor..cursor + 4].copy_from_slice(row);
                cursor += 4;
            }
        }
        out[176..180].copy_from_slice(&self.webcam_rect);
        out[180..184].copy_from_slice(&self.webcam_style);
        out[184..188].copy_from_slice(&self.webcam_border);
        out
    }

    pub fn map_output_pixel_to_source(&self, out_x: f32, out_y: f32) -> (f32, f32) {
        let px = out_x + 0.5;
        let py = out_y + 0.5;
        let sx = self.xform_row0[0] * px + self.xform_row0[1] * py + self.xform_row0[2];
        let sy = self.xform_row1[0] * px + self.xform_row1[1] * py + self.xform_row1[2];
        (sx, sy)
    }

    pub fn map_source_to_output(&self, src_x: f32, src_y: f32) -> (f32, f32) {
        let sx = self.xform_row0[0].max(1e-6);
        let sy = self.xform_row1[1].max(1e-6);
        let tx = self.xform_row0[2];
        let ty = self.xform_row1[2];
        ((src_x - tx) / sx, (src_y - ty) / sy)
    }

    pub fn sample_ratio(&self) -> (f32, f32) {
        (self.xform_row0[3], self.xform_row1[3])
    }

    pub fn regime(&self) -> ResamplingRegime {
        classify_resampling_regime(
            self.xform_row0[3],
            self.xform_row1[3],
            self.flags[0] > 0.5,
            self.flags[2],
            self.flags[3],
        )
    }

    pub fn needs_rcas_pass(&self) -> bool {
        self.regime() == ResamplingRegime::UpscaleFsr1EasuRcas
    }
}

pub fn compute_lossless_zoom_limit(
    capture_w: u32,
    capture_h: u32,
    output_w: u32,
    output_h: u32,
) -> f32 {
    if output_w == 0 || output_h == 0 {
        return 1.0;
    }
    let rx = capture_w as f32 / output_w as f32;
    let ry = capture_h as f32 / output_h as f32;
    rx.min(ry).max(0.0)
}

pub fn classify_resampling_regime(
    sx: f32,
    sy: f32,
    is_static: bool,
    upscale_mode_f32: f32,
    rcas_sharpness: f32,
) -> ResamplingRegime {
    let is_one_to_one =
        (sx - 1.0).abs() < ONE_TO_ONE_EPSILON && (sy - 1.0).abs() < ONE_TO_ONE_EPSILON;
    if is_static && is_one_to_one {
        return ResamplingRegime::StaticOneToOnePoint;
    }
    if sx.min(sy) < 1.0 - ONE_TO_ONE_EPSILON {
        if upscale_mode_f32 >= 1.5 && rcas_sharpness > 1e-4 {
            return ResamplingRegime::UpscaleFsr1EasuRcas;
        }
        if upscale_mode_f32 >= 0.5 {
            return ResamplingRegime::UpscaleFsr1Easu;
        }
        return ResamplingRegime::UpscaleCatmullRom;
    }
    ResamplingRegime::DownscaleMipCatmullRom
}

pub fn compute_compositor_uniforms(params: CompositorParams) -> CompositorUniforms {
    let src_w = params.src_width.max(1) as f32;
    let src_h = params.src_height.max(1) as f32;
    let out_w = params.out_width.max(1) as f32;
    let out_h = params.out_height.max(1) as f32;

    let (crop_x0, crop_y0, eff_w, eff_h) =
        compute_cropped_source_rect(params.src_width, params.src_height, params.crop);

    let insets = params
        .padding_sides
        .unwrap_or_else(|| PaddingInsets::uniform(params.padding_px));
    let mut pad_l = insets.left.max(0.0);
    let mut pad_r = insets.right.max(0.0);
    let mut pad_t = insets.top.max(0.0);
    let mut pad_b = insets.bottom.max(0.0);

    let max_pad_x = (out_w - 16.0).max(0.0);
    let sum_pad_x = pad_l + pad_r;
    if sum_pad_x > max_pad_x && sum_pad_x > 1e-5 {
        let s = max_pad_x / sum_pad_x;
        pad_l *= s;
        pad_r *= s;
    }
    let max_pad_y = (out_h - 16.0).max(0.0);
    let sum_pad_y = pad_t + pad_b;
    if sum_pad_y > max_pad_y && sum_pad_y > 1e-5 {
        let s = max_pad_y / sum_pad_y;
        pad_t *= s;
        pad_b *= s;
    }

    let box_w = (out_w - pad_l - pad_r).max(16.0);
    let box_h = (out_h - pad_t - pad_b).max(16.0);

    let (chrome_bar_px, bezel_px) = match params.device_frame {
        DeviceFrameKind::None => (0.0, 0.0),
        DeviceFrameKind::WindowDark | DeviceFrameKind::WindowLight => {
            ((box_h * 0.038).clamp(24.0, 44.0).round(), 1.0)
        }
        DeviceFrameKind::Browser => ((box_h * 0.046).clamp(30.0, 52.0).round(), 1.0),
        DeviceFrameKind::Phone => (0.0, (box_w.min(box_h) * 0.028).clamp(10.0, 24.0).round()),
    };

    let avail_w = (box_w - 2.0 * bezel_px).max(1.0);
    let avail_h = (box_h - chrome_bar_px - 2.0 * bezel_px).max(1.0);

    let fit_scale = (avail_w / eff_w).min(avail_h / eff_h);
    let content_w = (eff_w * fit_scale).round().clamp(1.0, out_w);
    let content_h = (eff_h * fit_scale).round().clamp(1.0, out_h);
    let frame_w = content_w + 2.0 * bezel_px;
    let frame_h = content_h + chrome_bar_px + 2.0 * bezel_px;
    let frame_x = (pad_l + (box_w - frame_w) * 0.5).floor();
    let frame_y = (pad_t + (box_h - frame_h) * 0.5).floor();
    let content_x = frame_x + bezel_px;
    let content_y = frame_y + bezel_px + chrome_bar_px;

    let zoom = if params.zoom_scale.is_finite() {
        params.zoom_scale.max(1.0)
    } else {
        1.0
    };
    let vis_w = eff_w / zoom;
    let vis_h = eff_h / zoom;
    let sx = vis_w / content_w;
    let sy = vis_h / content_h;

    let cx = params.center_norm_x.clamp(0.0, 1.0) * src_w;
    let cy = params.center_norm_y.clamp(0.0, 1.0) * src_h;
    let max_rel_x = (eff_w - vis_w).max(0.0);
    let max_rel_y = (eff_h - vis_h).max(0.0);
    let raw_rel_x = (cx - crop_x0 - vis_w * 0.5).clamp(0.0, max_rel_x);
    let raw_rel_y = (cy - crop_y0 - vis_h * 0.5).clamp(0.0, max_rel_y);

    let (rel_x, rel_y) = if params.is_static {
        let snap_axis = |raw: f32, s: f32, max_c: f32| -> f32 {
            if (s - 1.0).abs() < ONE_TO_ONE_EPSILON {
                raw.round().clamp(0.0, max_c.floor())
            } else {
                ((raw / s).round() * s).clamp(0.0, max_c)
            }
        };
        (
            snap_axis(raw_rel_x, sx, max_rel_x),
            snap_axis(raw_rel_y, sy, max_rel_y),
        )
    } else {
        (raw_rel_x, raw_rel_y)
    };

    let view_x = crop_x0 + rel_x;
    let view_y = crop_y0 + rel_y;
    let tx = view_x - content_x * sx;
    let ty = view_y - content_y * sy;

    let sharpness = if params.rcas_sharpness.is_finite() {
        params.rcas_sharpness.clamp(0.0, 1.0)
    } else {
        DEFAULT_RCAS_SHARPNESS
    };

    let corner_radius = params
        .corner_radius_px
        .clamp(0.0, content_w.min(content_h) * 0.5);
    let shadow_blur = params.shadow.blur_px.max(0.0);
    let shadow_opacity = params.shadow.opacity.clamp(0.0, 1.0);
    let shadow_offset_y = if params.shadow.offset_y_px.is_finite() {
        params.shadow.offset_y_px
    } else {
        0.0
    };

    let bg = params.background;
    let stop_count = bg.stop_count.clamp(1, 4) as f32;
    let pack_stop =
        |s: LinearGradientStop| [s.rgb[0], s.rgb[1], s.rgb[2], s.offset.clamp(0.0, 1.0)];

    let inv_sx = 1.0 / sx.max(1e-6);
    let inv_sy = 1.0 / sy.max(1e-6);
    let cursor_out_x = (params.cursor.src_x - tx) * inv_sx;
    let cursor_out_y = (params.cursor.src_y - ty) * inv_sy;
    let cursor_size_src = params.cursor.base_size_src_px.max(0.0) * params.cursor.scale.max(0.0);
    let (cursor_draw_w, cursor_draw_h) = if params.cursor.keep_size_constant_on_zoom {
        (
            cursor_size_src * (content_w / eff_w),
            cursor_size_src * (content_h / eff_h),
        )
    } else {
        (cursor_size_src * inv_sx, cursor_size_src * inv_sy)
    };
    let cursor_draw_x = cursor_out_x - params.cursor.hotspot_norm_x * cursor_draw_w;
    let cursor_draw_y = cursor_out_y - params.cursor.hotspot_norm_y * cursor_draw_h;

    let vel_out_x = params.cursor.vel_src_x * inv_sx;
    let vel_out_y = params.cursor.vel_src_y * inv_sy;

    let ripple_out_x = (params.ripple.src_x - tx) * inv_sx;
    let ripple_out_y = (params.ripple.src_y - ty) * inv_sy;
    let ripple_radius_out = params.ripple.radius_src_px.max(0.0) * 0.5 * (inv_sx + inv_sy);

    let mask_count = usize::from(params.privacy_mask_count).min(MAX_PRIVACY_MASKS);
    let mut mask_rects = [[0.0f32; 4]; MAX_PRIVACY_MASKS];
    let mut mask_styles = [[0.0f32; 4]; MAX_PRIVACY_MASKS];
    let mut mask_colors = [[0.0f32; 4]; MAX_PRIVACY_MASKS];
    for (i, m) in params.privacy_masks.iter().take(mask_count).enumerate() {
        let mx = m.norm_rect[0].clamp(0.0, 1.0);
        let my = m.norm_rect[1].clamp(0.0, 1.0);
        let mw = m.norm_rect[2].clamp(0.0, 1.0 - mx);
        let mh = m.norm_rect[3].clamp(0.0, 1.0 - my);
        let x0 = mx * src_w;
        let y0 = my * src_h;
        let x1 = (mx + mw) * src_w;
        let y1 = (my + mh) * src_h;
        mask_rects[i] = [x0, y0, x1, y1];
        mask_styles[i] = [
            m.kind.as_f32(),
            m.strength_px.clamp(2.0, 64.0),
            m.corner_radius_px.clamp(0.0, 64.0),
            0.0,
        ];
        mask_colors[i] = [
            m.color_linear[0].clamp(0.0, 1.0),
            m.color_linear[1].clamp(0.0, 1.0),
            m.color_linear[2].clamp(0.0, 1.0),
            1.0,
        ];
    }

    let annot_count = usize::from(params.annotation_count).min(MAX_ANNOTATIONS);
    let mut annot_geom = [[0.0f32; 4]; MAX_ANNOTATIONS];
    let mut annot_style = [[0.0f32; 4]; MAX_ANNOTATIONS];
    let mut annot_color = [[0.0f32; 4]; MAX_ANNOTATIONS];
    let stroke_scale = 0.5 * (content_w / eff_w + content_h / eff_h);
    for (i, a) in params.annotations.iter().take(annot_count).enumerate() {
        let sx0 = a.norm_p0[0].clamp(0.0, 1.0) * src_w;
        let sy0 = a.norm_p0[1].clamp(0.0, 1.0) * src_h;
        let sx1 = a.norm_p1[0].clamp(0.0, 1.0) * src_w;
        let sy1 = a.norm_p1[1].clamp(0.0, 1.0) * src_h;
        annot_geom[i] = [
            (sx0 - tx) * inv_sx,
            (sy0 - ty) * inv_sy,
            (sx1 - tx) * inv_sx,
            (sy1 - ty) * inv_sy,
        ];
        let stroke_out = (a.stroke_width_px.max(1.0) * stroke_scale).max(2.0);
        let corner_out = match a.kind {
            AnnotationKind::Callout => 10.0,
            AnnotationKind::Box => 8.0,
            AnnotationKind::Arrow | AnnotationKind::None => 0.0,
        };
        annot_style[i] = [a.kind.as_f32(), stroke_out, corner_out, 0.0];
        annot_color[i] = [
            a.color_linear[0].clamp(0.0, 1.0),
            a.color_linear[1].clamp(0.0, 1.0),
            a.color_linear[2].clamp(0.0, 1.0),
            a.opacity.clamp(0.0, 1.0),
        ];
    }

    let wc = params.webcam;
    let (webcam_rect, webcam_style, webcam_border, webcam_shadow_opacity) =
        if wc.enabled && wc.shape != WebcamShape::None {
            let short_edge = out_w.min(out_h);
            let mut diam = short_edge * wc.size_ratio.clamp(0.10, 0.45);
            let mut px_norm = wc.pos_x.clamp(0.0, 1.0);
            let py_norm = wc.pos_y.clamp(0.0, 1.0);
            let zoom_t = ((zoom - 1.0) / 0.5).clamp(0.0, 1.0);
            match wc.zoom_behavior {
                WebcamZoomBehavior::Shrink => {
                    let s = wc.shrink_scale.clamp(0.35, 1.0);
                    diam *= 1.0 + (s - 1.0) * zoom_t;
                }
                WebcamZoomBehavior::Dodge => {
                    if zoom_t > 0.05
                        && (px_norm - params.center_norm_x.clamp(0.0, 1.0)).abs() < 0.35
                        && (py_norm - params.center_norm_y.clamp(0.0, 1.0)).abs() < 0.35
                    {
                        let target_x = 1.0 - px_norm;
                        px_norm += (target_x - px_norm) * zoom_t;
                    }
                }
                WebcamZoomBehavior::Keep => {}
            }
            let pip_h = diam.max(16.0);
            let pip_w = if wc.shape == WebcamShape::RoundedRect {
                (pip_h * (4.0 / 3.0)).min(out_w - 24.0).max(16.0)
            } else {
                pip_h
            };
            let margin = 12.0f32.min(out_w.min(out_h) * 0.05);
            let cx_out = px_norm * out_w;
            let cy_out = py_norm * out_h;
            let rx = (cx_out - pip_w * 0.5).clamp(margin, (out_w - pip_w - margin).max(margin));
            let ry = (cy_out - pip_h * 0.5).clamp(margin, (out_h - pip_h - margin).max(margin));
            let radius = match wc.shape {
                WebcamShape::Circle => pip_h.min(pip_w) * 0.5,
                WebcamShape::RoundedRect => wc.corner_radius_px.clamp(0.0, pip_h.min(pip_w) * 0.5),
                WebcamShape::Square => 6.0f32.min(pip_h.min(pip_w) * 0.2),
                WebcamShape::None => 0.0,
            };
            (
                [rx, ry, pip_w, pip_h],
                [
                    wc.shape.as_f32(),
                    radius,
                    if wc.mirror_x { 1.0 } else { 0.0 },
                    wc.crop_zoom.clamp(1.0, 2.5),
                ],
                [
                    wc.border_color_linear[0].clamp(0.0, 1.0),
                    wc.border_color_linear[1].clamp(0.0, 1.0),
                    wc.border_color_linear[2].clamp(0.0, 1.0),
                    wc.border_width_px.clamp(0.0, 12.0),
                ],
                wc.shadow_opacity.clamp(0.0, 1.0),
            )
        } else {
            ([0.0; 4], [0.0; 4], [0.0; 4], 0.0)
        };

    CompositorUniforms {
        dims: [src_w, src_h, out_w, out_h],
        content_rect: [content_x, content_y, content_w, content_h],
        xform_row0: [sx, 0.0, tx, sx],
        xform_row1: [0.0, sy, ty, sy],
        flags: [
            if params.is_static { 1.0 } else { 0.0 },
            params.max_mip as f32,
            params.upscale_mode.as_f32(),
            sharpness,
        ],
        frame_style: [corner_radius, shadow_blur, shadow_opacity, shadow_offset_y],
        bg_params: [
            bg.kind.as_f32(),
            bg.angle_deg.to_radians(),
            stop_count,
            bg.image_max_mip as f32,
        ],
        bg_img_dims: [
            bg.image_width.max(1) as f32,
            bg.image_height.max(1) as f32,
            0.0,
            0.0,
        ],
        bg_stop0: pack_stop(bg.stops[0]),
        bg_stop1: pack_stop(bg.stops[1]),
        bg_stop2: pack_stop(bg.stops[2]),
        bg_stop3: pack_stop(bg.stops[3]),
        cursor_rect: [cursor_draw_x, cursor_draw_y, cursor_draw_w, cursor_draw_h],
        cursor_uv: params.cursor.uv_rect,
        cursor_style: [
            params.cursor.alpha.clamp(0.0, 1.0),
            if params.cursor.is_premultiplied {
                1.0
            } else {
                0.0
            },
            params.cursor.sway_rad.clamp(-0.5, 0.5),
            params.cursor.motion_blur_strength.clamp(0.0, 1.0),
        ],
        ripple_params: [
            ripple_out_x,
            ripple_out_y,
            ripple_radius_out,
            params.ripple.alpha.clamp(0.0, 1.0),
        ],
        ripple_color: [
            params.ripple.color_linear[0].clamp(0.0, 1.0),
            params.ripple.color_linear[1].clamp(0.0, 1.0),
            params.ripple.color_linear[2].clamp(0.0, 1.0),
            params.ripple.style.as_f32(),
        ],
        cursor_motion: [
            vel_out_x,
            vel_out_y,
            params.ripple.progress.clamp(0.0, 1.0),
            0.0,
        ],
        device_frame: [params.device_frame.as_f32(), chrome_bar_px, bezel_px, 0.0],
        overlay_counts: [
            mask_count as f32,
            annot_count as f32,
            if params.has_callout_overlay_tex {
                1.0
            } else {
                0.0
            },
            webcam_shadow_opacity,
        ],
        mask_rects,
        mask_styles,
        mask_colors,
        annot_geom,
        annot_style,
        annot_color,
        webcam_rect,
        webcam_style,
        webcam_border,
    }
}

pub fn is_camera_static_hold(
    cam_cx: &[f32],
    cam_cy: &[f32],
    cam_zoom: &[f32],
    time_us: u64,
) -> bool {
    let len = cam_cx.len().min(cam_cy.len()).min(cam_zoom.len());
    if len <= 1 {
        return true;
    }
    let idx = ((time_us / 1_000) as usize).min(len - 1);
    let prev = idx.saturating_sub(1);
    let next = (idx + 1).min(len - 1);
    let dz = (cam_zoom[idx] - cam_zoom[prev])
        .abs()
        .max((cam_zoom[next] - cam_zoom[idx]).abs());
    let dcx = (cam_cx[idx] - cam_cx[prev])
        .abs()
        .max((cam_cx[next] - cam_cx[idx]).abs());
    let dcy = (cam_cy[idx] - cam_cy[prev])
        .abs()
        .max((cam_cy[next] - cam_cy[idx]).abs());
    dz < 1e-5 && dcx < 1e-3 && dcy < 1e-3
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor_atlas::{
        rasterize_cursor_atlas, rasterize_single_cursor, select_cursor_bucket_px, VectorCursorKind,
        ATLAS_GUTTER_PX, CURSOR_BUCKET_SIZES,
    };

    #[test]
    fn shader_assembly_combines_prelude_and_common_with_all_regimes_and_framing() {
        let web = assemble_shader(PRELUDE_WEB, COMMON_COMPOSITOR);
        let native = assemble_shader(PRELUDE_NATIVE, COMMON_COMPOSITOR);
        for (label, code) in [("web", &web), ("native", &native)] {
            for sym in [
                "fs_compositor",
                "fs_compositor_linear",
                "fs_rcas",
                "sample_catmull_rom_16tap",
                "sample_fsr1_easu",
                "apply_fsr1_rcas",
                "eval_background_linear",
                "sd_rounded_box",
                "eval_rounded_box_shadow",
                "cursor_tex",
                "bg_tex",
            ] {
                assert!(code.contains(sym), "{label} missing {sym}");
            }
        }
        assert!(web.contains("fs_pass0_web"));
        assert!(native.contains("fs_pass0_native"));
    }

    #[test]
    fn uniforms_struct_is_exact_752_bytes_for_wgsl_alignment() {
        assert_eq!(
            std::mem::size_of::<CompositorUniforms>(),
            CompositorUniforms::BYTE_SIZE
        );
        assert_eq!(CompositorUniforms::BYTE_SIZE, 752);
    }

    #[test]
    fn webcam_pip_shrink_and_dodge_adjust_rect_on_zoom() {
        let base_wc = WebcamOverlayParams {
            enabled: true,
            shape: WebcamShape::Circle,
            pos_x: 0.88,
            pos_y: 0.84,
            size_ratio: 0.22,
            zoom_behavior: WebcamZoomBehavior::Shrink,
            shrink_scale: 0.65,
            ..Default::default()
        };
        let u1 = compute_compositor_uniforms(CompositorParams {
            zoom_scale: 1.0,
            webcam: base_wc,
            ..Default::default()
        });
        let u2 = compute_compositor_uniforms(CompositorParams {
            zoom_scale: 2.0,
            webcam: base_wc,
            ..Default::default()
        });
        assert!(u2.webcam_rect[2] < u1.webcam_rect[2] * 0.7);
        assert_eq!(u2.webcam_style[0], 1.0);

        let u_dodge = compute_compositor_uniforms(CompositorParams {
            zoom_scale: 2.0,
            center_norm_x: 0.86,
            center_norm_y: 0.82,
            webcam: WebcamOverlayParams {
                zoom_behavior: WebcamZoomBehavior::Dodge,
                ..base_wc
            },
            ..Default::default()
        });
        assert!(u_dodge.webcam_rect[0] < 400.0);
    }

    #[test]
    fn privacy_masks_and_annotations_map_cleanly_under_zoom() {
        let mut masks = [PrivacyMaskOverlayParams::default(); MAX_PRIVACY_MASKS];
        masks[0] = PrivacyMaskOverlayParams {
            kind: PrivacyMaskKind::Pixelate,
            norm_rect: [0.25, 0.25, 0.25, 0.25],
            strength_px: 20.0,
            corner_radius_px: 8.0,
            color_linear: [0.0, 0.0, 0.0],
        };
        let mut annots = [AnnotationOverlayParams::default(); MAX_ANNOTATIONS];
        annots[0] = AnnotationOverlayParams {
            kind: AnnotationKind::Arrow,
            norm_p0: [0.5, 0.5],
            norm_p1: [0.6, 0.6],
            stroke_width_px: 4.0,
            color_linear: [1.0, 1.0, 1.0],
            opacity: 1.0,
        };
        let u = compute_compositor_uniforms(CompositorParams {
            src_width: 1920,
            src_height: 1080,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 2.0,
            center_norm_x: 0.5,
            center_norm_y: 0.5,
            privacy_masks: masks,
            privacy_mask_count: 1,
            annotations: annots,
            annotation_count: 1,
            has_callout_overlay_tex: true,
            ..Default::default()
        });
        assert_eq!(u.overlay_counts, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(u.mask_rects[0], [480.0, 270.0, 960.0, 540.0]);
        assert!((u.annot_geom[0][0] - 960.0).abs() < 1.5);
        assert!((u.annot_geom[0][1] - 540.0).abs() < 1.5);
        assert!((u.annot_geom[0][2] - 1344.0).abs() < 2.0);
        assert!((u.annot_geom[0][3] - 756.0).abs() < 2.0);
    }

    #[test]
    fn aspect_ratio_presets_resolve_expected_even_dimensions() {
        assert_eq!(
            resolve_aspect_dimensions(AspectRatioPreset::Auto, 1920, 1080),
            (1920, 1080)
        );
        assert_eq!(
            resolve_aspect_dimensions(AspectRatioPreset::Ratio16x9, 1920, 1080),
            (1920, 1080)
        );
        assert_eq!(
            resolve_aspect_dimensions(AspectRatioPreset::Ratio9x16, 1920, 1080),
            (1080, 1920)
        );
        assert_eq!(
            resolve_aspect_dimensions(AspectRatioPreset::Ratio1x1, 1920, 1080),
            (1080, 1080)
        );
        assert_eq!(
            resolve_aspect_dimensions(AspectRatioPreset::Ratio4x5, 1920, 1080),
            (1080, 1350)
        );
        assert_eq!(
            resolve_aspect_dimensions(AspectRatioPreset::Ratio4x3, 1920, 1080),
            (1440, 1080)
        );
    }

    #[test]
    fn source_crop_folds_into_single_matrix_and_updates_z_max() {
        let crop = SourceCropNorm {
            left: 0.25,
            top: 0.1,
            right: 0.25,
            bottom: 0.1,
        };
        let z_full = compute_lossless_zoom_limit(3840, 2160, 1920, 1080);
        let z_crop = compute_cropped_lossless_zoom_limit(3840, 2160, crop, 1920, 1080);
        assert!((z_full - 2.0).abs() < 1e-5);
        assert!((z_crop - 1.0).abs() < 1e-5);

        let u = compute_compositor_uniforms(CompositorParams {
            src_width: 3840,
            src_height: 2160,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 1.0,
            crop,
            is_static: true,
            ..Default::default()
        });
        let (sx, sy) = u.map_output_pixel_to_source(u.content_rect[0], u.content_rect[1]);
        assert!((sx - 960.5).abs() < 1.5, "got sx={sx}");
        assert!((sy - 216.5).abs() < 1.5, "got sy={sy}");
    }

    #[test]
    fn per_side_padding_and_device_frame_position_content_rect() {
        let u = compute_compositor_uniforms(CompositorParams {
            src_width: 1920,
            src_height: 1080,
            out_width: 1920,
            out_height: 1080,
            padding_sides: Some(PaddingInsets {
                top: 20.0,
                right: 40.0,
                bottom: 80.0,
                left: 100.0,
            }),
            device_frame: DeviceFrameKind::Browser,
            ..Default::default()
        });
        assert!(u.device_frame[1] >= 30.0);
        assert!(u.content_rect[0] >= 100.0);
        assert!(u.content_rect[1] >= 20.0 + u.device_frame[1]);
    }

    #[test]
    fn keep_size_constant_on_zoom_locks_cursor_output_dimensions() {
        let base_cursor = CursorOverlayParams {
            src_x: 960.0,
            src_y: 540.0,
            base_size_src_px: 32.0,
            scale: 1.0,
            alpha: 1.0,
            keep_size_constant_on_zoom: true,
            ..Default::default()
        };
        let u1 = compute_compositor_uniforms(CompositorParams {
            zoom_scale: 1.0,
            cursor: base_cursor,
            ..Default::default()
        });
        let u2_const = compute_compositor_uniforms(CompositorParams {
            zoom_scale: 2.0,
            cursor: base_cursor,
            ..Default::default()
        });
        let u2_scaled = compute_compositor_uniforms(CompositorParams {
            zoom_scale: 2.0,
            cursor: CursorOverlayParams {
                keep_size_constant_on_zoom: false,
                ..base_cursor
            },
            ..Default::default()
        });
        assert!((u1.cursor_rect[2] - u2_const.cursor_rect[2]).abs() < 1e-4);
        assert!((u2_scaled.cursor_rect[2] - u1.cursor_rect[2] * 2.0).abs() < 1e-3);
    }

    #[test]
    fn hex_color_parser_converts_srgb_to_linear() {
        let white = parse_hex_color_linear("#FFFFFF");
        assert!((white[0] - 1.0).abs() < 1e-6);
        assert!((white[1] - 1.0).abs() < 1e-6);
        assert!((white[2] - 1.0).abs() < 1e-6);

        let mid = parse_hex_color_linear("#808080");
        assert!(mid[0] > 0.21 && mid[0] < 0.22);

        let short = parse_hex_color_linear("#000");
        assert_eq!(short, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn lossless_zoom_limit_matches_architecture_table() {
        assert!((compute_lossless_zoom_limit(3840, 2160, 1920, 1080) - 2.0).abs() < 1e-6);
        assert!(
            (compute_lossless_zoom_limit(2560, 1440, 1920, 1080) - (2560.0 / 1920.0)).abs() < 1e-6
        );
        assert!((compute_lossless_zoom_limit(1920, 1080, 1920, 1080) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn static_1to1_4k_to_1080p_at_2x_maps_exact_integer_source_pixels() {
        let u = compute_compositor_uniforms(CompositorParams {
            src_width: 3840,
            src_height: 2160,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 2.0,
            center_norm_x: 0.5001,
            center_norm_y: 0.5002,
            padding_px: 0.0,
            is_static: true,
            max_mip: 11,
            upscale_mode: UpscaleMode::CatmullRom,
            rcas_sharpness: DEFAULT_RCAS_SHARPNESS,
            ..Default::default()
        });
        assert_eq!(u.regime(), ResamplingRegime::StaticOneToOnePoint);
        assert!(!u.needs_rcas_pass());
        assert!((u.xform_row0[2] - u.xform_row0[2].round()).abs() < 1e-6);
        assert!((u.xform_row1[2] - u.xform_row1[2].round()).abs() < 1e-6);
        let (sx0, sy0) = u.map_output_pixel_to_source(0.0, 0.0);
        assert!(((sx0 - 0.5) - (sx0 - 0.5).round()).abs() < 1e-6);
        assert!(((sy0 - 0.5) - (sy0 - 0.5).round()).abs() < 1e-6);
    }

    #[test]
    fn static_hold_at_downscale_snaps_translation_to_output_pixel_grid() {
        let u = compute_compositor_uniforms(CompositorParams {
            src_width: 3840,
            src_height: 2160,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 1.5,
            center_norm_x: 0.4321,
            center_norm_y: 0.5678,
            padding_px: 0.0,
            is_static: true,
            max_mip: 11,
            upscale_mode: UpscaleMode::CatmullRom,
            rcas_sharpness: DEFAULT_RCAS_SHARPNESS,
            ..Default::default()
        });
        assert_eq!(u.regime(), ResamplingRegime::DownscaleMipCatmullRom);
        let (sx, sy) = u.sample_ratio();
        let out_grid_x = u.xform_row0[2] / sx;
        let out_grid_y = u.xform_row1[2] / sy;
        assert!((out_grid_x - out_grid_x.round()).abs() < 1e-4);
        assert!((out_grid_y - out_grid_y.round()).abs() < 1e-4);
    }

    #[test]
    fn single_composed_matrix_integrates_framing_padding_zoom_and_cursor_mapping() {
        let u = compute_compositor_uniforms(CompositorParams {
            src_width: 3840,
            src_height: 2160,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 2.0,
            center_norm_x: 0.5,
            center_norm_y: 0.5,
            padding_px: 60.0,
            corner_radius_px: 16.0,
            shadow: ShadowParams {
                blur_px: 32.0,
                opacity: 0.45,
                offset_y_px: 12.0,
            },
            cursor: CursorOverlayParams {
                src_x: 1920.0,
                src_y: 1080.0,
                base_size_src_px: 32.0,
                scale: 1.0,
                alpha: 1.0,
                hotspot_norm_x: 6.0 / 32.0,
                hotspot_norm_y: 4.0 / 32.0,
                uv_rect: [0.0, 0.0, 0.25, 0.33],
                is_premultiplied: true,
                ..Default::default()
            },
            is_static: true,
            max_mip: 11,
            upscale_mode: UpscaleMode::Fsr1EasuRcas,
            rcas_sharpness: 0.35,
            ..Default::default()
        });
        assert_eq!(u.content_rect[2], 1707.0);
        assert_eq!(u.content_rect[3], 960.0);
        assert_eq!(u.frame_style, [16.0, 32.0, 0.45, 12.0]);
        let (out_cx, out_cy) = u.map_source_to_output(1920.0, 1080.0);
        assert!((out_cx - 960.0).abs() < 1.5);
        assert!((out_cy - 540.0).abs() < 1.5);

        let expected_draw_x = out_cx - (6.0 / 32.0) * u.cursor_rect[2];
        assert!((u.cursor_rect[0] - expected_draw_x).abs() < 1e-3);
        assert_eq!(u.regime(), ResamplingRegime::DownscaleMipCatmullRom);
    }

    #[test]
    fn upscale_regime_respects_opt_in_mode_and_catmull_rom_fallback() {
        let base = CompositorParams {
            src_width: 3840,
            src_height: 2160,
            out_width: 1920,
            out_height: 1080,
            zoom_scale: 3.0,
            is_static: true,
            ..Default::default()
        };
        let fallback = compute_compositor_uniforms(CompositorParams {
            upscale_mode: UpscaleMode::CatmullRom,
            ..base
        });
        assert_eq!(fallback.regime(), ResamplingRegime::UpscaleCatmullRom);
        assert!(!fallback.needs_rcas_pass());

        let easu = compute_compositor_uniforms(CompositorParams {
            upscale_mode: UpscaleMode::Fsr1Easu,
            ..base
        });
        assert_eq!(easu.regime(), ResamplingRegime::UpscaleFsr1Easu);
        assert!(!easu.needs_rcas_pass());

        let easu_rcas = compute_compositor_uniforms(CompositorParams {
            upscale_mode: UpscaleMode::Fsr1EasuRcas,
            rcas_sharpness: 0.4,
            ..base
        });
        assert_eq!(easu_rcas.regime(), ResamplingRegime::UpscaleFsr1EasuRcas);
        assert!(easu_rcas.needs_rcas_pass());
    }

    #[test]
    fn static_hold_detector_distinguishes_hold_plateau_from_ramp() {
        let cx = [960.0, 960.0, 960.0, 970.0, 980.0];
        let cy = [540.0, 540.0, 540.0, 540.0, 540.0];
        let zoom = [2.0, 2.0, 2.0, 1.9, 1.8];
        assert!(is_camera_static_hold(&cx, &cy, &zoom, 1_000));
        assert!(!is_camera_static_hold(&cx, &cy, &zoom, 3_000));
    }

    #[test]
    fn cursor_bucket_steps_by_sqrt2_and_covers_1x_2x_3x_zoom() {
        for pair in CURSOR_BUCKET_SIZES.windows(2) {
            let ratio = pair[1] as f32 / pair[0] as f32;
            assert!(
                (ratio - std::f32::consts::SQRT_2).abs() < 0.04,
                "bucket step {} -> {} ratio {ratio:.4} drifted from sqrt(2)",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(select_cursor_bucket_px(12.0), 16);
        assert_eq!(select_cursor_bucket_px(32.0), 32);
        assert_eq!(select_cursor_bucket_px(42.5), 45);
        assert_eq!(select_cursor_bucket_px(64.0), 64);
        assert_eq!(select_cursor_bucket_px(96.0), 128);
        assert_eq!(select_cursor_bucket_px(400.0), 256);
    }

    #[test]
    fn resvg_rasterizes_all_11_cursors_with_clean_transparent_gutters_and_crisp_3x_edges() {
        for &bucket_px in &[32u32, 64, 128] {
            let atlas = rasterize_cursor_atlas(bucket_px).expect("rasterize atlas");
            assert_eq!(atlas.bucket_px, bucket_px);
            assert_eq!(
                atlas.rgba_premul.len(),
                (atlas.width * atlas.height * 4) as usize
            );
            assert_ne!(atlas.bit_hash, 0);

            for kind in VectorCursorKind::ALL {
                let slot = atlas.slot(kind);
                let mut opaque_pixels = 0usize;
                for y in 0..slot.size_px {
                    for x in 0..slot.size_px {
                        let off = (((slot.px_y + y) * atlas.width + (slot.px_x + x)) * 4) as usize;
                        if atlas.rgba_premul[off + 3] >= 240 {
                            opaque_pixels += 1;
                        }
                    }
                }
                assert!(
                    opaque_pixels > 16,
                    "cursor {} at {}px rendered nearly empty ({opaque_pixels} opaque px)",
                    kind.name(),
                    bucket_px
                );

                const { assert!(ATLAS_GUTTER_PX >= 1) };
                for x in (slot.px_x - 1)..=(slot.px_x + slot.size_px) {
                    let top = (((slot.px_y - 1) * atlas.width + x) * 4 + 3) as usize;
                    let bot = (((slot.px_y + slot.size_px) * atlas.width + x) * 4 + 3) as usize;
                    assert_eq!(atlas.rgba_premul[top], 0, "top gutter bleed");
                    assert_eq!(atlas.rgba_premul[bot], 0, "bottom gutter bleed");
                }
            }
        }

        let arrow_128 = rasterize_single_cursor(VectorCursorKind::Arrow, 128).expect("128px arrow");

        let arrow_128_b =
            rasterize_single_cursor(VectorCursorKind::Arrow, 128).expect("128px arrow 2");
        assert_eq!(arrow_128, arrow_128_b);
    }
}
