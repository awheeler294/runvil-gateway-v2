// What the Remote page shows (S-20.14), from the online models in effect,
// the connections in effect and the screen's own choices, as plain values
// with no call and no page. As the approved sketch version 2 draws it
// (decisions 479 and 480): the kind chips with their counts; each
// connection as a heading row (its mark, name, kind, address and key
// chip), in the order of their names, with its models under it (name cut
// at 30 characters, "<connection> · key set", "<n>K ctx"; a model of
// several connections under each); a model whose connections are not
// listed after them; "No connections yet." when there is no connection.
// The panel shows the chosen model (its name, tags, "API" and its
// provider's name for it) or the chosen connection (its address, key chip
// and hint, its models, and Remove with its question, S-20.20), else the
// first model shown. "＋ Add API key" waits for Secrets (feature 35).

import type { EndpointRow, Endpoints } from "../../services/endpoints.ts";
import { type KeyStatus, type Online, type OnlineRow, endpointLabel } from "../../services/online.ts";
import { canRemove, removeQuestion } from "../../services/providers.ts";
import { KINDS, contextLabel, kindCounts, kindWord } from "../../services/sheet-words.ts";
import { type Mark, markOf } from "../../core/logos.ts";

export type { EndpointRow, Endpoints, Mark, Online, OnlineRow };

/** Shown when there is no connection and no online model (the approved sketch). */
export const NO_CONNECTIONS = "No connections yet.";

/** How many characters of a model's name a row shows (as the Local list, S-20.9). */
const CUT_AT = 30;

/** What the screen chose: a model, a connection, or nothing yet. */
export type Selection =
  /** A model, as listed under `connection` (`null`: after the connections). */
  | { readonly kind: "model"; readonly connection: string | null; readonly name: string }
  | { readonly kind: "connection"; readonly id: string }
  | null;

/** The screen's own choices. */
export interface RemoteChoices {
  /** The kind chip (`null`: All). */
  readonly filter: string | null;
  readonly selection: Selection;
  /** Remove's question is asked for the chosen connection. */
  readonly asking?: boolean;
  /** A removal waits for its answer. */
  readonly busy?: boolean;
  /** The staged edit's connections (`null`: nothing staged, or not known yet). */
  readonly staged?: readonly string[] | null;
}

/** A kind chip. */
export interface ChipView {
  readonly kind: string | null;
  readonly label: string;
  readonly count: number;
  readonly on: boolean;
}

/** A connection's key chip (the approved sketch's words). */
export interface KeyChip {
  readonly label: string;
  readonly tone: KeyStatus;
}

/** One model's row. */
export interface ModelRowView {
  readonly name: string;
  /** The name shown, cut at 30 characters with "…". */
  readonly text: string;
  /** The whole name on hover, when cut. */
  readonly whole: string | null;
  /** "<connection> · key set", or the connection alone. */
  readonly sub: string;
  /** "<n>K ctx", or `""`. */
  readonly context: string;
  readonly mark: Mark;
  /** The connection it is listed under (`null`: after the connections). */
  readonly connection: string | null;
  readonly selected: boolean;
}

/** One connection's heading row, with its models. */
export interface ConnectionRowView {
  readonly id: string;
  readonly protocol: string;
  readonly baseUrl: string;
  readonly key: KeyChip;
  readonly mark: Mark;
  readonly selected: boolean;
  readonly models: readonly ModelRowView[];
}

/** A tag on a model's panel. */
export interface TagView {
  readonly label: string;
  readonly vision: boolean;
}

/** The panel: a model's, a connection's, or none. */
export type PanelView =
  | {
      readonly kind: "model";
      readonly name: string;
      readonly sub: string;
      readonly mark: Mark;
      readonly tags: readonly TagView[];
      readonly upstream: string;
    }
  | {
      readonly kind: "connection";
      readonly id: string;
      readonly protocol: string;
      readonly baseUrl: string;
      readonly key: KeyChip;
      readonly hint: string | null;
      readonly mark: Mark;
      readonly models: readonly { readonly name: string; readonly upstream: string }[];
      /** Remove's question, while asked (S-20.20). */
      readonly question: string | null;
      /** A removal waits for its answer: Remove waits. */
      readonly busy: boolean;
      /** Remove is offered: the connection's removal is not already staged (S-20.26). */
      readonly remove: boolean;
    }
  | null;

/** Everything the screen shows. */
export interface RemoteView {
  /** Whether both lists have been read once. */
  readonly known: boolean;
  readonly chips: readonly ChipView[];
  /** "<n> connections · <m> models", or `""` before the first answer. */
  readonly head: string;
  readonly connections: readonly ConnectionRowView[];
  /** Models whose connection is not listed. */
  readonly others: readonly ModelRowView[];
  /** "No connections yet.", or `null`. */
  readonly empty: string | null;
  readonly panel: PanelView;
}

/** A key's chip: "Key set", "No key" or "Enter again". */
export function keyChip(status: KeyStatus): KeyChip {
  const label = status === "set" ? "Key set" : status === "reenter" ? "Enter again" : "No key";
  return { label, tone: status };
}

