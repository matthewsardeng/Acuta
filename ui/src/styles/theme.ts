import type { ThemePreference } from "../ipc";

let activeMediaQuery: MediaQueryList | null = null;
let activeMediaListener: ((ev: MediaQueryListEvent) => void) | null = null;

function resolveEffectiveTheme(pref: ThemePreference): "dark" | "light" {
  if (pref === "dark" || pref === "light") {
    return pref;
  }
  if (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function"
  ) {
    return window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  }
  return "dark";
}

export function applyThemePreference(pref: ThemePreference): "dark" | "light" {
  const effective = resolveEffectiveTheme(pref);
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = effective;
    document.documentElement.dataset.themePref = pref;
  }
  if (activeMediaQuery && activeMediaListener) {
    activeMediaQuery.removeEventListener("change", activeMediaListener);
    activeMediaQuery = null;
    activeMediaListener = null;
  }
  if (
    pref === "system" &&
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function"
  ) {
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const listener = (ev: MediaQueryListEvent) => {
      document.documentElement.dataset.theme = ev.matches ? "light" : "dark";
    };
    mq.addEventListener("change", listener);
    activeMediaQuery = mq;
    activeMediaListener = listener;
  }
  return effective;
}

export function cycleThemePreference(pref: ThemePreference): ThemePreference {
  if (pref === "dark") {
    return "light";
  }
  if (pref === "light") {
    return "system";
  }
  return "dark";
}

export function formatThemeLabel(pref: ThemePreference): string {
  if (pref === "light") {
    return "Light";
  }
  if (pref === "dark") {
    return "Dark";
  }
  return "System";
}
