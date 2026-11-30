// Runs before the app loads so the window never flashes the wrong theme.
(function () {
  try {
    var saved = localStorage.getItem("opcoda.theme") || "dark";
    var dark = saved === "dark" || (saved === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.classList.toggle("dark", dark);
  } catch (e) {
    document.documentElement.classList.add("dark");
  }
})();