/** A context as "<n>K context" (the approved sketch), or `null` for none. */
export function contextTag(tokens: number | null): string | null {
  const label = contextLabel(tokens);
  return label === "" ? null : label.replace(/ ctx$/, " context");
}

/** "<n> connections · <m> models", with one of each in the singular. */
export function headText(connections: number, models: number): string {
  const one = (count: number, word: string): string => `${count} ${word}${count === 1 ? "" : "s"}`;
  return `${one(connections, "connection")} · ${one(models, "model")}`;
}

/** A connection's or a model's mark (decision 478), by its connection's name. */
function markFor(endpoint: string | null, name: string): Mark {
  return endpoint === null ? markOf("", name) : markOf(endpoint, endpoint);
}

/** A model as listed: under one of its connections, with that connection's key, or after them. */
interface Listed {
  readonly row: OnlineRow;
  readonly connection: string | null;
}

/** A model's row. */
function modelRow({ row, connection }: Listed, selected: boolean): ModelRowView {
  const cut = row.name.length > CUT_AT;
  return {
    name: row.name,
    text: cut ? `${row.name.slice(0, CUT_AT)}…` : row.name,
    whole: cut ? row.name : null,
    sub: endpointLabel(row),
    context: contextLabel(row.context),
    mark: markFor(row.endpoint, row.name),
    connection,
    selected,
  };
}

/** A model's panel. */
function modelPanel(row: OnlineRow): PanelView {
  const tags: TagView[] = [];
  const context = contextTag(row.context);
  if (context !== null) {
    tags.push({ label: context, vision: false });
  }
  if (row.images) {
    tags.push({ label: "Vision", vision: true });
  }
  tags.push({ label: kindWord(row.kind), vision: false });
  return { kind: "model", name: row.name, sub: endpointLabel(row), mark: markFor(row.endpoint, row.name), tags, upstream: row.upstream };
}

/** A connection's panel. */
function connectionPanel(connection: EndpointRow, effect: Endpoints, choices: RemoteChoices): PanelView {
  return {
    kind: "connection",
    id: connection.id,
    protocol: connection.protocol,
    baseUrl: connection.baseUrl,
    key: keyChip(connection.status),
    hint: connection.hint,
    mark: markFor(connection.id, connection.id),
    models: connection.models.map((model) => ({ name: model.name, upstream: model.upstream })),
    question: choices.asking === true ? removeQuestion(connection.id, connection.models.length) : null,
    busy: choices.busy === true,
    remove: canRemove(connection.id, effect.rows, choices.staged ?? null),
  };
}

/** What the screen shows for `online`, `effect` and `choices`. */
export function remoteView(online: Online, effect: Endpoints, choices: RemoteChoices): RemoteView {
  const known = online.known && effect.known;
  const counts = kindCounts(online.rows.map((row) => [row.kind]));
  const chips = KINDS.map((chip) => ({
    kind: chip.kind,
    label: chip.label,
    count: counts[chip.kind ?? "all"] ?? 0,
    on: chip.kind === choices.filter,
  }));
  const shown = choices.filter === null ? online.rows : online.rows.filter((row) => row.kind === choices.filter);
  const connections = [...effect.rows].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const ids = new Set(connections.map((connection) => connection.id));
  // A model is listed under each of its connections, with that one's key (S-20.14, S-20.26).
  const under = (connection: EndpointRow): Listed[] =>
    shown
      .filter((row) => row.endpoints.includes(connection.id))
      .map((row) => ({ row: { ...row, endpoint: connection.id, keyStatus: connection.status, hint: connection.hint }, connection: connection.id }));
  const others: Listed[] = shown.filter((row) => !row.endpoints.some((id) => ids.has(id))).map((row) => ({ row, connection: null }));
  // The models in the order drawn: under each connection, then the others.
  const drawn = [...connections.flatMap(under), ...others];

  const selection = choices.selection;
  const chosenConnection = selection?.kind === "connection" ? connections.find((one) => one.id === selection.id) : undefined;
  const chosenModel =
    chosenConnection !== undefined
      ? undefined
      : (drawn.find((one) => selection?.kind === "model" && one.connection === selection.connection && one.row.name === selection.name) ?? drawn[0]);
  const isChosen = (one: Listed): boolean => one.connection === chosenModel?.connection && one.row.name === chosenModel.row.name;

  let panel: PanelView = null;
  if (chosenConnection !== undefined) {
    panel = connectionPanel(chosenConnection, effect, choices);
  } else if (chosenModel !== undefined) {
    panel = modelPanel(chosenModel.row);
  }
  return {
    known,
    chips,
    head: known ? headText(connections.length, new Set(drawn.map((one) => one.row.name)).size) : "",
    connections: connections.map((connection) => ({
      id: connection.id,
      protocol: connection.protocol,
      baseUrl: connection.baseUrl,
      key: keyChip(connection.status),
      mark: markFor(connection.id, connection.id),
      selected: connection === chosenConnection,
      models: under(connection).map((one) => modelRow(one, isChosen(one))),
    })),
    others: others.map((one) => modelRow(one, isChosen(one))),
    empty: known && connections.length === 0 ? NO_CONNECTIONS : null,
    panel,
  };
}
