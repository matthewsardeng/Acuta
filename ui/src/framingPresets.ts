import type {
  AspectRatioPreset,
  DeviceFrameKind,
  FrameBackground,
} from "./ipc";

export interface AspectRatioPresetOption {
  id: AspectRatioPreset;
  label: string;
}

export const ASPECT_RATIO_PRESETS: ReadonlyArray<AspectRatioPresetOption> = [
  { id: "auto", label: "Auto" },
  { id: "ratio_16x9", label: "16:9" },
  { id: "ratio_9x16", label: "9:16" },
  { id: "ratio_1x1", label: "1:1" },
  { id: "ratio_4x5", label: "4:5" },
  { id: "ratio_4x3", label: "4:3" },
];

export interface DeviceFrameOption {
  id: DeviceFrameKind;
  label: string;
}

export const DEVICE_FRAME_OPTIONS: ReadonlyArray<DeviceFrameOption> = [
  { id: "none", label: "None" },
  { id: "window_dark", label: "Window Dark" },
  { id: "window_light", label: "Window Light" },
  { id: "browser", label: "Browser" },
  { id: "phone", label: "Phone Bezel" },
];

export interface StudioWallpaperPreset {
  id: string;
  label: string;
  angleDeg: number;
  startColor: string;
  endColor: string;
}

export const STUDIO_WALLPAPER_PRESETS: ReadonlyArray<StudioWallpaperPreset> = [
  {
    id: "obsidian-slate",
    label: "Obsidian Slate",
    angleDeg: 135,
    startColor: "#111216",
    endColor: "#262832",
  },
  {
    id: "studio-mist",
    label: "Studio Mist",
    angleDeg: 145,
    startColor: "#e8eaef",
    endColor: "#cfd4df",
  },
  {
    id: "graphite-diag",
    label: "Graphite Diagonal",
    angleDeg: 120,
    startColor: "#1b1c20",
    endColor: "#3a3c46",
  },
  {
    id: "warm-alabaster",
    label: "Warm Alabaster",
    angleDeg: 160,
    startColor: "#f3f1ec",
    endColor: "#dfd9ce",
  },
  {
    id: "midnight-indigo",
    label: "Midnight Indigo",
    angleDeg: 135,
    startColor: "#0f172a",
    endColor: "#1e293b",
  },
  {
    id: "nordic-fog",
    label: "Nordic Fog",
    angleDeg: 130,
    startColor: "#d8dee9",
    endColor: "#aeb9cc",
  },
  {
    id: "crimson-dusk",
    label: "Crimson Dusk",
    angleDeg: 135,
    startColor: "#1f1215",
    endColor: "#3b1d24",
  },
  {
    id: "sandstone",
    label: "Sandstone",
    angleDeg: 140,
    startColor: "#2d2823",
    endColor: "#4f463d",
  },
];

export function wallpaperPresetToBackground(
  preset: StudioWallpaperPreset,
): FrameBackground {
  return {
    kind: "gradient",
    angle_deg: preset.angleDeg,
    stops: [
      { offset: 0, color: preset.startColor },
      { offset: 1, color: preset.endColor },
    ],
  };
}
