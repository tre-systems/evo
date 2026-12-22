// The followed family on screen: a standing line while it lives, and a short notice when it ends.

import { describeEnd, describeFamily, describeFamilyFully } from "./family.js?v=dev";

const el = (id) => document.getElementById(id);

function setText(node, text) {
  if (node && node.textContent !== text) node.textContent = text;
}

export class FamilyNotice {
  /** @param {{onVisit: ()=>void, onFollowSurvivor: ()=>void, onStop: ()=>void}} actions */
  constructor({ onVisit, onFollowSurvivor, onStop }) {
    this.root = el("family");
    this.visit = el("family-visit");
    this.next = el("family-next");
    this.visit?.addEventListener("click", onVisit);
    this.next?.addEventListener("click", onFollowSurvivor);
    for (const id of ["family-stop", "family-dismiss"]) el(id)?.addEventListener("click", onStop);
  }

  /** @param {object|null} report `family_json()`, parsed */
  show(report) {
    if (!this.root) return;
    this.root.hidden = !report;
    setText(el("inspect-family"), report && !report.ended ? describeFamilyFully(report) : "");
    if (!report) return;
    this.root.style.setProperty("--note-hue", `hsl(${(report.hue * 360).toFixed(0)} 82% 64%)`);
    el("family-going").hidden = report.ended;
    el("family-ended").hidden = !report.ended;
    if (report.ended) this.showEnd(report);
    else setText(el("family-count"), describeFamily(report));
  }

  showEnd(report) {
    const { title, story, others } = describeEnd(report);
    setText(el("family-title"), title);
    setText(el("family-story"), story);
    setText(el("family-others"), others);
    this.next.hidden = report.surviving === 0;
  }
}
