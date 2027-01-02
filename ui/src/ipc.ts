import { invoke as tauriInvoke, isTauri } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";

export interface RectPx {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DisplayRefreshRate {
  num: number;
  den: number;
}

export interface DisplayInfo {
  id: string;
  friendly_name: string;
  hmonitor: number;
  adapter_luid: [number, number];
  is_primary: boolean;
  bounds_px: RectPx;
  work_area_px: RectPx;
  dpi: number;
  dpi_scale: number;
  refresh_hz: DisplayRefreshRate;
  supported_hz: Array<DisplayRefreshRate>;
  hdr_active: boolean;
}

export interface WindowInfo {
  hwnd: number;
  title: string;
  process_name: string;
  pid: number;
  bounds_px: RectPx;
  monitor_id: string | null;
  is_minimized: boolean;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export interface CaptureSourcesSnapshot {
  displays: Array<DisplayInfo>;
  windows: Array<WindowInfo>;
  mic_devices: Array<AudioDeviceInfo>;
  system_devices: Array<AudioDeviceInfo>;
}

export interface EncoderProfileSummary {
  ready: boolean;
  best_standard_backend: string | null;
  best_standard_fps_1080p: number | null;
  pristine_available: boolean;
}

export interface CapturePreferences {
  target: StartTargetRequest | null;
  fps_cap: number | null;
  record_mic: boolean;
  record_system: boolean;
  quality_mode?: "standard" | "pristine";
}

export type ThemePreference = "system" | "dark" | "light";

export interface AppSettings {
  global_hotkey: string;
  pause_hotkey: string;
  zoom_mark_hotkey?: string;
  theme?: ThemePreference;
  countdown_seconds: number;
  recordings_dir: string;
  show_debug_stats: boolean;
  first_run_completed?: boolean;
  mic_device_id?: string | null;
  system_device_id?: string | null;
  capture_prefs?: CapturePreferences;
}

export interface FirstRunGuidance {
  platform?: "windows" | "macos" | "linux";
  mic_device_count: number;
  is_elevated: boolean;
  screen_recording_permitted?: boolean;
  ffmpeg_ready: boolean;
  updater_configured: boolean;
  license_spdx: string;
  app_version: string;
}

export interface UpdateCheckResult {
  configured: boolean;
  available: boolean;
  version?: string;
  message: string;
}

export interface SettingsResponse {
  settings: AppSettings;
  hotkey_error?: string;
}

export type NoticeSeverity = "info" | "warning" | "critical";
export type PreflightNoticeKind =
  | "disk_low"
  | "disk_critical"
  | "hdr_sdr_tonemap"
  | "elevated_window"
  | "drm_protected"
  | "window_unavailable"
  | "throughput_exceeded";

export interface PreflightNotice {
  kind: PreflightNoticeKind;
  severity: NoticeSeverity;
  message: string;
  action_hint?: string;
}

export interface ThroughputAdvisory {
  sustainable: boolean;
  estimated_max_fps: number;
  suggested_fps_cap: number | null;
  warning: string | null;
}

export interface DiskSpaceStatus {
  free_bytes: number;
  estimated_mb_per_min: number;
  estimated_minutes_remaining: number;
  severity: "ok" | "warning" | "critical";
}

export interface PreflightReport {
  disk: DiskSpaceStatus;
  throughput?: ThroughputAdvisory;
  notices: Array<PreflightNotice>;
  can_start: boolean;
}

export type StartTargetRequest =
  | { kind: "display"; display_id: string }
  | { kind: "window"; hwnd: number }
  | { kind: "region"; rect_px: RectPx };

export interface StartRecordingRequest {
  target: StartTargetRequest;
  fps_cap: number | null;
  record_mic: boolean;
  record_system: boolean;
  mic_device_id?: string | null;
  system_device_id?: string | null;
  quality_mode?: "standard" | "pristine";
  include_cursor_for_debug?: boolean;
}

export type RecordingPhase = "idle" | "recording" | "paused";

export interface LiveDiagnostics {
  delivered_fps: number;
  target_fps: number;
  encode_latency_ms: number;
  avg_encode_latency_ms: number;
  p95_encode_latency_ms: number;
  max_encode_latency_ms: number;
  frames_received: number;
  frames_encoded: number;
  capture_dropped_frames: number;
  encoder_dropped_frames: number;
  total_dropped_frames: number;
  fragments_flushed: number;
  bytes_written: number;
  backend: string;
  zero_copy_d3d11: boolean;
}

export interface RecordingStatusPayload {
  phase: RecordingPhase;
  elapsed_ms: number;
  segment_count: number;
  folder?: string;
  auto_stop_reason?: string;
  warnings?: Array<string>;
  diagnostics?: LiveDiagnostics;
}

export interface RecordingSegment {
  start_us: number;
  end_us: number;
}

export interface CompletedRecording {
  folder: string;
  manifest_path: string;
  video_path: string;
  telemetry_path?: string;
  segments: Array<RecordingSegment>;
  active_duration_ms: number;
  frames_encoded: number;
  dropped_frames: number;
  audio_tracks: number;
  stop_reason?: string;
  warnings?: Array<string>;
}

export type CaptureTargetKind = "display" | "window" | "region";
export type MouseButton = "left" | "right" | "middle" | "x1" | "x2";
export type ButtonAction = "down" | "up";
export type PointerGestureKind = "click" | "drag";
export type WindowState = "normal" | "minimized" | "maximized" | "unknown";

export interface RecordingFolderSummary {
  folder: string;
  name: string;
  active_duration_ms: number;
  has_video: boolean;
  has_telemetry: boolean;
  target_kind?: CaptureTargetKind;
  width: number;
  height: number;
}

export interface ManifestMonitor {
  id: string;
  bounds_px: RectPx;
  dpi_scale: number;
  refresh_hz: DisplayRefreshRate;
  supported_hz: Array<number>;
}

export interface ManifestWindow {
  hwnd_token: string;
  title: string;
  process: string;
}

export interface CaptureTargetManifest {
  kind: CaptureTargetKind;
  monitor?: ManifestMonitor;
  window?: ManifestWindow;
  crop_rect_px?: RectPx;
  output_size_px: { width: number; height: number };
}

export interface WebcamTrackMetadata {
  file: string;
  width: number;
  height: number;
  start_us: number;
  device_name?: string;
}

export interface WebcamAssetInfo {
  path: string;
  media_url: string;
}

export type WebcamShape = "circle" | "rounded_rect" | "square" | "unknown";
export type WebcamZoomBehavior = "keep" | "shrink" | "dodge" | "unknown";

export interface WebcamSettings {
  enabled: boolean;
  video_path?: string | null;
  start_offset_ms: number;
  shape: WebcamShape;
  pos_x: number;
  pos_y: number;
  size_ratio: number;
  corner_radius_px: number;
  mirror_x: boolean;
  crop_zoom: number;
  border_width_px: number;
  border_color: string;
  shadow_opacity: number;
  zoom_behavior: WebcamZoomBehavior;
  shrink_scale: number;
}

export type ShortcutHudPosition =
  | "bottom_center"
  | "bottom_left"
  | "bottom_right"
  | "top_center"
  | "unknown";

export interface ShortcutCapEvent {
  id: string;
  t_us: number;
  duration_ms: number;
  label: string;
}

export interface ShortcutHudSettings {
  enabled: boolean;
  position: ShortcutHudPosition;
  font_size_px: number;
  hold_ms: number;
  events: Array<ShortcutCapEvent>;
}

export type CaptionStyle = "minimal" | "highlight_word" | "boxed" | "unknown";
export type CaptionPosition = "bottom" | "top" | "center" | "unknown";

export interface CaptionWord {
  start_us: number;
  end_us: number;
  text: string;
}

export interface CaptionSegment {
  id: string;
  start_us: number;
  end_us: number;
  text: string;
  words: Array<CaptionWord>;
}

export interface CaptionSettings {
  enabled: boolean;
  style: CaptionStyle;
  position: CaptionPosition;
  font_size_px: number;
  max_words_per_line: number;
  model_id: string;
  segments: Array<CaptionSegment>;
}

export interface CaptionModelInfo {
  id: string;
  label: string;
  size_mb: number;
  filename: string;
  url: string;
  installed: boolean;
  path?: string | null;
}

export interface CaptionModelsResponse {
  models_dir: string;
  whisper_cli_path?: string | null;
  models: Array<CaptionModelInfo>;
}

export interface OfflineTranscriptionResult {
  engine: string;
  segments: Array<CaptionSegment>;
  note?: string | null;
}

export interface RecordingManifestData {
  schema_version: number;
  qpc_freq: number;
  t0_qpc: number;
  segments: Array<RecordingSegment>;
  target?: CaptureTargetManifest;
  webcam?: WebcamTrackMetadata;
  video?: {
    file: string;
    codec: string;
    chroma: string;
    width: number;
    height: number;
    fps_cap?: number;
    vfr: boolean;
    color_space: string;
    dropped_frames: number;
  };
}

export interface CursorShapeDef {
  id: number;
  hash: string;
  hotspot_x: number;
  hotspot_y: number;
  w: number;
  h: number;
  system_kind?: string;
  png_file?: string;
}

export interface TimedButton {
  t_us: number;
  x: number;
  y: number;
  button: MouseButton;
  action: ButtonAction;
}

export interface DerivedGesture {
  kind: PointerGestureKind;
  button: MouseButton;
  down_t_us: number;
  up_t_us?: number;
  down_x: number;
  down_y: number;
  up_x: number;
  up_y: number;
}

export interface TimedCursorShape {
  t_us: number;
  shape_id: number;
  visible: boolean;
}

export interface TimedWindowBounds {
  t_us: number;
  bounds: {
    window_id: number;
    rect_px: RectPx;
    is_foreground: boolean;
    state: WindowState;
  };
}

export interface TimedFocusRect {
  t_us: number;
  focus: {
    rect_px: RectPx;
    uia_control_type: string;
  };
}

export interface TimedCaretRect {
  t_us: number;
  caret: {
    rect_px: RectPx;
  };
}

export interface TimedMarker {
  t_us: number;
  marker: {
    kind: string;
    metadata?: Record<string, unknown>;
  };
}

export interface TelemetryTimelineData {
  qpc_freq: number;
  t0_qpc: number;
  duration_us: number;
  move_t_us: Array<number>;
  move_x: Array<number>;
  move_y: Array<number>;
  buttons: Array<TimedButton>;
  derived_gestures: Array<DerivedGesture>;
  cursor_shapes: Array<TimedCursorShape>;
  cursor_shape_defs: Record<string, CursorShapeDef>;
  window_bounds: Array<TimedWindowBounds>;
  focus_rects: Array<TimedFocusRect>;
  caret_rects: Array<TimedCaretRect>;
  markers: Array<TimedMarker>;
  heartbeats_count: number;
  unknown_records_skipped: number;
  recovered_cleanly: boolean;
}

export interface TelemetryDebugSession {
  folder: string;
  media_url: string | null;
  has_telemetry: boolean;
  frame_rate_hint: number;
  manifest: RecordingManifestData;
  timeline: TelemetryTimelineData;
  cursor_bitmap_urls?: Record<string, string>;
}

export interface EditRange {
  src_in_us: number;
  src_out_us: number;
}

export interface SpeedSegment {
  id: string;
  start_us: number;
  end_us: number;
  rate: number;
}

export interface AudioWaveformPeaks {
  kind: "system" | "mic";
  start_us: number;
  duration_us: number;
  bucket_count: number;
  peaks: Array<number>;
}

export interface SilenceRange {
  start_us: number;
  end_us: number;
}

export type PrivacyMaskKind = "pixelate" | "blur" | "solid" | "unknown";

export interface PrivacyMask {
  id: string;
  start_us: number;
  end_us: number;
  kind: PrivacyMaskKind;
  x: number;
  y: number;
  width: number;
  height: number;
  strength: number;
  corner_radius_px: number;
  color: string;
}

export type AnnotationKind = "arrow" | "box" | "callout" | "unknown";

export interface AnnotationItem {
  id: string;
  start_us: number;
  end_us: number;
  kind: AnnotationKind;
  x: number;
  y: number;
  x2: number;
  y2: number;
  color: string;
  stroke_width_px: number;
  text: string;
  font_size_px: number;
}

export type CursorRenderer = "vector" | "bitmap";

export interface SpringSettings {
  stiffness: number;
  damping: number;
}

export interface IdleHideSettings {
  enabled: boolean;
  after_ms: number;
  fade_ms: number;
}

export type ClickEffectStyle =
  | "ripple"
  | "double_ring"
  | "spotlight"
  | "burst"
  | "unknown";

export interface RippleSettings {
  enabled: boolean;
  style?: ClickEffectStyle;
  color?: string;
  radius: number;
  duration_ms: number;
  opacity: number;
}

export interface CursorSettings {
  renderer: CursorRenderer;
  size: number;
  keep_size_constant_on_zoom?: boolean;
  sway_strength?: number;
  click_bounce_strength?: number;
  motion_blur_strength?: number;
  loop_cursor?: boolean;
  spring: SpringSettings;
  idle_hide: IdleHideSettings;
  ripple: RippleSettings;
}

export interface AutoZoomTriggers {
  click: boolean;
  focus: boolean;
  caret: boolean;
  zoom_mark?: boolean;
}

export type EasingCurve =
  | "linear"
  | "ease_in"
  | "ease_out"
  | "ease_in_out"
  | "cubic_out"
  | "spring"
  | "unknown";

export interface ZoomEase {
  duration_ms: number;
  curve: EasingCurve;
}

export interface AutoZoomSettings {
  enabled: boolean;
  triggers: AutoZoomTriggers;
  scale: number;
  hold_ms: number;
  min_gap_ms: number;
  ease_in: ZoomEase;
  ease_out: ZoomEase;
  allow_upscaling: boolean;
}

export type ZoomSegmentOrigin = "auto" | "manual";

export type ZoomTarget =
  | { kind: "follow_cursor"; dead_zone: number }
  | { kind: "fixed_rect"; rect: RectPx };

export interface ZoomSegment {
  id: string;
  origin: ZoomSegmentOrigin;
  edited: boolean;
  start_us: number;
  end_us: number;
  scale: number;
  target: ZoomTarget;
  ease_in: ZoomEase;
  ease_out: ZoomEase;
}

export interface ZoomSettings {
  auto: AutoZoomSettings;
  segments: Array<ZoomSegment>;
}

export interface GradientStop {
  offset: number;
  color: string;
}

export type FrameBackground =
  | { kind: "solid"; color: string }
  | { kind: "gradient"; angle_deg: number; stops: Array<GradientStop> }
  | { kind: "image"; path: string };

export interface ShadowSettings {
  blur: number;
  opacity: number;
  offset_y: number;
}

export type AspectRatioPreset =
  | "auto"
  | "ratio_16x9"
  | "ratio_9x16"
  | "ratio_1x1"
  | "ratio_4x5"
  | "ratio_4x3"
  | "unknown";

export type DeviceFrameKind =
  | "none"
  | "window_dark"
  | "window_light"
  | "browser"
  | "phone"
  | "unknown";

export interface SourceCrop {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface PaddingSides {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

export interface DesktopWallpaperInfo {
  path: string;
  media_url: string;
}

export interface FrameSettings {
  background: FrameBackground;
  padding_px: number;
  padding_sides?: PaddingSides | null;
  corner_radius_px: number;
  shadow: ShadowSettings;
  aspect_ratio?: AspectRatioPreset;
  crop?: SourceCrop;
  device_frame?: DeviceFrameKind;
}

export interface SystemAudioSettings {
  volume: number;
  muted: boolean;
}

export interface MicAudioSettings {
  volume: number;
  muted: boolean;
  denoise_rnnoise: boolean;
}

export interface AudioTracksSettings {
  system: SystemAudioSettings;
  mic: MicAudioSettings;
}

export interface AudioProjectSettings {
  tracks: AudioTracksSettings;
}

export interface ExportSettings {
  preset: string;
  resolution: { width: number; height: number };
  fps: number;
  codec: string;
  quality: number;
}

export interface ProjectFile {
  schema_version: number;
  recording_path: string;
  edits: Array<EditRange>;
  speed_segments?: Array<SpeedSegment>;
  privacy_masks?: Array<PrivacyMask>;
  annotations?: Array<AnnotationItem>;
  webcam?: WebcamSettings;
  shortcut_hud?: ShortcutHudSettings;
  captions?: CaptionSettings;
  cursor: CursorSettings;
  zoom: ZoomSettings;
  frame: FrameSettings;
  audio: AudioProjectSettings;
  export: ExportSettings;
}

export interface ProjectSummary {
  project_path: string;
  recording_path: string;
  name: string;
  edit_count: number;
  zoom_segment_count: number;
  modified_ms?: number;
  duration_us?: number;
  width?: number;
  height?: number;
  recording_missing?: boolean;
  imported?: boolean;
  thumbnail_url?: string | null;
}

export interface EditorProjectWorkspace {
  project_path: string;
  recording_folder: string;
  media_url: string | null;
  webcam_url?: string | null;
  frame_rate_hint: number;
  duration_us: number;
  click_timestamps_us?: Array<number>;
  manifest: RecordingManifestData;
  project: ProjectFile;
  created_new: boolean;
}

export type ProxyStatusPayload =
  | { state: "idle" }
  | { state: "generating" }
  | { state: "ready"; proxy_path: string }
  | { state: "failed"; error: string };

export interface ProxyStatusEvent {
  recording_folder: string;
  status: ProxyStatusPayload;
}

export interface PreviewSampleMeta {
  index: number;
  pts_us: number;
  duration_us: number;
  is_keyframe: boolean;
  keyframe_index: number;
}

export interface PreviewAudioTrack {
  kind: "system" | "mic";
  url: string;
  sample_rate: number;
  channels: number;
  start_us: number;
}

export interface PreviewIndexPayload {
  recording_folder: string;
  is_proxy: boolean;
  proxy_status: ProxyStatusPayload;
  codec: string;
  description_b64: string;
  width: number;
  height: number;
  duration_us: number;
  frame_rate_hint: number;
  samples_base_url: string;
  sample_count: number;
  samples: Array<PreviewSampleMeta>;
  audio_tracks: Array<PreviewAudioTrack>;
}

export type ExportJobPhase =
  | "idle"
  | "running"
  | "cancelling"
  | "completed"
  | "cancelled"
  | "failed";

export interface StartExportRequest {
  recording_folder: string;
  project: ProjectFile;
  preset: string;
  output_width?: number;
  output_height?: number;
  fps?: number;
  quality?: number;
  gif_max_width?: number;
  file_name?: string;
}

export interface ExportJobStatus {
  job_id: number;
  phase: ExportJobPhase;
  recording_folder: string;
  output_path: string;
  output_dir: string;
  file_name: string;
  preset: string;
  preset_label: string;
  width: number;
  height: number;
  fps: number;
  frames_rendered: number;
  frames_encoded: number;
  total_frames: number;
  progress_pct: number;
  elapsed_ms: number;
  eta_ms: number | null;
  bytes_written: number | null;
  has_audio: boolean;
  audio_rnnoise_applied: boolean;
  error?: string;
}

interface TauriGlobal {
  core?: {
    invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  };
  event?: {
    listen: <T>(
      event: string,
      handler: (ev: { payload: T }) => void,
    ) => Promise<() => void>;
  };
}

function getTauriGlobal(): TauriGlobal | undefined {
  if (typeof window === "undefined") {
    return undefined;
  }
  return (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__;
}

export function isTauriRuntime(): boolean {
  if (typeof window === "undefined") {
    return false;
  }
  return isTauri() || Boolean(getTauriGlobal()?.core?.invoke);
}

export async function invokeCommand<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (typeof window !== "undefined" && isTauri()) {
    return tauriInvoke<T>(cmd, args);
  }
  const fallback = getTauriGlobal()?.core?.invoke;
  if (fallback) {
    return fallback<T>(cmd, args);
  }
  throw new Error(`Tauri runtime unavailable for command '${cmd}'`);
}

export async function listenEvent<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  if (typeof window !== "undefined" && isTauri()) {
    return tauriListen<T>(event, (ev) => handler(ev.payload));
  }
  const fallback = getTauriGlobal()?.event?.listen;
  if (fallback) {
    return fallback<T>(event, (ev) => handler(ev.payload));
  }
  return () => {};
}

export const PREVIEW_FALLBACK_SOURCES: CaptureSourcesSnapshot = {
  displays: [
    {
      id: String.raw`\\.\DISPLAY1`,
      friendly_name: "Primary Display",
      hmonitor: 1,
      adapter_luid: [0, 1],
      is_primary: true,
      bounds_px: { x: 0, y: 0, width: 2560, height: 1440 },
      work_area_px: { x: 0, y: 0, width: 2560, height: 1400 },
      dpi: 144,
      dpi_scale: 1.5,
      refresh_hz: { num: 165_000, den: 1000 },
      supported_hz: [
        { num: 60_000, den: 1000 },
        { num: 120_000, den: 1000 },
        { num: 144_000, den: 1000 },
        { num: 165_000, den: 1000 },
      ],
      hdr_active: false,
    },
  ],
  windows: [
    {
      hwnd: 1001,
      title: "Acuta - Visual Studio Code",
      process_name: "Code.exe",
      pid: 4000,
      bounds_px: { x: 120, y: 80, width: 1920, height: 1080 },
      monitor_id: String.raw`\\.\DISPLAY1`,
      is_minimized: false,
    },
  ],
  mic_devices: [{ id: "default-mic", name: "Microphone", is_default: true }],
  system_devices: [{ id: "default-sys", name: "Speakers", is_default: true }],
};
