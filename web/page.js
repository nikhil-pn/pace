// Small helpers shared by the parts of the page.
export const EXPLORER = "https://stellar.expert/explorer/testnet";
export const byId = (id) => document.getElementById(id);
export const money = (value) =>
  value.toLocaleString("en", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
export const cents = (value) => money(Number(value) / 100);
export const tokens = (value) => Number(value) / 1e7;
export const monthName = (date, month = "long") =>
  new Date(`${date}T00:00:00Z`).toLocaleDateString("en", {
    month,
    year: "numeric",
    timeZone: "UTC",
  });

export function element(tag, text, attributes = {}) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
}
export const link = (text, kind, id) =>
  element("a", text, {
    href: `${EXPLORER}/${kind}/${id}`,
    target: "_blank",
    rel: "noopener",
  });

/** Fills a table. Each row is a list of texts or nodes; the first is its header. */
export function fillTable(table, headings, rows, refused = () => false) {
  const head = element("thead");
  head.append(element("tr"));
  headings.forEach((h) => head.firstChild.append(element("th", h, { scope: "col" })));
  const body = element("tbody");
  rows.forEach((cells, i) => {
    const row = element("tr");
    if (refused(i)) row.className = "refused";
    cells.forEach((cell, column) => {
      const box = column ? element("td") : element("th", undefined, { scope: "row" });
      box.append(cell);
      row.append(box);
    });
    body.append(row);
  });
  table.replaceChildren(head, body);
}
