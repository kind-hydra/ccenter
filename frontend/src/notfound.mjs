import { initScene } from "./scene.mjs";
const el = document.getElementById("req");
if (el) { let p = location.pathname; try { p = decodeURIComponent(p); } catch (_) {} el.textContent = '"' + p + '"'; }
initScene();
