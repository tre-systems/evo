import assert from "node:assert/strict";
import test from "node:test";
import { Form, SECTIONS } from "../web/js/form.js";
import { HABITAT_MUSIC, transpose } from "../web/js/harmony.js";
import { createMotif, mutateMotif, seededRandom } from "../web/js/motifs.js";
import { Score } from "../web/js/score.js";
import { Stage } from "../web/js/stage.js";

const PHRASE_SEC = 16;
const SEQUENCER = 2;
const singer = (id, clade, parent, role = 0, cells = 4) => [id, clade, parent, id, 0, 0.4, role, cells, 0.5];
const herd = (clade, parent, size, role = 0) =>
  Array.from({ length: size }, (_, i) => singer(clade * 100 + i, clade, parent, role));
const tank = (...herds) => new Float32Array(herds.flat(2));

/** Run a form for a time in a tank whose leading lineage changes every `reign` seconds. */
function timeline(seconds, { lead = 0.3, tension = 0.2, reign = 200 } = {}) {
  const form = new Form(PHRASE_SEC);
  const heard = [];
  for (let phrase = 0; phrase * PHRASE_SEC < seconds; phrase++) {
    const leader = Math.floor((phrase * PHRASE_SEC) / reign);
    if (phrase) form.advance({ lead, tension, leader, living: new Set([leader]) });
    const name = form.phase === "still" ? "still" : form.name;
    if (heard.at(-1)?.name !== name) heard.push({ name, seconds: 0 });
    heard.at(-1).seconds += PHRASE_SEC;
  }
  return heard;
}

test("sections last three to six minutes, unequally, and never repeat back to back", () => {
  const sections = timeline(3600).slice(0, -1).filter((s) => s.name !== "still");
  assert.ok(sections.length >= 9);
  for (const s of sections) assert.ok(s.seconds >= 170 && s.seconds <= 370, `${s.name}: ${s.seconds} s`);
  assert.ok(new Set(sections.map((s) => s.seconds)).size >= 3, "lengths differ");
  sections.slice(1).forEach((s, i) => assert.notEqual(s.name, sections[i].name));
});

test("every fifteen minutes brings a near-silence and a passage without the sequence", () => {
  for (const world of [{}, { lead: 0.8, tension: 0 }, { lead: 0.1, tension: 0.6 }, { reign: 1e6 }]) {
    let run = 0;
    for (const { name, seconds } of timeline(5400, world)) {
      if (name === "still") {
        assert.ok(seconds >= 30 && seconds <= 60);
        run = 0;
      } else run += seconds;
      assert.ok(run <= 900, `${run} s without a near-silence`);
    }
    const names = new Set(timeline(5400, world).map((s) => s.name));
    assert.deepEqual([...names].sort(), ["alone", "current", "deep", "open", "still"]);
  }
});

test("a listener of five minutes hears two sections", () => {
  assert.ok(timeline(300, { reign: 1e6 }).length >= 2);
});

test("a section ends when the lineage leading it after three minutes dies out", () => {
  const end = (diesAt) => {
    const form = new Form(PHRASE_SEC);
    form.begin("open");
    let phrases = 0;
    while (form.phase === "open") {
      phrases += 1;
      const living = new Set(phrases * PHRASE_SEC < diesAt ? [7] : [8]);
      form.advance({ lead: 0.3, tension: 0.2, leader: living.has(7) ? 7 : 8, living });
    }
    return phrases * PHRASE_SEC;
  };
  assert.equal(end(256), 256);
  assert.ok(end(100) > 300, "a death before three minutes changes nothing");
});

test("a dominant lineage plays alone, and tense water sinks to the deep", () => {
  const next = (world) => new Form(PHRASE_SEC).choose(world);
  assert.equal(next({ lead: 0.8, tension: 0.2 }), "alone");
  assert.equal(next({ lead: 0.15, tension: 0.6 }), "deep");
  assert.equal(next({ lead: 0.15, tension: 0.05 }), "open");
});

test("each section's instruments differ, and only one has the sequence", () => {
  const all = Object.values(SECTIONS);
  assert.equal(all.filter((s) => s.players.includes(SEQUENCER)).length, 1);
  assert.equal(new Set(all.map((s) => s.players.join())).size, all.length);
  for (const s of all) assert.ok(s.players.length >= s.parts);
});

/** Play a steady tank for a time, noting each phrase. */
function perform(seconds, chorus, { tension = 0.2, habitat = 0 } = {}) {
  const score = new Score(seededRandom(3));
  score.setHabitat(habitat);
  const phrases = [];
  for (let t = 0; t < seconds; t += score.stepSec) {
    score.listen(typeof chorus === "function" ? chorus(t) : chorus, tension);
    const events = score.advance();
    const pad = events.find((e) => e.type === "pad");
    if (pad) phrases.push({ t, pad, section: score.form.section, field: score.field, branch: score.branch, notes: [], bass: 0 });
    const now = phrases.at(-1);
    now.notes.push(...events.filter((e) => e.type === "note"));
    now.bass += events.filter((e) => e.type === "bass").length;
  }
  return { phrases, score };
}

const crowd = tank(herd(1, 0, 12, 1), herd(2, 0, 11, 2), herd(3, 0, 10, 4), herd(4, 0, 9, 3));

