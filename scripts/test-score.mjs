import assert from "node:assert/strict";
import test from "node:test";
import {
  createMotif,
  gatherLineages,
  HABITAT_MUSIC,
  ladderNote,
  mutateMotif,
  Score,
  seededRandom,
  SINGER_STRIDE,
  voiceLead,
} from "../web/js/score.js";

const singer = (id, clade, parent, role = 0, cells = 4) => [id, clade, parent, id, 0, 0.4, role, cells, 0.5];
const chorusOf = (...singers) => new Float32Array(singers.flat());
const sounding = (motif) => motif.filter((s) => s !== null).length;

test("a lineage always sings the same playable motif", () => {
  for (let clade = 1; clade < 400; clade++) {
    const motif = createMotif(clade);
    assert.deepEqual(motif, createMotif(clade));
    assert.ok(sounding(motif) >= 3, `clade ${clade} is too sparse`);
    assert.ok(motif.every((s) => s === null || (s >= -2 && s <= 8)));
  }
});

test("daughter lineages inherit a recognisable but different motif", () => {
  let changed = 0;
  for (let clade = 1; clade < 400; clade++) {
    const parent = createMotif(clade);
    const child = mutateMotif(parent, clade + 1000);
    const shared = parent.filter((s, i) => s === child[i]).length;
    assert.ok(shared >= parent.length - 2, "at most two steps change");
    assert.ok(sounding(child) >= 3);
    if (shared < parent.length || child.length !== parent.length) changed++;
  }
  assert.ok(changed > 380, `only ${changed} of 399 daughters differ`);
});

test("inheritance follows the clade tree the simulation reports", () => {
  const score = new Score(seededRandom(1));
  score.listen(chorusOf(singer(1, 7, 7)), 0);
  score.listen(chorusOf(singer(1, 7, 7), singer(2, 9, 7)), 0);
  assert.deepEqual(score.motifs.get(9), mutateMotif(score.motifs.get(7), 9));
});

test("a daughter that outnumbers its parent still inherits when sound starts late", () => {
  const score = new Score(seededRandom(1));
  score.listen(chorusOf(singer(1, 9, 7), singer(2, 9, 7), singer(3, 7, 7)), 0);
  assert.deepEqual(score.motifs.get(9), mutateMotif(createMotif(7), 9));
});

test("every note is chord-safe and belongs to a living singer", () => {
  HABITAT_MUSIC.forEach((music, habitat) => {
    for (const tension of [0, 1]) {
      const score = new Score(seededRandom(habitat + 3));
      score.setHabitat(habitat);
      const singers = [];
      for (let i = 0; i < 30; i++) singers.push(singer(i + 1, (i % 6) + 1, 1, i % 6, 2 + (i % 12)));
      for (let i = 0; i < 90; i++) score.listen(chorusOf(...singers), tension);
      let notes = 0;
      for (let step = 0; step < 512; step++) {
        for (const e of score.advance()) {
          if (e.type !== "note") continue;
          notes++;
          const allowed = score.chord.slice(1).map((o) => (music.tonic + o) % 12);
          assert.ok(allowed.includes(e.midi % 12), `${music.name}: ${e.midi} outside chord`);
          assert.ok(e.midi >= 36 && e.midi <= 108, `${music.name}: ${e.midi} out of range`);
          assert.ok(e.velocity > 0 && e.velocity <= 1);
          assert.ok(e.singerId >= 1 && e.singerId <= 30);
        }
      }
      const perSecond = notes / (512 * score.stepSec);
      assert.ok(perSecond > 0.8 && perSecond < 6, `${music.name}: ${perSecond.toFixed(2)} notes/s`);
      assert.equal(score.mode, tension ? "tense" : "bright");
    }
  });
});

test("pads move by small steps between chords", () => {
  for (const { tonic, bright, tense } of HABITAT_MUSIC) {
    for (const chords of [bright, tense]) {
      let previous = null;
      for (const chord of [...chords, chords[0]]) {
        const voicing = voiceLead(previous, chord.slice(1).map((o) => (tonic + o) % 12));
        assert.equal(voicing.length, chord.length - 1);
        if (previous) {
          const mean = voicing.reduce((a, m, i) => a + Math.abs(m - previous[i]), 0) / voicing.length;
          assert.ok(mean <= 7, `mean leap ${mean}`);
        }
        previous = voicing;
      }
    }
  }
});

test("inspecting a creature gives it the solo", () => {
  const score = new Score(seededRandom(5));
  const crowd = Array.from({ length: 40 }, (_, i) => singer(i + 1, (i % 5) + 1, 1));
  score.listen(chorusOf(...crowd, singer(99, 42, 1, 3)), 0, { cladeId: 42, singerId: 99 });
  assert.equal(score.parts[0].id, 42);
  const solo = [];
  for (let i = 0; i < 64; i++) solo.push(...score.advance().filter((e) => e.type === "note" && e.cladeId === 42));
  assert.ok(solo.length > 8);
  assert.ok(solo.every((e) => e.singerId === 99));
});

test("lineages that live alike still play different instruments, and keep them", () => {
  const score = new Score(seededRandom(2));
  const pack = (sizes) => chorusOf(...sizes.flatMap((n, c) => Array.from({ length: n }, (_, i) => singer(c * 50 + i + 1, c + 1, 1, 4))));
  score.listen(pack([20, 15, 10, 8]), 1);
  const before = new Map(score.ensemble().map((p) => [p.cladeId, p.instrument]));
  assert.equal(new Set(before.values()).size, 4);
  assert.equal(before.get(1), 4, "the largest hunting lineage gets the cello");
  score.listen(pack([12, 18, 10, 8]), 1);
  for (const p of score.ensemble()) assert.equal(p.instrument, before.get(p.cladeId));
});

test("an empty or malformed chorus is silent, not fatal", () => {
  const score = new Score();
  for (const chorus of [undefined, new Float32Array(0), new Float32Array(SINGER_STRIDE - 1)]) {
    score.listen(chorus, 0.3);
    assert.deepEqual(gatherLineages(chorus), []);
    assert.equal(score.advance().filter((e) => e.type === "note").length, 0);
  }
  assert.equal(ladderNote([0, 0, 4, 7], 48, 60, -1), 55);
});
