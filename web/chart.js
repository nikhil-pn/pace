// A small line chart in SVG: one series, an optional reference line, hollow
// marks for refused rounds, and a crosshair for pointer and keyboard.

const SVG = "http://www.w3.org/2000/svg";
const observers = new WeakMap();
const PAD = { top: 26, right: 64, bottom: 30, left: 52 };

function add(parent, tag, attributes = {}, text) {
  const node = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  if (text !== undefined) node.textContent = text;
  parent.append(node);
  return node;
}

/**
 * @param {HTMLElement} host
 * @param {object} chart
 * @param {{value: number, refused: boolean, tick?: string, tip: string[]}[]} chart.points
 *   `tip` is the value first, then what it means.
 * @param {number[]} chart.ticks      y axis values, lowest first
 * @param {{value: number, label: string}} [chart.reference]
 * @param {string} chart.label        description for screen readers
 * @param {(index: number) => void} [chart.onSelect]
 * @returns {(index: number) => void} call it to mark a point as selected
 */
export function drawChart(host, { points, ticks, reference, label, onSelect }) {
  const tooltip = document.createElement("div");
  tooltip.className = "tooltip";
  let selected = -1;
  let geometry;

  function draw() {
    const width = host.clientWidth;
    const height = Math.max(230, Math.min(380, width * 0.42));
    const right = width - PAD.right;
    const bottom = height - PAD.bottom;
    const low = ticks[0];
    const high = ticks.at(-1);
    const x = (i) => PAD.left + (i / (points.length - 1)) * (right - PAD.left);
    const y = (v) => bottom - ((v - low) / (high - low)) * (bottom - PAD.top);

    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    svg.setAttribute("height", height);
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", label);

    for (const tick of ticks) {
      add(svg, "line", {
        x1: PAD.left,
        x2: right,
        y1: y(tick),
        y2: y(tick),
        stroke: "var(--line)",
      });
      add(
        svg,
        "text",
        { x: PAD.left - 10, y: y(tick) + 4, "text-anchor": "end" },
        tick.toLocaleString("en"),
      );
    }
    points.forEach((point, i) => {
      if (!point.tick) return;
      add(svg, "text", { x: x(i), y: height - 6, "text-anchor": "middle" }, point.tick);
    });

    const path = points.map((p, i) => `${x(i)},${y(p.value)}`).join(" ");
    if (reference) {
      const level = y(reference.value);
      add(svg, "polygon", {
        points: `${PAD.left},${level} ${path} ${right},${level}`,
        fill: "var(--primary)",
        opacity: 0.4,
      });
      add(svg, "line", {
        x1: PAD.left,
        x2: right,
        y1: level,
        y2: level,
        stroke: "var(--muted)",
        "stroke-width": 1.5,
        "stroke-dasharray": "6 4",
      });
      add(svg, "text", { x: right, y: level + 18, "text-anchor": "end" }, reference.label);
    }
    add(svg, "polyline", {
      points: path,
      fill: "none",
      stroke: "var(--series)",
      "stroke-width": 2,
      "stroke-linejoin": "round",
      "stroke-linecap": "round",
    });

    const hair = add(svg, "line", {
      y1: PAD.top - 8,
      y2: bottom,
      stroke: "var(--muted)",
      visibility: "hidden",
    });
    const refused = points.flatMap((p, i) => (p.refused ? [i] : []));
    for (const i of refused) {
      add(svg, "circle", {
        cx: x(i),
        cy: y(points[i].value),
        r: 5,
        fill: "var(--surface)",
        stroke: "var(--series)",
        "stroke-width": 2,
      });
    }
    if (refused.length) {
      const end = refused.at(-1);
      add(
        svg,
        "text",
        { x: x(end) + 6, y: y(points[end].value) - 16, "text-anchor": "end" },
        "refused",
      );
    }
    const last = points.length - 1;
    if (!points[last].refused) {
      add(svg, "circle", {
        cx: x(last),
        cy: y(points[last].value),
        r: 4,
        fill: "var(--series)",
      });
    }
    add(
      svg,
      "text",
      { x: x(last) + 10, y: y(points[last].value) + 4, class: "strong" },
      Math.round(points[last].value).toLocaleString("en"),
    );
    const dot = add(svg, "circle", {
      r: 6,
      fill: "var(--accent)",
      stroke: "var(--surface)",
      "stroke-width": 2,
      visibility: "hidden",
    });

    const nearest = (event) => {
      const at = event.clientX - svg.getBoundingClientRect().left;
      const step = (right - PAD.left) / last;
      return Math.max(0, Math.min(last, Math.round((at - PAD.left) / step)));
    };
    svg.addEventListener("pointermove", (event) => hover(nearest(event)));
    svg.addEventListener("pointerleave", () => hover(-1));
    svg.addEventListener("click", (event) => onSelect?.(nearest(event)));

    host.replaceChildren(svg, tooltip);
    geometry = { x, y, hair, dot, width };
    mark(selected);
  }

  function hover(index) {
    const { x, y, hair, width } = geometry;
    const show = index >= 0;
    hair.setAttribute("visibility", show ? "visible" : "hidden");
    tooltip.style.visibility = show ? "visible" : "hidden";
    if (!show) return;
    hair.setAttribute("x1", x(index));
    hair.setAttribute("x2", x(index));
    const [value, ...rest] = points[index].tip;
    const strong = document.createElement("strong");
    strong.textContent = value;
    const lines = rest.map((line) => {
      const row = document.createElement("div");
      row.textContent = line;
      return row;
    });
    tooltip.replaceChildren(strong, ...lines);
    const box = tooltip.getBoundingClientRect();
    const left = Math.max(0, Math.min(width - box.width, x(index) - box.width / 2));
    const above = y(points[index].value) - box.height - 18;
    const top = above < 0 ? y(points[index].value) + 24 : above;
    tooltip.style.transform = `translate(${left}px, ${top}px)`;
  }

  function mark(index) {
    selected = index;
    if (index < 0) return;
    geometry.dot.setAttribute("cx", geometry.x(index));
    geometry.dot.setAttribute("cy", geometry.y(points[index].value));
    geometry.dot.setAttribute("visibility", "visible");
  }

  draw();
  let drawn = host.clientWidth;
  observers.get(host)?.disconnect(); // drawing again replaces the old chart
  const observer = new ResizeObserver(() => {
    if (host.clientWidth === drawn) return;
    drawn = host.clientWidth;
    draw();
  });
  observer.observe(host);
  observers.set(host, observer);
  return mark;
}
