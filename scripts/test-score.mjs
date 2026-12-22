import assert from "node:assert/strict";
import test from "node:test";
import { HABITAT_MUSIC, ladderNote } from "../web/js/harmony.js";
import { createMotif, mutateMotif, seededRandom } from "../web/js/motifs.js";
import { gatherLineages, Score, SINGER_STRIDE } from "../web/js/score.js";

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

test("founders share no ancestor, so their tunes are unrelated", () => {
  const score = new Score(seededRandom(1));
  score.learn(chorusOf(singer(1, 1, 0), singer(2, 2, 0), singer(3, 3, 0), singer(4, 8, 2)));
  for (const founder of [1, 2, 3]) assert.deepEqual(score.motifs.get(founder), createMotif(founder));
  assert.deepEqual(score.motifs.get(8), mutateMotif(createMotif(2), 8));
});

test("ancestry learned while muted survives the ancestor's extinction", () => {
  const score = new Score(seededRandom(1));
  score.learn(chorusOf(singer(1, 1, 0)));
  score.learn(chorusOf(singer(2, 4, 1)));
  score.learn(chorusOf(singer(3, 9, 4)));
  score.listen(chorusOf(singer(3, 9, 4)), 0);
  assert.deepEqual(score.motifs.get(9), mutateMotif(mutateMotif(createMotif(1), 4), 9));
});

test("a daughter that outnumbers its parent still inherits when sound starts late", () => {
  const score = new Score(seededRandom(1));
  score.listen(chorusOf(singer(1, 9, 7), singer(2, 9, 7), singer(3, 7, 7)), 0);
  assert.deepEqual(score.motifs.get(9), mutateMotif(createMotif(7), 9));
});

test("every note belongs to the current field and belongs to a living singer", () => {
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
          const allowed = score.field[2].map((p) => p % 12);
          assert.ok(allowed.includes(e.midi % 12), `${music.name}: ${e.midi} outside field`);
          assert.ok(e.midi >= 34 && e.midi <= 88, `${music.name}: ${e.midi} out of range`);
          assert.ok(e.velocity > 0 && e.velocity <= 1);
          assert.ok(e.singerId >= 1 && e.singerId <= 30);
        }
      }
      const perSecond = notes / (512 * score.stepSec);
      assert.ok(perSecond > 0.25 && perSecond < 2.2, `${music.name}: ${perSecond.toFixed(2)} notes/s`);
      assert.equal(score.mode, tension ? "tense" : "bright");
    }
  });
});

test("pads stay in a close middle register and move gently", () => {
  for (const { name, bright, tense } of HABITAT_MUSIC) {
    for (const fields of [bright, tense]) {
      fields.forEach(([bass, pad], i) => {
        assert.ok(bass >= 34 && bass <= 47, `${name}: bass ${bass}`);
        assert.ok(pad.every((p) => p >= 49 && p <= 69 && p > bass), `${name}: pad ${pad}`);
        const next = fields[(i + 1) % fields.length][1];
        const mean = pad.reduce((sum, p, v) => sum + Math.abs(p - next[v]), 0) / pad.length;
        assert.ok(mean <= 5, `${name}: mean move ${mean}`);
      });
    }
  }
});

test("harmony answers a lasting change of mood", () => {
  const score = new Score(seededRandom(4));
  score.listen(chorusOf(singer(1, 1, 1)), 0);
  for (let i = 0; i < 40; i++) score.advance();
  for (let i = 0; i < 400; i++) score.listen(chorusOf(singer(1, 1, 1)), 1);
  for (let i = 0; i < 32; i++) score.advance();
  assert.equal(score.mode, "tense");
  assert.ok(HABITAT_MUSIC[0].tense.some((field) => field.join() === score.field.join()));
});

test("at night fewer lineages play, and the key stays", () => {
  const heard = (night) => {
    const score = new Score(seededRandom(4));
    const chorus = tank([12, 11, 10, 9]);
    const parts = new Set();
    const pads = [];
    for (let i = 0; i < 640; i++) {
      score.listen(chorus, 0.2, null, night);
      for (const e of score.advance()) {
        if (e.type === "note") parts.add(e.cladeId);
        if (e.type === "pad") pads.push(e);
      }
    }
    return { parts: parts.size, mode: score.mode, loudest: Math.max(...pads.map((p) => p.level)) };
  };
  const day = heard(0);
  const night = heard(1);
  assert.equal(day.parts, 4);
  assert.equal(night.parts, 2);
  assert.equal(night.mode, day.mode);
  assert.ok(night.loudest < day.loudest && night.loudest > 0.5);
});

