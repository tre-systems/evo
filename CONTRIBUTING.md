# Contributing to Evo

Bug reports and focused pull requests are welcome. For anything larger, please open an issue first.

## Set up

You need [rustup](https://rustup.rs/) and Node.js 22 or newer.

```bash
npm run setup    # pinned Rust nightly, WebAssembly target, npm packages, Git hook
npm run build
npm run dev      # http://127.0.0.1:8788
```

After editing only `web/`, `npm run assemble` brings a running server up to date. Rust and shader changes need
`npm run build`.

## Three rules that hold the project together

- **The same habitat and seed always give the same run.** Random numbers come only from `src/simulation/rng.rs`, and
  parallel code reads the world without changing it. Tests replay runs and compare them bit for bit.
- **Watching never changes the world.** The view, the sound and the notes read the simulation; no rule reads them.
- **Nothing on screen claims a cause the simulation has not measured.** A note may say that eyes became rare, not why.

## Before you open a pull request

The pre-commit hook runs the same checks as CI. They are listed under [Verification](AGENTS.md#verification). With the
site running, `npm run test:smoke` checks it in a real browser.

Update the docs your change affects: [ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the code is organised and
[SIMULATION_SYSTEM.md](docs/SIMULATION_SYSTEM.md) for the rules creatures live by. The
[Biology](web/biology.html) and [Sound](web/sound.html) pages quote real numbers from the code, so check them too.

Contributions use the [MIT licence](LICENSE). Report [security problems](SECURITY.md) privately.
