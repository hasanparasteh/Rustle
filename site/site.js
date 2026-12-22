const $ = (selector) => document.querySelector(selector);
const menu = $("#menu");
function toggleMenu(open) {
  menu.setAttribute("aria-expanded", open);
  $("#nav").classList.toggle("open", open);
}
menu.onclick = () => toggleMenu(menu.getAttribute("aria-expanded") !== "true");
document.addEventListener("click", (e) => {
  if (!menu.contains(e.target)) toggleMenu(false);
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") toggleMenu(false);
});

for (const tab of document.querySelectorAll("[aria-pressed]")) {
  tab.onclick = () => {
    for (const button of tab.parentElement.querySelectorAll("[aria-pressed]"))
      button.setAttribute("aria-pressed", button === tab);
    if (tab.dataset.view) {
      $("#read").hidden = tab.dataset.view !== "read";
      $("#write").hidden = !$("#read").hidden;
    } else {
      const headless = tab.dataset.mode === "headless";
      $("#mode").textContent = headless
        ? 'export RUSTLE_TOKEN="$(openssl rand -hex 32)"\ncargo run --release --locked --no-default-features --features sqlite'
        : "rustup target add wasm32-unknown-unknown\ncargo run --release --locked";
      $("#hint").textContent = headless
        ? "Save the token privately and use it to authorize writes. Open /docs/ for examples."
        : "Open /admin to write and /docs/ to explore the API.";
    }
  };
}
$("#copy").onclick = async function () {
  try {
    await navigator.clipboard.writeText($("#commands").textContent);
    this.textContent = "Copied";
  } catch {
    const range = document.createRange();
    range.selectNodeContents($("#commands"));
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    this.textContent = "Selected";
  }
  setTimeout(() => (this.textContent = "Copy"), 1800);
};

for (const height of [55, 42, 89, 61, 97, 43, 78, 95, 52, 68, 35, 50]) {
  const bar = $(".wave").appendChild(document.createElement("span"));
  bar.style.height = height + "%";
  bar.style.animationDelay = -height / 36 + "s";
}
for (const diagram of document.querySelectorAll(".diagram")) {
  for (const n of [-1, 0, 1]) {
    const layer = diagram.appendChild(document.createElement("span"));
    layer.style.cssText =
      "--n:" +
      (1 + 0.23 * n) +
      ";--y:" +
      n * 22 +
      "px;--delay:" +
      (-4 + n * (diagram.classList.contains("nodes") ? 4 : 0.8)) +
      "s";
  }
}

const motion = $("#motion");
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
let paused = reduced.matches;
const reveal = new IntersectionObserver((entries) => {
  for (const entry of entries)
    if (entry.isIntersecting) {
      if (!paused) entry.target.classList.add("enter");
      reveal.unobserve(entry.target);
    }
});
for (const el of document.querySelectorAll(".intro > *, .chip, .pad, article, .console, footer")) {
  if (el.closest(".intro"))
    el.style.animationDelay = Array.from(el.parentElement.children).indexOf(el) * 70 + "ms";
  reveal.observe(el);
}
const sectionObserver = new IntersectionObserver(
  (entries) => {
    for (const entry of entries)
      if (entry.isIntersecting) {
        for (const link of document.querySelectorAll("nav a"))
          link.classList.toggle("active", link.hash === "#" + entry.target.id);
      }
  },
  { rootMargin: "-15% 0px -45%" },
);
document.querySelectorAll("main > section").forEach((s) => sectionObserver.observe(s));

// Orthographic projection of the API, storage and presentation planes.
const canvas = $("#model");
const ctx = canvas.getContext("2d");
const tau = Math.PI * 2;
let angle = 0.53,
  tilt = 0.4,
  time = 0,
  drag = null,
  frame,
  visible = true,
  last = 0;
