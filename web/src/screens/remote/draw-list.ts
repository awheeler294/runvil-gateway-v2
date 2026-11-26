// Draws the Remote page's list (S-20.14; the approved sketch version 2,
// decisions 479 and 480): the head ("<n> connections · <m> models"), then
// each connection as a heading row (its mark, name, kind, address and key
// chip) with its models under it (mark, name cut with the whole on hover,
// "<connection> · key set", "<n>K ctx"), then any model whose connection
// is not listed; or "No connections yet." The rows are drawn again only
// when they changed, so a click is never lost to a redraw. Everything from
// the Gateway is set as text (S-20.29); a logo is one of the page's own
// files (decision 478).

import { element } from "../../core/frame.ts";
import { markElement } from "../../core/mark.ts";
import { LIST_SIZE } from "../../core/logos.ts";
import type { ConnectionRowView, KeyChip, ModelRowView, RemoteView } from "./view.ts";

/** What the list's clicks do. */
export interface ListActions {
  chooseModel(connection: string | null, name: string): void;
  chooseConnection(id: string): void;
}

/** A key chip. */
export function keyElement(key: KeyChip): HTMLElement {
  return element("span", `rv-remote-key rv-key-${key.tone}`, key.label);
}

/** A row's pick button, lit when `selected`. */
function pick(item: HTMLLIElement, selected: boolean, choose: () => void): HTMLButtonElement {
  item.classList.toggle("rv-selected", selected);
  const button = element("button", "rv-remote-pick");
  button.type = "button";
  if (selected) {
    button.setAttribute("aria-current", "true");
  }
  button.addEventListener("click", choose);
  item.append(button);
  return button;
}

/** One model's row. */
function modelElement(row: ModelRowView, under: boolean, actions: ListActions): HTMLLIElement {
  const item = element("li", under ? "rv-remote-model rv-remote-under" : "rv-remote-model");
  const button = pick(item, row.selected, () => actions.chooseModel(row.connection, row.name));
  const meta = element("span", "rv-remote-meta");
  const name = element("span", "rv-remote-name", row.text);
  if (row.whole !== null) {
    name.title = row.whole;
  }
  meta.append(name, element("span", "rv-remote-sub", row.sub));
  button.append(markElement(row.mark, "rv-prov-mark", LIST_SIZE), meta, element("span", "rv-remote-ctx", row.context));
  return item;
}

/** One connection's heading row. */
function connectionElement(row: ConnectionRowView, actions: ListActions): HTMLLIElement {
  const item = element("li", "rv-remote-conn");
  const button = pick(item, row.selected, () => actions.chooseConnection(row.id));
  const meta = element("span", "rv-remote-meta");
  const name = element("span", "rv-remote-cname");
  name.append(element("span", "rv-remote-conn-id", row.id), element("span", "rv-remote-proto", row.protocol));
  meta.append(name, element("span", "rv-remote-url", row.baseUrl));
  button.append(markElement(row.mark, "rv-prov-mark", LIST_SIZE), meta, keyElement(row.key));
  return item;
}

/** Draws the list into `host`; gives what shows a view. */
export function drawList(host: HTMLElement, actions: ListActions): (view: RemoteView) => void {
  const head = element("div", "rv-remote-head");
  head.setAttribute("role", "status");
  const rows = element("ul", "rv-remote-rows");
  const empty = element("p", "rv-remote-empty");
  host.append(head, rows, empty);
  let drawn = "";
  return (view) => {
    if (head.textContent !== view.head) {
      head.textContent = view.head;
    }
    empty.hidden = view.empty === null;
    empty.textContent = view.empty ?? "";
    const text = JSON.stringify([view.connections, view.others]);
    if (text === drawn) {
      return;
    }
    drawn = text;
    rows.replaceChildren(
      ...view.connections.flatMap((connection) => [
        connectionElement(connection, actions),
        ...connection.models.map((model) => modelElement(model, true, actions)),
      ]),
      ...view.others.map((model) => modelElement(model, false, actions)),
    );
  };
}
