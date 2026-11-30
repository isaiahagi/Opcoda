import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Theme } from "./types";

const media = window.matchMedia("(prefers-color-scheme: dark)");
let current: Theme = "dark";

function paint() {
  const dark = current === "dark" || (current === "system" && media.matches);
  document.documentElement.classList.toggle("dark", dark);
}

media.addEventListener("change", paint);

export function applyTheme(theme: Theme) {
  const changed = theme !== current;
  current = theme;
  paint();
  try {
    localStorage.setItem("opcoda.theme", theme);
  } catch {
    // Storage can be unavailable; the saved setting still applies after load.
  }
  // Match the window's title bar.
  if (changed || theme === "system") {
    void getCurrentWindow()
      .setTheme(theme === "system" ? null : theme)
      .then(paint)
      .catch(() => {});
  }
}

export function syncWindowTheme(theme: Theme) {
  current = theme;
  void getCurrentWindow()
    .setTheme(theme === "system" ? null : theme)
    .catch(() => {});
  paint();
}