function draw() {
  const w = canvas.width,
    h = canvas.height,
    unit = Math.min(w / 690, h / 565);
  ctx.resetTransform();
  ctx.clearRect(0, 0, w, h);
  ctx.translate(w / 2, h * 0.505);
  ctx.scale(unit, unit);
  const c = Math.cos(angle),
    s = Math.sin(angle),
    v = Math.sin(tilt),
    u = Math.cos(tilt);
  const project = ([x, y, z]) => [x * c - z * s, (x * s + z * c) * v - y * u];
  function line(points, color, width = 1, fill = null) {
    ctx.beginPath();
    for (const p of points) ctx.lineTo(...p);
    if (fill) {
      ctx.closePath();
      ctx.fillStyle = fill;
      ctx.fill();
    }
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.stroke();
  }
  const route = (points, ...style) => line(points.map(project), ...style);
  function pin(x, y, r = 2, color = "#aab1ff") {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, tau);
    ctx.fill();
  }
  function plane(x, y, z, a, b) {
    return [
      [x - a, y, z - b],
      [x + a, y, z - b],
      [x + a, y, z + b],
      [x - a, y, z + b],
      [x - a, y, z - b],
    ];
  }
  function box(x, y, z, a, b, height, color, fill) {
    const base = plane(x, y, z, a, b),
      top = plane(x, y + height, z, a, b);
    route(base, color, 0.8);
    for (let i = 0; i < 4; i++) route([base[i], top[i]], color, 0.85);
    route(top, color, 1.15, fill);
    return top;
  }
  function ring(radius, y, from, to, width, color) {
    const points = [];
    for (let i = 0; i <= 120; i++) {
      const a = from + ((to - from) * i) / 120;
      points.push([radius * Math.cos(a), radius * v * Math.sin(a) - y * u]);
    }
    line(points, color, width);
  }
  // Alignment guides and the back arcs.
  ctx.setLineDash([4, 6]);
  for (const n of [-1, 1]) {
    line(
      [
        [n * 276, -178],
        [n * 174, -178],
        [n * 174, 150],
        [n * 279, 150],
      ],
      "#adadbb80",
    );
    line(
      [
        [n * 102, 224],
        [n * 102, 110],
      ],
      "#9d9dac8a",
    );
    pin(n * 276, -178);
    pin(n * 279, 150);
  }
  for (const corner of plane(0, 0, 0, 139, 112).slice(0, 4))
    route(
      [
        [corner[0], -162, corner[2]],
        [corner[0], 166, corner[2]],
      ],
      "#a4a8d875",
    );
  ctx.setLineDash([]);
  const lift = 21 * Math.sin(time * 0.75);
  ring(290, -62, Math.PI, tau, 2.1, "#e1e2ff60");
  ring(260, 66, Math.PI, tau, 3.8, "#f0f0fbbb");
  for (let i = 0; i < 9; i++) {
    const t = (i * tau) / 9 - time * 0.12;
    const a = 6 + (i % 3) * 3;
    box(Math.cos(t) * 244, Math.sin(time + i) * 24, Math.sin(t) * 244, a, a, a * 2, "#bdbdd598", "#8d92ac26");
  }
  for (const n of [-1, 0, 1]) {
    const y = n * (104 + lift * 0.36) - 11;
    const plate = box(0, y, 0, 139, 112, 22, n ? "#d3d5eb9a" : "#b9bdff", "#1c1c2ebe");
    for (const p of plate.slice(0, 4)) pin(...project(p), 2.3, "#eff0ff");
    for (let x = -120; x <= 120; x += 24)
      route(
        [
          [x, y + 22, -112],
          [x, y + 22, 112],
        ],
        "#aab6ff24",
        0.75,
      );
    for (let z = -96; z <= 96; z += 24)
      route(
        [
          [-139, y + 22, z],
          [139, y + 22, z],
        ],
        "#b2bbff26",
        0.75,
      );
    if (n === 0) {
      ctx.shadowColor = "#8c9aff";
      ctx.shadowBlur = 14 * unit;
      route(plate, "#9da7ff", 1.9, "#747bff33");
      ctx.shadowBlur = 0;
    }
  }
  // Keep the mark on the top face as the stack rotates.
  const y = 126 + lift * 0.36;
  const logo = new Path2D("M9 10h15a7 7 0 0 1 0 14h-6l4-5h2a2 2 0 0 0 0-4H9Z");
  const stem = new Path2D("M9 18h10L9 31zm10 8h7l5 5h-7z");
  ctx.save();
  ctx.translate(...project([0, y, 0]));
  ctx.transform(c, s * v, -s, c * v, 0, 0);
  ctx.scale(4.4, 4.4);
  ctx.translate(-20, -20);
  ctx.fillStyle = "#c2c7ff";
  ctx.fill(logo);
  ctx.fillStyle = "#9ea8ff";
  ctx.fill(stem);
  ctx.restore();
  ring(290, -62, 0, Math.PI, 2.5, "#b8b9d090");
  ctx.shadowBlur = 10 * unit;
  ctx.shadowColor = "#9a98ed99";
  ring(260, 66, 0, Math.PI, 4, "#e7e7f7e0");
  ctx.shadowBlur = 0;
  for (const n of [-1, 1]) {
    const a = time * 0.8 + n * 1.6;
    pin(Math.cos(a) * 290, Math.sin(a) * 290 * v + 62 * u, 4, "#d1d2ff");
  }
}
function tick(t) {
  if (t - last > 32) {
    const delta = Math.min((t - last) / 1000, 0.06);
    time += delta;
    if (!drag) angle += delta * 0.15;
    last = t;
    draw();
  }
  frame = requestAnimationFrame(tick);
}
function syncMotion() {
  cancelAnimationFrame(frame);
  document.documentElement.classList.toggle("paused", paused);
  motion.title = paused ? "Play animations" : "Pause animations";
  motion.setAttribute("aria-label", motion.title);
  motion.querySelector("path").setAttribute("d", paused ? "M7 4L19 12 7 20Z" : "M8 5v14m8-14v14");
  if (visible && !paused && !document.hidden) frame = requestAnimationFrame(tick);
}
motion.hidden = false;
motion.onclick = () => {
  paused = !paused;
  syncMotion();
};
reduced.onchange = () => {
  paused = reduced.matches;
  syncMotion();
};
document.addEventListener("visibilitychange", syncMotion);
new IntersectionObserver(([entry]) => {
  visible = entry.isIntersecting;
  syncMotion();
}).observe(canvas);
new ResizeObserver(() => {
  const scale = Math.min(2, devicePixelRatio);
  canvas.width = canvas.clientWidth * scale;
  canvas.height = canvas.clientHeight * scale;
  draw();
}).observe(canvas);
canvas.onpointerdown = (e) => {
  canvas.setPointerCapture(e.pointerId);
  drag = { x: e.clientX, y: e.clientY, angle, tilt };
};
canvas.onpointermove = (e) => {
  if (!drag) return;
  angle = drag.angle + (e.clientX - drag.x) * 0.009;
  tilt = Math.min(0.72, Math.max(0.15, drag.tilt + (e.clientY - drag.y) * 0.004));
  draw();
};
canvas.onlostpointercapture = () => (drag = null);
syncMotion();