test("lineages play only the current section's instruments", () => {
  const { phrases } = perform(1500, crowd);
  for (const { section, notes } of phrases) {
    for (const n of notes) assert.ok(section.players.includes(n.instrument));
    assert.ok(new Set(notes.map((n) => n.cladeId)).size <= section.parts);
  }
  assert.ok(phrases.some((p) => p.notes.some((n) => n.instrument === SEQUENCER)));
  const still = phrases.filter((p) => p.section.parts === 0);
  assert.ok(still.length > 0);
  for (const p of still) assert.ok(p.notes.length === 0 && p.bass === 0 && p.pad.level < 0.4);
});

test("harmony is held for unequal lengths and does not return to its first chord", () => {
  const { phrases } = perform(1500, crowd);
  const holds = [];
  phrases.forEach((p, i) => {
    if (i && p.field.join() === phrases[i - 1].field.join()) holds[holds.length - 1] += 1;
    else holds.push(1);
  });
  assert.ok(new Set(holds.slice(0, -1)).size >= 3);
  const share = phrases.filter((p) => p.field.join() === phrases[0].field.join()).length / phrases.length;
  assert.ok(share < 0.25, `the first chord fills ${share}`);
});

test("a change of mood carries on from where that mood stopped", () => {
  const score = new Score(seededRandom(3));
  score.listen(crowd, 0);
  score.places.bright = 3;
  score.tension = 0.9;
  score.nextPhrase(0);
  assert.equal(score.mode, "tense");
  score.tension = 0;
  score.nextPhrase(0);
  assert.deepEqual(score.field, HABITAT_MUSIC[0].bright[3]);
});

test("one moment of hunting does not turn the harmony", () => {
  const score = new Score(seededRandom(3));
  for (let i = 0; i < 400; i++) score.listen(crowd, 0.1);
  for (let i = 0; i < 30; i++) score.listen(crowd, 1);
  assert.ok(score.tension < 0.3);
});

test("every key keeps the pads in a middle register over a low foundation", () => {
  for (const { name, keys, bright, tense } of HABITAT_MUSIC) {
    assert.deepEqual(Object.keys(keys).sort(), Object.keys(SECTIONS).sort());
    for (const key of Object.values(keys)) {
      for (const [bass, pad] of [...bright, ...tense].map((f) => transpose(f, key))) {
        assert.ok(bass >= 34 && bass <= 47, `${name}: bass ${bass}`);
        assert.ok(pad.every((p) => p >= 48 && p <= 72 && p > bass), `${name}: pad ${pad}`);
      }
    }
  }
});

const parentOnly = tank(herd(1, 0, 12), herd(2, 0, 11), herd(3, 0, 10));
const withDaughter = tank(herd(1, 0, 12), herd(2, 0, 11), herd(3, 0, 10), herd(9, 2, 9));

test("when a lineage branches, the parent's tune is followed by the daughter's", () => {
  const { phrases } = perform(100, (t) => (t < 30 ? parentOnly : withDaughter));
  const told = phrases.filter((p) => p.branch);
  assert.equal(told.length, 1);
  assert.deepEqual([told[0].branch.parent, told[0].branch.daughter], [2, 9]);
  const { notes } = told[0];
  assert.deepEqual([...new Set(notes.map((n) => n.cladeId))], [2, 9], "nobody else plays");
  assert.equal(new Set(notes.map((n) => n.instrument)).size, 1);
  const sounding = (motif) => motif.filter((s) => s !== null).length;
  assert.equal(notes.filter((n) => n.branch === "parent").length, sounding(createMotif(2)));
  assert.equal(notes.filter((n) => n.branch === "daughter").length, sounding(mutateMotif(createMotif(2), 9)));
});

test("branches are told at most every two minutes, and only after the parent was heard", () => {
  const busy = (t) => tank(herd(1, 0, 12), herd(2, 0, 11), herd(20 + Math.floor(t / 20), 2, 10));
  const told = perform(900, busy).phrases.filter((p) => p.branch);
  assert.ok(told.length >= 2);
  told.slice(1).forEach((p, i) => assert.ok(p.t - told[i].t >= 119));
  const strangers = (t) => tank(herd(1, 0, 12), herd(20 + Math.floor(t / 20), 5, 10));
  assert.equal(perform(400, strangers).phrases.filter((p) => p.branch).length, 0);
});

/** Just enough of Web Audio to see what a stage asks of it. */
function fakeRoom() {
  const calls = [];
  const node = () => {
    const gain = { value: 1 };
    for (const name of ["cancelScheduledValues", "setValueAtTime", "setTargetAtTime", "linearRampToValueAtTime"]) {
      gain[name] = (...args) => calls.push([name, ...args]);
    }
    return { gain, connect: (to) => to, disconnect() {} };
  };
  return { ctx: { currentTime: 10, createGain: node }, calls };
}

test("the pad dips while a leading note sounds, and stays down for the next one", () => {
  const { ctx, calls } = fakeRoom();
  const stage = new Stage(ctx, {});
  stage.lean(1, 2);
  stage.lean(2, 2);
  const live = [];
  for (const [name, a, b] of calls) {
    if (name === "cancelScheduledValues") live.splice(0, live.length, ...live.filter((e) => e.at < a));
    else live.push({ to: a, at: b });
  }
  assert.deepEqual(live.map((e) => e.at), [1, 2, 4]);
  assert.ok(live[1].to < 0.75 && live[2].to === 1);
});

test("a stage that bows out fades to silence within two seconds", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { ctx, calls } = fakeRoom();
  new Stage(ctx, {}).bow();
  const fades = calls.filter(([name]) => name === "linearRampToValueAtTime");
  assert.equal(fades.length, 3);
  for (const [, to, at] of fades) assert.ok(to === 0 && at === 12);
});
