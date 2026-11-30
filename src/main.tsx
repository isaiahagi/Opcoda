import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./index.css";

// Behave like a desktop app: only text fields and selected text get a context menu.
document.addEventListener("contextmenu", (event) => {
  const target = event.target as HTMLElement;
  const editable = target.closest("input, textarea, [contenteditable=true]");
  if (!editable && !window.getSelection()?.toString()) event.preventDefault();
});
// Dropping a file onto the window must not navigate away from the app.
for (const type of ["dragover", "drop"]) {
  window.addEventListener(type, (event) => event.preventDefault());
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