test("at most one lineage runs as a sequence", () => {
  const score = new Score(seededRandom(6));
  const crowd = Array.from({ length: 40 }, (_, i) => singer(i + 1, (i % 4) + 1, 1, 2));
  score.listen(chorusOf(...crowd), 0);
  assert.equal(score.ensemble().filter((p) => p.instrument === 2).length, 1);
});

test("inspecting a creature gives it the solo", () => {
  const score = new Score(seededRandom(5));
  const crowd = Array.from({ length: 40 }, (_, i) => singer(i + 1, (i % 5) + 1, 1));
  score.listen(chorusOf(...crowd, singer(99, 42, 1, 3)), 0, { cladeId: 42, singerId: 99 });
  assert.equal(score.parts[0].id, 42);
  const solo = [];
  for (let i = 0; i < 256; i++) solo.push(...score.advance().filter((e) => e.type === "note" && e.cladeId === 42));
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

const tank = (sizes) =>
  chorusOf(...sizes.flatMap((n, c) => Array.from({ length: n }, (_, i) => singer(c * 50 + i + 1, c + 1, 0, c % 6))));

test("lineages that trade places in size keep their seats and never interrupt a tune", () => {
  const score = new Score(seededRandom(2));
  score.listen(tank([12, 11, 10, 9, 8]), 0);
  score.advance();
  const seats = () => new Map(score.parts.map((p) => [p.id, p.seat]));
  const before = seats();
  for (let i = 0; i < 400; i++) {
    score.listen(tank(i % 2 ? [9, 12, 10, 11, 10] : [12, 9, 11, 10, 10]), 0);
    score.advance();
  }
  assert.deepEqual([...seats()].sort(), [...before].sort());
});

test("the cast changes only at a phrase, one seat at a time", () => {
  const score = new Score(seededRandom(2));
  score.listen(tank([12, 11, 10, 9]), 0);
  for (let i = 0; i < 8; i++) score.advance();
  const before = new Map(score.parts.map((p) => [p.id, p.seat]));
  const outgrown = tank([12, 11, 10, 2, 30]);
  score.listen(outgrown, 0);
  assert.ok(score.parts.some((p) => p.id === 4), "an outgrown lineage finishes its phrase");
  for (let i = 0; i < 64; i++) {
    score.advance();
    score.listen(outgrown, 0);
  }
  const after = new Map(score.parts.map((p) => [p.id, p.seat]));
  assert.equal(after.get(5), before.get(4), "the newcomer takes the empty seat");
  for (const id of [1, 2, 3]) assert.equal(after.get(id), before.get(id));
});

test("a lineage that dies out falls silent at once", () => {
  const score = new Score(seededRandom(2));
  score.listen(tank([12, 11, 10, 9]), 0);
  score.listen(tank([12, 11, 10]), 0);
  assert.deepEqual(score.parts.map((p) => p.id).sort(), [1, 2, 3]);
});

test("an empty or malformed chorus is silent, not fatal", () => {
  const score = new Score();
  for (const chorus of [undefined, new Float32Array(0), new Float32Array(SINGER_STRIDE - 1)]) {
    score.listen(chorus, 0.3);
    assert.deepEqual(gatherLineages(chorus), []);
    assert.equal(score.advance().filter((e) => e.type === "note").length, 0);
  }
  assert.equal(ladderNote([48, 52, 55], 60, -1), 55);
});

test("the tune before a leap is the founder's own, even if nobody heard it", () => {
  const score = new Score(seededRandom(1));
  score.learn(chorusOf(singer(1, 9, 4)));
  const [founder, today] = score.tunesOf([4, 9]);
  assert.deepEqual(founder, createMotif(4));
  assert.deepEqual(today, mutateMotif(createMotif(4), 9));
});

test("tunes along a line of descent change a little at each step", () => {
  const line = [9, 7, 4, 1];
  const tunes = new Score().tunesAlong(line);
  assert.equal(tunes.length, 4);
  assert.deepEqual(tunes[3], createMotif(1), "the founder's tune is its own");
  for (let i = 0; i < 3; i++) assert.deepEqual(tunes[i], mutateMotif(tunes[i + 1], line[i]));
  const score = new Score();
  const heard = score.motifFor(4, 0);
  assert.equal(score.tunesAlong(line)[2], heard, "a tune already heard stays the same");
});
