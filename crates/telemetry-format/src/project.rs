use crate::manifest::{RectPxManifest, SizePxManifest};
use crate::{write_json_atomic, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditRange {
    pub src_in_us: u64,
    pub src_out_us: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeedSegment {
    pub id: String,
    pub start_us: u64,
    pub end_us: u64,
    pub rate: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyMaskKind {
    #[default]
    Pixelate,
    Blur,
    Solid,
    #[serde(other)]
    Unknown,
}

fn default_mask_strength() -> f64 {
    18.0
}

fn default_mask_radius() -> f64 {
    8.0
}

fn default_mask_color() -> String {
    "#111214".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrivacyMask {
    pub id: String,
    pub start_us: u64,
    pub end_us: u64,
    #[serde(default)]
    pub kind: PrivacyMaskKind,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default = "default_mask_strength")]
    pub strength: f64,
    #[serde(default = "default_mask_radius")]
    pub corner_radius_px: f64,
    #[serde(default = "default_mask_color")]
    pub color: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationKind {
    #[default]
    Arrow,
    Box,
    Callout,
    #[serde(other)]
    Unknown,
}

fn default_annotation_color() -> String {
    "#FFFFFF".to_string()
}

fn default_annotation_stroke() -> f64 {
    4.0
}

fn default_annotation_font_px() -> f64 {
    22.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotationItem {
    pub id: String,
    pub start_us: u64,
    pub end_us: u64,
    #[serde(default)]
    pub kind: AnnotationKind,
    pub x: f64,
    pub y: f64,
    pub x2: f64,
    pub y2: f64,
    #[serde(default = "default_annotation_color")]
    pub color: String,
    #[serde(default = "default_annotation_stroke")]
    pub stroke_width_px: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default = "default_annotation_font_px")]
    pub font_size_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebcamShape {
    #[default]
    Circle,
    RoundedRect,
    Square,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebcamZoomBehavior {
    Keep,
    #[default]
    Shrink,
    Dodge,
    #[serde(other)]
    Unknown,
}

fn default_webcam_pos_x() -> f64 {
    0.88
}

fn default_webcam_pos_y() -> f64 {
    0.84
}

fn default_webcam_size_ratio() -> f64 {
    0.22
}

fn default_webcam_corner_radius() -> f64 {
    18.0
}

fn default_webcam_crop_zoom() -> f64 {
    1.0
}

fn default_webcam_border_width() -> f64 {
    2.0
}

fn default_webcam_shadow_opacity() -> f64 {
    0.45
}

fn default_webcam_shrink_scale() -> f64 {
    0.65
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebcamSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_path: Option<String>,
    pub start_offset_ms: i64,
    pub shape: WebcamShape,
    #[serde(default = "default_webcam_pos_x")]
    pub pos_x: f64,
    #[serde(default = "default_webcam_pos_y")]
    pub pos_y: f64,
    #[serde(default = "default_webcam_size_ratio")]
    pub size_ratio: f64,
    #[serde(default = "default_webcam_corner_radius")]
    pub corner_radius_px: f64,
    #[serde(default = "default_true")]
    pub mirror_x: bool,
    #[serde(default = "default_webcam_crop_zoom")]
    pub crop_zoom: f64,
    #[serde(default = "default_webcam_border_width")]
    pub border_width_px: f64,
    #[serde(default = "default_annotation_color")]
    pub border_color: String,
    #[serde(default = "default_webcam_shadow_opacity")]
    pub shadow_opacity: f64,
    pub zoom_behavior: WebcamZoomBehavior,
    #[serde(default = "default_webcam_shrink_scale")]
    pub shrink_scale: f64,
}

impl Default for WebcamSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            video_path: None,
            start_offset_ms: 0,
            shape: WebcamShape::Circle,
            pos_x: default_webcam_pos_x(),
            pos_y: default_webcam_pos_y(),
            size_ratio: default_webcam_size_ratio(),
            corner_radius_px: default_webcam_corner_radius(),
            mirror_x: true,
            crop_zoom: default_webcam_crop_zoom(),
            border_width_px: default_webcam_border_width(),
            border_color: default_annotation_color(),
            shadow_opacity: default_webcam_shadow_opacity(),
            zoom_behavior: WebcamZoomBehavior::Shrink,
            shrink_scale: default_webcam_shrink_scale(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutHudPosition {
    #[default]
    BottomCenter,
    BottomLeft,
    BottomRight,
    TopCenter,
    #[serde(other)]
    Unknown,
}

fn default_shortcut_duration_ms() -> u32 {
    1_400
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutCapEvent {
    pub id: String,
    pub t_us: u64,
    #[serde(default = "default_shortcut_duration_ms")]
    pub duration_ms: u32,
    pub label: String,
}

fn default_shortcut_font_px() -> f64 {
    18.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutHudSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub position: ShortcutHudPosition,
    #[serde(default = "default_shortcut_font_px")]
    pub font_size_px: f64,
    #[serde(default = "default_shortcut_duration_ms")]
    pub hold_ms: u32,
    #[serde(default)]
    pub events: Vec<ShortcutCapEvent>,
}

impl Default for ShortcutHudSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            position: ShortcutHudPosition::BottomCenter,
            font_size_px: default_shortcut_font_px(),
            hold_ms: default_shortcut_duration_ms(),
            events: Vec::new(),
        }
    }
}

/// Formats only modifier-backed shortcuts or standalone Esc/F1-F12 keys.
/// Returns `None` for plain text typing and bare Shift+character input.
pub fn format_modifier_shortcut(
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
    key: &str,
) -> Option<String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    let is_modifier_only = matches!(
        upper.as_str(),
        "CONTROL" | "CTRL" | "SHIFT" | "ALT" | "OPTION" | "META" | "SUPER" | "COMMAND" | "CMD"
    );
    if is_modifier_only {
        return None;
    }

    let is_escape = upper == "ESCAPE" || upper == "ESC";
    let is_fn_key = upper.starts_with('F')
        && upper.len() <= 3
        && upper[1..]
            .parse::<u8>()
            .is_ok_and(|n| (1..=12).contains(&n));
    let has_primary_mod = ctrl || alt || meta;

    if !has_primary_mod && !is_escape && !is_fn_key {
        return None;
    }

    let display_key = if is_escape {
        "Esc".to_string()
    } else if is_fn_key {
        upper
    } else {
        match upper.as_str() {
            " " | "SPACE" | "SPACEBAR" => "Space".to_string(),
            "ENTER" | "RETURN" => "Enter".to_string(),
            "TAB" => "Tab".to_string(),
            "BACKSPACE" => "Backspace".to_string(),
            "DELETE" => "Del".to_string(),
            "ARROWUP" | "UP" => "Up".to_string(),
            "ARROWDOWN" | "DOWN" => "Down".to_string(),
            "ARROWLEFT" | "LEFT" => "Left".to_string(),
            "ARROWRIGHT" | "RIGHT" => "Right".to_string(),
            _ if trimmed.chars().count() == 1 => upper,
            _ => {
                let mut chars = trimmed.chars();
                let first = chars.next()?;
                let mut s = first.to_uppercase().to_string();
                s.push_str(chars.as_str());
                s
            }
        }
    };

    let mut parts = Vec::with_capacity(5);
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if meta {
        parts.push("Meta");
    }
    if shift {
        parts.push("Shift");
    }
    parts.push(&display_key);
    Some(parts.join("+"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorRenderer {
    #[default]
    Vector,
    Bitmap,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringSettings {
    pub stiffness: f64,
    pub damping: f64,
}

impl Default for SpringSettings {
    fn default() -> Self {
        Self {
            stiffness: 676.0,
            damping: 52.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdleHideSettings {
    pub enabled: bool,
    pub after_ms: u32,
    pub fade_ms: u32,
}

impl Default for IdleHideSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            after_ms: 3_000,
            fade_ms: 400,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickEffectStyle {
    #[default]
    Ripple,
    DoubleRing,
    Spotlight,
    Burst,
    #[serde(other)]
    Unknown,
}

fn default_ripple_color() -> String {
    "#FFFFFF".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RippleSettings {
    pub enabled: bool,
    pub style: ClickEffectStyle,
    #[serde(default = "default_ripple_color")]
    pub color: String,
    pub radius: f64,
    pub duration_ms: u32,
    pub opacity: f64,
}

impl Default for RippleSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            style: ClickEffectStyle::Ripple,
            color: default_ripple_color(),
            radius: 28.0,
            duration_ms: 320,
            opacity: 0.45,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_click_bounce() -> f64 {
    0.12
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorSettings {
    pub renderer: CursorRenderer,
    pub size: f64,
    #[serde(default = "default_true")]
    pub keep_size_constant_on_zoom: bool,
    pub sway_strength: f64,
    #[serde(default = "default_click_bounce")]
    pub click_bounce_strength: f64,
    pub motion_blur_strength: f64,
    pub loop_cursor: bool,
    pub spring: SpringSettings,
    pub idle_hide: IdleHideSettings,
    pub ripple: RippleSettings,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            renderer: CursorRenderer::Vector,
            size: 1.0,
            keep_size_constant_on_zoom: true,
            sway_strength: 0.0,
            click_bounce_strength: default_click_bounce(),
            motion_blur_strength: 0.0,
            loop_cursor: false,
            spring: SpringSettings::default(),
            idle_hide: IdleHideSettings::default(),
            ripple: RippleSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoZoomTriggers {
    pub click: bool,
    pub focus: bool,
    pub caret: bool,
    #[serde(default = "default_true")]
    pub zoom_mark: bool,
}

impl Default for AutoZoomTriggers {
    fn default() -> Self {
        Self {
            click: true,
            focus: true,
            caret: true,
            zoom_mark: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EasingCurve {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    CubicOut,
    Spring,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoomEase {
    pub duration_ms: u32,
    pub curve: EasingCurve,
}

impl Default for ZoomEase {
    fn default() -> Self {
        Self {
            duration_ms: 550,
            curve: EasingCurve::EaseInOut,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoZoomSettings {
    pub enabled: bool,
    pub triggers: AutoZoomTriggers,
    pub scale: f64,
    pub hold_ms: u32,
    pub min_gap_ms: u32,
    pub ease_in: ZoomEase,
    pub ease_out: ZoomEase,

    pub allow_upscaling: bool,
}

impl Default for AutoZoomSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            triggers: AutoZoomTriggers::default(),
            scale: 1.5,
            hold_ms: 1_200,
            min_gap_ms: 600,
            ease_in: ZoomEase::default(),
            ease_out: ZoomEase::default(),
            allow_upscaling: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZoomSegmentOrigin {
    Auto,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ZoomTarget {
    FollowCursor { dead_zone: f64 },
    FixedRect { rect: RectPxManifest },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoomSegment {
    pub id: String,
    pub origin: ZoomSegmentOrigin,
    pub edited: bool,
    pub start_us: u64,
    pub end_us: u64,
    pub scale: f64,
    pub target: ZoomTarget,
    pub ease_in: ZoomEase,
    pub ease_out: ZoomEase,
}

impl ZoomSegment {
    pub fn is_replaceable_auto(&self) -> bool {
        self.origin == ZoomSegmentOrigin::Auto && !self.edited
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoomSettings {
    pub auto: AutoZoomSettings,
    pub segments: Vec<ZoomSegment>,
}

impl ZoomSettings {
    pub fn replace_untouched_auto_segments(&mut self, generated: Vec<ZoomSegment>) {
        self.segments.retain(|seg| !seg.is_replaceable_auto());
        self.segments.extend(generated);
        self.segments.sort_by_key(|seg| (seg.start_us, seg.end_us));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub offset: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FrameBackground {
    Solid {
        color: String,
    },
    Gradient {
        angle_deg: f64,
        stops: Vec<GradientStop>,
    },
    Image {
        path: String,
    },
}

impl Default for FrameBackground {
    fn default() -> Self {
        Self::Solid {
            color: "#111214".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowSettings {
    pub blur: f64,
    pub opacity: f64,
    pub offset_y: f64,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self {
            blur: 32.0,
            opacity: 0.45,
            offset_y: 12.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectRatioPreset {
    #[default]
    Auto,
    #[serde(rename = "ratio_16x9")]
    Ratio16x9,
    #[serde(rename = "ratio_9x16")]
    Ratio9x16,
    #[serde(rename = "ratio_1x1")]
    Ratio1x1,
    #[serde(rename = "ratio_4x5")]
    Ratio4x5,
    #[serde(rename = "ratio_4x3")]
    Ratio4x3,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceFrameKind {
    #[default]
    None,
    WindowDark,
    WindowLight,
    Browser,
    Phone,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceCrop {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl SourceCrop {
    pub fn is_identity(&self) -> bool {
        self.left.abs() < 1e-6
            && self.top.abs() < 1e-6
            && self.right.abs() < 1e-6
            && self.bottom.abs() < 1e-6
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaddingSides {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameSettings {
    pub background: FrameBackground,
    pub padding_px: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding_sides: Option<PaddingSides>,
    pub corner_radius_px: u32,
    pub shadow: ShadowSettings,
    #[serde(default)]
    pub aspect_ratio: AspectRatioPreset,
    #[serde(default)]
    pub crop: SourceCrop,
    #[serde(default)]
    pub device_frame: DeviceFrameKind,
}

impl Default for FrameSettings {
    fn default() -> Self {
        Self {
            background: FrameBackground::default(),
            padding_px: 48,
            padding_sides: None,
            corner_radius_px: 12,
            shadow: ShadowSettings::default(),
            aspect_ratio: AspectRatioPreset::Auto,
            crop: SourceCrop::default(),
            device_frame: DeviceFrameKind::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemAudioSettings {
    pub volume: f64,
    pub muted: bool,
}

impl Default for SystemAudioSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicAudioSettings {
    pub volume: f64,
    pub muted: bool,
    pub denoise_rnnoise: bool,
}

impl Default for MicAudioSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            denoise_rnnoise: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioTracksSettings {
    pub system: SystemAudioSettings,
    pub mic: MicAudioSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioProjectSettings {
    pub tracks: AudioTracksSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub preset: String,
    pub resolution: SizePxManifest,
    pub fps: u32,
    pub codec: String,
    pub quality: u8,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            preset: "web".to_string(),
            resolution: SizePxManifest {
                width: 1920,
                height: 1080,
            },
            fps: 60,
            codec: "h264".to_string(),
            quality: 18,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionStyle {
    Minimal,
    #[default]
    HighlightWord,
    Boxed,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionPosition {
    #[default]
    Bottom,
    Top,
    Center,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionWord {
    pub start_us: u64,
    pub end_us: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionSegment {
    pub id: String,
    pub start_us: u64,
    pub end_us: u64,
    pub text: String,
    #[serde(default)]
    pub words: Vec<CaptionWord>,
}

fn default_caption_font_px() -> f64 {
    26.0
}

fn default_caption_max_words() -> u32 {
    6
}

fn default_caption_model_id() -> String {
    "tiny.en".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionSettings {
    pub enabled: bool,
    pub style: CaptionStyle,
    pub position: CaptionPosition,
    #[serde(default = "default_caption_font_px")]
    pub font_size_px: f64,
    #[serde(default = "default_caption_max_words")]
    pub max_words_per_line: u32,
    #[serde(default = "default_caption_model_id")]
    pub model_id: String,
    #[serde(default)]
    pub segments: Vec<CaptionSegment>,
}

impl Default for CaptionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            style: CaptionStyle::HighlightWord,
            position: CaptionPosition::Bottom,
            font_size_px: default_caption_font_px(),
            max_words_per_line: default_caption_max_words(),
            model_id: default_caption_model_id(),
            segments: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectFile {
    pub schema_version: u16,
    pub recording_path: String,
    #[serde(default)]
    pub edits: Vec<EditRange>,
    #[serde(default)]
    pub speed_segments: Vec<SpeedSegment>,
    #[serde(default)]
    pub privacy_masks: Vec<PrivacyMask>,
    #[serde(default)]
    pub annotations: Vec<AnnotationItem>,
    #[serde(default)]
    pub webcam: WebcamSettings,
    #[serde(default)]
    pub shortcut_hud: ShortcutHudSettings,
    #[serde(default)]
    pub captions: CaptionSettings,
    #[serde(default)]
    pub cursor: CursorSettings,
    #[serde(default)]
    pub zoom: ZoomSettings,
    #[serde(default)]
    pub frame: FrameSettings,
    #[serde(default)]
    pub audio: AudioProjectSettings,
    #[serde(default)]
    pub export: ExportSettings,
}

impl ProjectFile {
    pub fn new(recording_path: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            recording_path: recording_path.into(),
            edits: Vec::new(),
            speed_segments: Vec::new(),
            privacy_masks: Vec::new(),
            annotations: Vec::new(),
            webcam: WebcamSettings::default(),
            shortcut_hud: ShortcutHudSettings::default(),
            captions: CaptionSettings::default(),
            cursor: CursorSettings::default(),
            zoom: ZoomSettings::default(),
            frame: FrameSettings::default(),
            audio: AudioProjectSettings::default(),
            export: ExportSettings::default(),
        }
    }

    pub fn write_to_file(&self, path: &Path) -> io::Result<()> {
        write_json_atomic(self, path)
    }

    pub fn read_from_file(path: &Path) -> io::Result<Self> {
        let json = std::fs::read_to_string(path)?;
        serde_json::from_str(&json).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_file_round_trip_matches_architecture_schema() {
        let mut project = ProjectFile::new("rec_2026-12-03_2215");
        project.edits.push(EditRange {
            src_in_us: 1_000_000,
            src_out_us: 15_000_000,
        });
        project.edits.push(EditRange {
            src_in_us: 20_000_000,
            src_out_us: 45_000_000,
        });
        project.zoom.segments.push(ZoomSegment {
            id: "seg-auto-1".to_string(),
            origin: ZoomSegmentOrigin::Auto,
            edited: false,
            start_us: 2_500_000,
            end_us: 4_000_000,
            scale: 1.5,
            target: ZoomTarget::FollowCursor { dead_zone: 48.0 },
            ease_in: ZoomEase::default(),
            ease_out: ZoomEase::default(),
        });
        project.zoom.segments.push(ZoomSegment {
            id: "seg-manual-1".to_string(),
            origin: ZoomSegmentOrigin::Manual,
            edited: true,
            start_us: 22_000_000,
            end_us: 25_000_000,
            scale: 2.0,
            target: ZoomTarget::FixedRect {
                rect: RectPxManifest {
                    x: 100,
                    y: 200,
                    width: 640,
                    height: 360,
                },
            },
            ease_in: ZoomEase {
                duration_ms: 250,
                curve: EasingCurve::CubicOut,
            },
            ease_out: ZoomEase {
                duration_ms: 400,
                curve: EasingCurve::Spring,
            },
        });
        project.frame.background = FrameBackground::Gradient {
            angle_deg: 135.0,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: "#141518".to_string(),
                },
                GradientStop {
                    offset: 1.0,
                    color: "#222429".to_string(),
                },
            ],
        };
        project.audio.tracks.mic.denoise_rnnoise = true;

        let val = serde_json::to_value(&project).expect("serialize project");
        assert_eq!(val["schema_version"], SCHEMA_VERSION);
        assert_eq!(val["recording_path"], "rec_2026-12-03_2215");
        assert_eq!(val["edits"][0]["src_in_us"], 1_000_000);
        assert_eq!(val["edits"][0]["src_out_us"], 15_000_000);
        assert_eq!(val["cursor"]["renderer"], "vector");
        assert_eq!(val["zoom"]["auto"]["allow_upscaling"], false);
        assert_eq!(val["zoom"]["segments"][0]["origin"], "auto");
        assert_eq!(
            val["zoom"]["segments"][0]["target"]["kind"],
            "follow_cursor"
        );
        assert_eq!(val["zoom"]["segments"][0]["target"]["dead_zone"], 48.0);
        assert_eq!(val["zoom"]["segments"][1]["origin"], "manual");
        assert_eq!(val["zoom"]["segments"][1]["target"]["kind"], "fixed_rect");
        assert_eq!(val["frame"]["background"]["kind"], "gradient");
        assert_eq!(val["audio"]["tracks"]["mic"]["denoise_rnnoise"], true);
        assert_eq!(val["export"]["preset"], "web");

        let tmp =
            std::env::temp_dir().join(format!("recorder_project_test_{}.json", std::process::id()));
        project.write_to_file(&tmp).expect("write project");
        let loaded = ProjectFile::read_from_file(&tmp).expect("read project");
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded, project);
    }

    #[test]
    fn project_file_ignores_unknown_future_fields_and_curves() {
        let json = r#"{
            "schema_version": 1,
            "recording_path": "rec_future",
            "future_top_level": {"nested": [1, 2, 3]},
            "zoom": {
                "auto": {
                    "enabled": true,
                    "ease_in": { "duration_ms": 300, "curve": "future_bezier_v2" },
                    "future_flag": true
                }
            }
        }"#;
        let parsed: ProjectFile = serde_json::from_str(json).expect("forward-compatible parse");
        assert_eq!(parsed.recording_path, "rec_future");
        assert_eq!(parsed.zoom.auto.ease_in.curve, EasingCurve::Unknown);
        assert!(!parsed.zoom.auto.allow_upscaling);
    }

    #[test]
    fn replace_untouched_auto_segments_preserves_edited_and_manual() {
        let mut zoom = ZoomSettings::default();
        let mk = |id: &str, origin, edited, start_us| ZoomSegment {
            id: id.to_string(),
            origin,
            edited,
            start_us,
            end_us: start_us + 1_000_000,
            scale: 1.5,
            target: ZoomTarget::FollowCursor { dead_zone: 40.0 },
            ease_in: ZoomEase::default(),
            ease_out: ZoomEase::default(),
        };
        zoom.segments = vec![
            mk("auto-untouched", ZoomSegmentOrigin::Auto, false, 1_000_000),
            mk("auto-edited", ZoomSegmentOrigin::Auto, true, 5_000_000),
            mk("manual", ZoomSegmentOrigin::Manual, false, 9_000_000),
        ];

        zoom.replace_untouched_auto_segments(vec![mk(
            "auto-new",
            ZoomSegmentOrigin::Auto,
            false,
            3_000_000,
        )]);

        let ids: Vec<&str> = zoom.segments.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["auto-new", "auto-edited", "manual"]);
    }

    #[test]
    fn v1_1_project_loads_v2_cursor_and_zoom_mark_defaults() {
        let legacy_json = r#"{
            "schema_version": 1,
            "recording_path": "rec_v1",
            "cursor": {
                "renderer": "vector",
                "size": 1.25,
                "ripple": {
                    "enabled": true,
                    "radius": 32.0,
                    "duration_ms": 300,
                    "opacity": 0.5
                }
            },
            "zoom": {
                "auto": {
                    "triggers": { "click": true, "focus": false, "caret": true }
                }
            }
        }"#;
        let parsed: ProjectFile = serde_json::from_str(legacy_json).expect("parse v1.1 project");
        assert!(parsed.cursor.keep_size_constant_on_zoom);
        assert_eq!(parsed.cursor.sway_strength, 0.0);
        assert_eq!(parsed.cursor.click_bounce_strength, 0.12);
        assert_eq!(parsed.cursor.motion_blur_strength, 0.0);
        assert!(!parsed.cursor.loop_cursor);
        assert_eq!(parsed.cursor.ripple.style, ClickEffectStyle::Ripple);
        assert_eq!(parsed.cursor.ripple.color, "#FFFFFF");
        assert!(parsed.zoom.auto.triggers.zoom_mark);

        let mut v2 = parsed;
        v2.cursor.keep_size_constant_on_zoom = false;
        v2.cursor.sway_strength = 0.65;
        v2.cursor.click_bounce_strength = 0.25;
        v2.cursor.motion_blur_strength = 0.4;
        v2.cursor.loop_cursor = true;
        v2.cursor.ripple.style = ClickEffectStyle::Burst;
        v2.cursor.ripple.color = "#D92626".to_string();
        v2.zoom.auto.triggers.zoom_mark = false;
        let json = serde_json::to_string(&v2).expect("serialize v2");
        let round: ProjectFile = serde_json::from_str(&json).expect("parse v2");
        assert_eq!(round, v2);
    }

    #[test]
    fn v1_1_project_loads_v2_framing_defaults_and_round_trips() {
        let legacy_json = r##"{
            "schema_version": 1,
            "recording_path": "rec_v1_frame",
            "frame": {
                "background": { "kind": "solid", "color": "#141416" },
                "padding_px": 32,
                "corner_radius_px": 10,
                "shadow": { "blur": 24.0, "opacity": 0.4, "offset_y": 8.0 }
            }
        }"##;
        let parsed: ProjectFile = serde_json::from_str(legacy_json).expect("parse legacy frame");
        assert_eq!(parsed.frame.aspect_ratio, AspectRatioPreset::Auto);
        assert_eq!(parsed.frame.device_frame, DeviceFrameKind::None);
        assert!(parsed.frame.crop.is_identity());
        assert_eq!(parsed.frame.padding_sides, None);

        let mut v2 = parsed;
        v2.frame.aspect_ratio = AspectRatioPreset::Ratio9x16;
        v2.frame.device_frame = DeviceFrameKind::Browser;
        v2.frame.padding_sides = Some(PaddingSides {
            top: 24,
            right: 40,
            bottom: 64,
            left: 16,
        });
        v2.frame.crop = SourceCrop {
            left: 0.1,
            top: 0.05,
            right: 0.1,
            bottom: 0.15,
        };
        assert!(!v2.frame.crop.is_identity());
        let json = serde_json::to_string(&v2).expect("serialize v2 frame");
        let round: ProjectFile = serde_json::from_str(&json).expect("parse v2 frame");
        assert_eq!(round, v2);
    }

    #[test]
    fn v1_1_project_loads_speed_segments_default_and_round_trips() {
        let legacy_json = r#"{
            "schema_version": 1,
            "recording_path": "rec_v1_speed"
        }"#;
        let parsed: ProjectFile = serde_json::from_str(legacy_json).expect("parse legacy project");
        assert!(parsed.speed_segments.is_empty());

        let mut v2 = parsed;
        v2.speed_segments.push(SpeedSegment {
            id: "spd-1".to_string(),
            start_us: 1_000_000,
            end_us: 3_000_000,
            rate: 2.0,
        });
        v2.speed_segments.push(SpeedSegment {
            id: "spd-2".to_string(),
            start_us: 4_000_000,
            end_us: 5_000_000,
            rate: 0.5,
        });
        let json = serde_json::to_string(&v2).expect("serialize speed segments");
        let round: ProjectFile = serde_json::from_str(&json).expect("parse speed segments");
        assert_eq!(round, v2);
    }

    #[test]
    fn v1_1_project_loads_masks_and_annotations_defaults_and_round_trips() {
        let legacy_json = r#"{
            "schema_version": 1,
            "recording_path": "rec_v1_overlays"
        }"#;
        let parsed: ProjectFile = serde_json::from_str(legacy_json).expect("parse legacy project");
        assert!(parsed.privacy_masks.is_empty());
        assert!(parsed.annotations.is_empty());

        let minimal_json = r#"{
            "schema_version": 1,
            "recording_path": "rec_v2_overlays",
            "privacy_masks": [
                { "id": "m1", "start_us": 0, "end_us": 1000000, "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.1 }
            ],
            "annotations": [
                { "id": "a1", "start_us": 500000, "end_us": 2000000, "x": 0.2, "y": 0.3, "x2": 0.5, "y2": 0.6, "text": "Look here" }
            ]
        }"#;
        let mut v2: ProjectFile = serde_json::from_str(minimal_json).expect("parse minimal v2");
        assert_eq!(v2.privacy_masks.len(), 1);
        assert_eq!(v2.privacy_masks[0].kind, PrivacyMaskKind::Pixelate);
        assert_eq!(v2.privacy_masks[0].strength, 18.0);
        assert_eq!(v2.privacy_masks[0].corner_radius_px, 8.0);
        assert_eq!(v2.privacy_masks[0].color, "#111214");
        assert_eq!(v2.annotations.len(), 1);
        assert_eq!(v2.annotations[0].kind, AnnotationKind::Arrow);
        assert_eq!(v2.annotations[0].color, "#FFFFFF");
        assert_eq!(v2.annotations[0].stroke_width_px, 4.0);
        assert_eq!(v2.annotations[0].font_size_px, 22.0);

        v2.privacy_masks[0].kind = PrivacyMaskKind::Blur;
        v2.annotations[0].kind = AnnotationKind::Callout;
        let json = serde_json::to_string(&v2).expect("serialize overlays");
        let round: ProjectFile = serde_json::from_str(&json).expect("parse overlays");
        assert_eq!(round, v2);
    }

    #[test]
    fn v1_1_project_loads_webcam_and_shortcut_hud_defaults_and_round_trips() {
        let legacy_json = r#"{
            "schema_version": 1,
            "recording_path": "rec_v1_webcam"
        }"#;
        let parsed: ProjectFile = serde_json::from_str(legacy_json).expect("parse legacy");
        assert!(parsed.webcam.enabled);
        assert_eq!(parsed.webcam.shape, WebcamShape::Circle);
        assert_eq!(parsed.webcam.zoom_behavior, WebcamZoomBehavior::Shrink);
        assert!(parsed.webcam.mirror_x);
        assert!(parsed.shortcut_hud.enabled);
        assert_eq!(
            parsed.shortcut_hud.position,
            ShortcutHudPosition::BottomCenter
        );
        assert!(parsed.shortcut_hud.events.is_empty());

        let mut v2 = parsed;
        v2.webcam.video_path = Some("webcam.webm".to_string());
        v2.webcam.shape = WebcamShape::RoundedRect;
        v2.webcam.zoom_behavior = WebcamZoomBehavior::Dodge;
        v2.webcam.start_offset_ms = 120;
        v2.shortcut_hud.position = ShortcutHudPosition::BottomLeft;
        v2.shortcut_hud.events.push(ShortcutCapEvent {
            id: "sc-1".to_string(),
            t_us: 2_000_000,
            duration_ms: 1_500,
            label: "Ctrl+Shift+P".to_string(),
        });
        let json = serde_json::to_string(&v2).expect("serialize v2 webcam");
        let round: ProjectFile = serde_json::from_str(&json).expect("round-trip v2 webcam");
        assert_eq!(round, v2);
    }

    #[test]
    fn v1_1_project_loads_captions_defaults_and_round_trips() {
        let legacy_json = r#"{
            "schema_version": 1,
            "recording_path": "rec_v1_captions"
        }"#;
        let parsed: ProjectFile = serde_json::from_str(legacy_json).expect("parse legacy");
        assert!(!parsed.captions.enabled);
        assert_eq!(parsed.captions.style, CaptionStyle::HighlightWord);
        assert_eq!(parsed.captions.position, CaptionPosition::Bottom);
        assert_eq!(parsed.captions.font_size_px, 26.0);
        assert_eq!(parsed.captions.max_words_per_line, 6);
        assert_eq!(parsed.captions.model_id, "tiny.en");
        assert!(parsed.captions.segments.is_empty());

        let mut v2 = parsed;
        v2.captions.enabled = true;
        v2.captions.style = CaptionStyle::Boxed;
        v2.captions.position = CaptionPosition::Top;
        v2.captions.model_id = "base.en".to_string();
        v2.captions.segments.push(CaptionSegment {
            id: "cap-1".to_string(),
            start_us: 1_000_000,
            end_us: 2_500_000,
            text: "Hello world".to_string(),
            words: vec![
                CaptionWord {
                    start_us: 1_000_000,
                    end_us: 1_700_000,
                    text: "Hello".to_string(),
                },
                CaptionWord {
                    start_us: 1_700_000,
                    end_us: 2_500_000,
                    text: "world".to_string(),
                },
            ],
        });
        let json = serde_json::to_string(&v2).expect("serialize captions");
        let round: ProjectFile = serde_json::from_str(&json).expect("round-trip captions");
        assert_eq!(round, v2);
    }

    #[test]
    fn format_modifier_shortcut_blocks_plain_typing_and_formats_combos() {
        assert_eq!(
            format_modifier_shortcut(false, false, false, false, "a"),
            None
        );
        assert_eq!(
            format_modifier_shortcut(false, false, true, false, "A"),
            None
        );
        assert_eq!(
            format_modifier_shortcut(false, false, true, false, " "),
            None
        );
        assert_eq!(
            format_modifier_shortcut(true, false, false, false, "Control"),
            None
        );
        assert_eq!(
            format_modifier_shortcut(true, false, false, false, "k").as_deref(),
            Some("Ctrl+K")
        );
        assert_eq!(
            format_modifier_shortcut(true, false, true, false, "p").as_deref(),
            Some("Ctrl+Shift+P")
        );
        assert_eq!(
            format_modifier_shortcut(false, true, false, false, "ArrowLeft").as_deref(),
            Some("Alt+Left")
        );
        assert_eq!(
            format_modifier_shortcut(false, false, false, false, "Escape").as_deref(),
            Some("Esc")
        );
        assert_eq!(
            format_modifier_shortcut(false, false, false, false, "f5").as_deref(),
            Some("F5")
        );
    }
}
