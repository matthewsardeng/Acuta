import { Match, Switch, onMount } from "solid-js";
import "./App.css";
import { CaptureBar } from "./components/CaptureBar";
import { EditorShell } from "./components/EditorShell";
import { RecordingPill } from "./components/RecordingPill";
import { RegionOverlay } from "./components/RegionOverlay";
import { TelemetryDebugViewer } from "./components/TelemetryDebugViewer";
import { invokeCommand, isTauriRuntime } from "./ipc";
import type { SettingsResponse } from "./ipc";
import { applyThemePreference } from "./styles/theme";

type AppView = "capture" | "region" | "pill" | "debug-viewer" | "editor";

function resolveView(): AppView {
  if (typeof window === "undefined") {
    return "capture";
  }
  const view = new URLSearchParams(window.location.search).get("view");
  if (
    view === "region" ||
    view === "pill" ||
    view === "debug-viewer" ||
    view === "editor"
  ) {
    document.documentElement.dataset.view = view;
    return view;
  }
  document.documentElement.dataset.view = "capture";
  return "capture";
}

export function App() {
  const view = resolveView();

  onMount(() => {
    applyThemePreference("system");
    if (!isTauriRuntime()) {
      return;
    }
    void invokeCommand<SettingsResponse>("get_settings")
      .then((res) => {
        applyThemePreference(res.settings.theme ?? "system");
      })
      .catch(() => {});
  });

  return (
    <Switch fallback={<CaptureBar />}>
      <Match when={view === "region"}>
        <RegionOverlay />
      </Match>
      <Match when={view === "pill"}>
        <RecordingPill />
      </Match>
      <Match when={view === "debug-viewer"}>
        <TelemetryDebugViewer />
      </Match>
      <Match when={view === "editor"}>
        <EditorShell />
      </Match>
    </Switch>
  );
}
