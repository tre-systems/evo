// Saved worlds: bookmarks kept in this browser, and JSON files to keep or share.

import { HABITATS, habitatKeyOf } from "./worlds.js";

const INDEX_KEY = "evo:snapshots:v1";
const ITEM_PREFIX = "evo:snapshot:v1:";
const MAX_BOOKMARKS = 8;
const MAX_FILE_BYTES = 8 * 1024 * 1024;

const el = (id) => document.getElementById(id);

function make(tag, className, text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  if (tag === "button") node.type = "button";
  return node;
}

/** Offer a file to the viewer. */
function download(name, blob) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export class Snapshots {
  /** @param {{simulation: () => object|null, seed: () => number, restore: (json:string, label:string) => void, toast: (text:string) => void}} app */
  constructor({ simulation, seed, restore, toast }) {
    Object.assign(this, { simulation, seed, restore, toast });
    el("snapshot-save-btn")?.addEventListener("click", () => this.bookmark());
    el("snapshot-export-btn")?.addEventListener("click", () => this.exportFile());
    const input = el("snapshot-import-input");
    el("snapshot-import-btn")?.addEventListener("click", () => input?.click());
    input?.addEventListener("change", () => {
      const file = input.files?.[0];
      input.value = "";
      if (file) this.importFile(file);
    });
    this.list();
  }

  async importFile(file) {
    if (file.size > MAX_FILE_BYTES) {
      this.toast("Snapshot exceeds 8 MB limit");
      return;
    }
    try {
      this.restore(await file.text(), file.name.replace(/\.json$/i, ""));
    } catch (err) {
      this.toast(`Import failed: ${err?.message || err}`);
    }
  }

  read() {
    try {
      const parsed = JSON.parse(localStorage.getItem(INDEX_KEY) ?? "[]");
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }

  write(index) {
    localStorage.setItem(INDEX_KEY, JSON.stringify(index));
  }

  bookmark() {
    const simulation = this.simulation();
    if (!simulation) return;
    let json = "";
    try {
      json = simulation.export_snapshot_json();
    } catch (err) {
      this.toast(`Snapshot failed: ${err}`);
      return;
    }
    const entry = this.describe(simulation, json);
    try {
      this.store(entry, json);
      this.list();
      this.toast(`Bookmarked ${entry.name}`);
    } catch {
      localStorage.removeItem(ITEM_PREFIX + entry.id);
      this.toast("Storage full — export JSON or delete a bookmark");
    }
  }

  describe(simulation, json) {
    const { shortName } = HABITATS[habitatKeyOf(simulation.get_habitat_mode())];
    return {
      id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
      name: `${shortName} · G${simulation.get_max_generation()}`,
      sub: `${simulation.get_organism_count()} orgs · seed ${this.seed()}`,
      savedAt: Date.now(),
      bytes: json.length,
    };
  }

  /** Keep a bookmark, letting go of the oldest when there are too many. */
  store(entry, json) {
    localStorage.setItem(ITEM_PREFIX + entry.id, json);
    const index = [entry, ...this.read()];
    for (const dropped of index.splice(MAX_BOOKMARKS)) localStorage.removeItem(ITEM_PREFIX + dropped.id);
    this.write(index);
  }

  exportFile() {
    const simulation = this.simulation();
    if (!simulation) return;
    try {
      const blob = new Blob([simulation.export_snapshot_json()], { type: "application/json" });
      const habitat = habitatKeyOf(simulation.get_habitat_mode());
      download(`evo-${habitat}-g${simulation.get_max_generation()}-s${this.seed()}.evo.json`, blob);
      this.toast("Exported snapshot JSON");
    } catch (err) {
      this.toast(`Export failed: ${err}`);
    }
  }

  load(item) {
    try {
      const json = localStorage.getItem(ITEM_PREFIX + item.id);
      if (json) this.restore(json, item.name || "bookmark");
      else this.toast("Bookmark data missing");
    } catch (err) {
      this.toast(`Restore failed: ${err?.message || err}`);
    }
  }

  forget(item) {
    try {
      localStorage.removeItem(ITEM_PREFIX + item.id);
      this.write(this.read().filter((x) => x.id !== item.id));
    } catch {}
    this.list();
  }

  list() {
    const index = this.read();
    if (el("snapshot-empty")) el("snapshot-empty").hidden = index.length > 0;
    el("snapshot-list")?.replaceChildren(...index.map((item) => this.row(item)));
  }

  row(item) {
    const meta = make("div", "snapshot-meta");
    meta.append(make("span", "snapshot-name", item.name || "Bookmark"), make("span", "snapshot-sub", item.sub));
    const load = make("button", "btn snapshot-load-btn", "Load");
    load.addEventListener("click", () => this.load(item));
    const remove = make("button", "snapshot-del-btn", "×");
    remove.setAttribute("aria-label", `Delete ${item.name || "bookmark"}`);
    remove.addEventListener("click", () => this.forget(item));
    const buttons = make("div", "snapshot-item-btns");
    buttons.append(load, remove);
    const row = make("div", "snapshot-item");
    row.setAttribute("role", "listitem");
    row.append(meta, buttons);
    return row;
  }
}
