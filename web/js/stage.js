// The stage: everything the band plays passes through it, so the whole band can bow out at once
// when the water changes, and the pad can lean back while one voice leads.

const BOW_SEC = 2;
const DUCKED = 0.7;

export class Stage {
  /** @param {{mix: AudioNode, hall: AudioNode, echo: AudioNode}} room where the stage is heard */
  constructor(ctx, room) {
    this.ctx = ctx;
    const gain = (value = 1) => {
      const g = ctx.createGain();
      g.gain.value = value;
      return g;
    };
    // Dry voices, their share of the space, and the pad, which sends to both.
    this.dry = gain();
    this.wet = gain();
    this.pad = gain();
    this.dry.connect(room.mix);
    this.wet.connect(room.hall);
    this.wet.connect(room.echo);
    this.pad.connect(this.dry);
    this.padHall = gain(0.55);
    this.pad.connect(this.padHall).connect(room.hall);
  }

  /** Dip the pad by 3 dB while a leading note sounds. Calls must come in time order. */
  lean(time, seconds) {
    const { gain } = this.pad;
    // Forget the last note's return if this one starts first.
    gain.cancelScheduledValues(time);
    gain.setTargetAtTime(DUCKED, time, 0.25);
    gain.setTargetAtTime(1, time + seconds, 0.9);
  }

  /** Fade everything on stage, then leave. Its echoes ring on in the room. */
  bow() {
    const now = this.ctx.currentTime;
    const exits = [this.dry, this.wet, this.padHall];
    for (const { gain } of exits) {
      gain.setValueAtTime(gain.value, now);
      gain.linearRampToValueAtTime(0, now + BOW_SEC);
    }
    setTimeout(() => exits.forEach((node) => node.disconnect()), (BOW_SEC + 1) * 1000);
  }
}
