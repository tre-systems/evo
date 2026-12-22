import assert from "node:assert/strict";
import { chromium } from "playwright-core";

const origin = new URL(process.argv[2] ?? "http://127.0.0.1:8788").toString();

async function launchBrowser() {
  const args = ["--enable-unsafe-webgpu"];
  if (process.platform === "darwin") {
    args.push("--use-gl=angle", "--use-angle=metal");
  } else if (process.platform === "linux") {
    args.push(
      "--use-gl=angle",
      "--use-angle=swiftshader",
      "--use-vulkan=swiftshader",
      "--use-webgpu-adapter=swiftshader",
      "--enable-features=Vulkan",
      "--enable-unsafe-swiftshader",
      "--disable-gpu-sandbox",
      "--disable-dev-shm-usage",
    );
  }
  const executablePath = process.env.PLAYWRIGHT_CHROME_PATH;
  if (executablePath) {
    return chromium.launch({ headless: true, executablePath, args });
  }
  try {
    return await chromium.launch({ headless: true, args });
  } catch {
    return chromium.launch({ headless: true, channel: "chrome", args });
  }
}

function attachListeners(page, originUrl) {
  const t0 = Date.now();
  const stamp = () => Date.now() - t0;
  const pageErrors = [];
  const consoleErrors = [];
  const consoleLogs = [];
  const failedRequests = [];

  page.on("pageerror", (err) => pageErrors.push(`[+${stamp()}ms] ${err.message}`));
  page.on("console", (msg) => {
    const entry = `[+${stamp()}ms] ${msg.text()}`;
    if (msg.type() === "error") consoleErrors.push(entry);
    else consoleLogs.push(entry);
  });
  page.on("response", (res) => {
    if (res.status() >= 400 && res.url().startsWith(originUrl)) {
      failedRequests.push(`${res.status()} ${res.url()}`);
    }
  });

  return { pageErrors, consoleErrors, consoleLogs, failedRequests };
}

/** Reveal the dock and rest the pointer on it, which keeps it from hiding however slowly the page runs. */
async function holdDock(page) {
  const { width } = page.viewportSize();
  // Slow SwiftShader frames can make the CSS fade-in outlast the 3s ui-idle timer, so keep waking it.
  const fadeDeadline = Date.now() + 15_000;
  let dockReady = false;
  for (let i = 0; Date.now() < fadeDeadline; i++) {
    await page.mouse.move(width / 2 + (i % 2), 400);
    dockReady = await page.evaluate(() => {
      const st = getComputedStyle(document.getElementById("dock"));
      return st.pointerEvents !== "none" && Number.parseFloat(st.opacity) > 0.95;
    });
    if (dockReady) break;
    await page.waitForTimeout(300);
  }
  assert.equal(dockReady, true, "dock UI must finish fading in and accept pointer events");
  const box = await page.locator("#dock").boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
}

async function checkPrimaryBoot(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const { pageErrors, consoleErrors, consoleLogs, failedRequests } = attachListeners(page, origin);

  await page.addInitScript(() => {
    if (typeof GPUDevice === "function" && GPUDevice.prototype.destroy) {
      const origDestroy = GPUDevice.prototype.destroy;
      GPUDevice.prototype.destroy = function (...args) {
        console.warn("SMOKE_SPY_DEVICE_DESTROY", new Error("GPUDevice.destroy").stack);
        return origDestroy.apply(this, args);
      };
    }
  });

  await page.goto(origin, { waitUntil: "domcontentloaded", timeout: 20_000 });

  const isolation = await page.evaluate(() => ({
    crossOriginIsolated: window.crossOriginIsolated,
    hasSharedArrayBuffer: typeof SharedArrayBuffer === "function",
  }));
  assert.equal(isolation.crossOriginIsolated, true, "crossOriginIsolated must be true");
  assert.equal(isolation.hasSharedArrayBuffer, true, "SharedArrayBuffer must be available");

  const canvasBox = await page.locator("#simulation-canvas").boundingBox();
  assert.ok(canvasBox && canvasBox.width > 0 && canvasBox.height > 0, "canvas must be visible");

  const settled = await page
    .waitForFunction(
      () => {
        const notice = document.getElementById("status-notice");
        const noticeVisible = notice && !notice.hidden;
        return noticeVisible || document.body.dataset.evoReady === "1";
      },
      null,
      { timeout: 15_000 },
    )
    .catch(() => null);

  if (!settled) {
    await page.waitForTimeout(1500);
  }

  const noticeHidden = await page.locator("#status-notice").evaluate((el) => el.hidden);
  const webgpuReady = await page.evaluate(() => document.body.dataset.evoReady === "1");

  assert.deepEqual(pageErrors, [], `unexpected page errors: ${pageErrors.join("; ")}`);
  assert.deepEqual(failedRequests, [], `failed same-origin requests: ${failedRequests.join("; ")}`);

  if (webgpuReady) {
    try {
      assert.deepEqual(consoleErrors, [], `unexpected console errors: ${consoleErrors.join("; ")}`);
      assert.equal(noticeHidden, true, "status notice must stay hidden when WebGPU is active");

      await page.waitForFunction(
        () => {
          const el = document.getElementById("loading");
          return !el || el.hidden || el.classList.contains("done");
        },
        null,
        { timeout: 5_000 },
      );

      // Zero-chrome boot: UI starts completely hidden until mouse moves!
      const idleAtBoot = await page.evaluate(() => document.body.classList.contains("ui-idle"));
      assert.equal(idleAtBoot, true, "UI must start hidden (ui-idle) before mouse movement");

      const introVisible = await page.locator("#field-intro").isVisible();
      assert.equal(introVisible, true, "opening line must greet the viewer while the chrome is hidden");

      // Moving the mouse reveals the bottom command dock cleanly.
      await page.mouse.move(640, 400);
      const activeAfterMove = await page.evaluate(() => !document.body.classList.contains("ui-idle"));
      assert.equal(activeAfterMove, true, "moving mouse must reveal the dock UI");

      await holdDock(page);

      // Warp toolbar & Fossil drawer toggle cleanly.
      await page.locator('#warp-toolbar button[data-warp="4"]').click();
      const warpPressed = await page
        .locator('#warp-toolbar button[data-warp="4"]')
        .getAttribute("aria-pressed");
      assert.equal(warpPressed, "true", "4x warp button must toggle aria-pressed");
      await page.locator('#warp-toolbar button[data-warp="1"]').click();

      await page.locator("#fossils-btn").click();
      const fossilsOpen = await page.locator("#fossil-drawer").evaluate((el) => !el.hidden);
      assert.equal(fossilsOpen, true, "clicking Fossils must open #fossil-drawer");
      const fossilsExpanded = await page.locator("#fossils-btn").getAttribute("aria-expanded");
      assert.equal(fossilsExpanded, "true", "Fossils button must expose aria-expanded=true");
    } catch (err) {
      const diag = await page
        .evaluate(async () => {
          let adapterInfo = null;
          try {
            const ad = await navigator.gpu?.requestAdapter();
            adapterInfo = ad?.info
              ? {
                  vendor: ad.info.vendor,
                  architecture: ad.info.architecture,
                  device: ad.info.device,
                  description: ad.info.description,
                }
              : null;
          } catch {}
          return {
            adapterInfo,
            dockHidden: document.getElementById("dock")?.hidden,
            dockInert: document.getElementById("dock")?.inert,
            noticeHidden: document.getElementById("status-notice")?.hidden,
            noticeTitle: document.getElementById("status-notice-title")?.textContent,
            noticeBody: document.getElementById("status-notice-body")?.textContent,
            noticeDetail: document.getElementById("status-notice-detail")?.textContent,
          };
        })
        .catch(() => ({}));
      console.error(
        "SMOKE_DIAG:",
        JSON.stringify({
          browserVersion: browser.version(),
          pageErrors,
          consoleErrors,
          consoleLogs,
          diag,
        }),
      );
      throw err;
    }

    // Verify Fossil drawer & close button stay unobstructed at 1280×800 and don't overlap Inspector
    const overlapCheck = await page.evaluate(() => {
      const fossil = document.getElementById("fossil-drawer");
      const closeBtn = document.getElementById("fossil-close-btn");
      const inspector = document.getElementById("inspector-card");
      const fRect = fossil.getBoundingClientRect();
      const cRect = closeBtn.getBoundingClientRect();
      const topEl = document.elementFromPoint(cRect.left + cRect.width / 2, cRect.top + cRect.height / 2);
      const bothVisible = inspector && !inspector.hidden;
      let overlaps = false;
      if (bothVisible) {
        const iRect = inspector.getBoundingClientRect();
        overlaps = !(
          fRect.right <= iRect.left ||
          iRect.right <= fRect.left ||
          fRect.bottom <= iRect.top ||
          iRect.bottom <= fRect.top
        );
      }
      return {
        closeUnobstructed: Boolean(topEl && closeBtn.contains(topEl)),
        fossilInBounds: fRect.left >= 0 && fRect.right <= window.innerWidth && fRect.top >= 0 && fRect.bottom <= window.innerHeight,
        overlaps,
      };
    });
    assert.equal(overlapCheck.closeUnobstructed, true, "Fossil close button must be unobstructed at 1280x800");
    assert.equal(overlapCheck.fossilInBounds, true, "Fossil drawer must stay within 1280x800 viewport");
    assert.equal(overlapCheck.overlaps, false, "Fossil drawer and Inspector must not overlap at 1280x800");

    // Verify wide desktop (>=1360px) allows both side-by-side without overlap
    await page.setViewportSize({ width: 1440, height: 900 });
    const wideNonOverlap = await page.evaluate(() => {
      const fossil = document.getElementById("fossil-drawer");
      const inspector = document.getElementById("inspector-card");
      const prevHidden = inspector.hidden;
      inspector.hidden = false;
      const fRect = fossil.getBoundingClientRect();
      const iRect = inspector.getBoundingClientRect();
      inspector.hidden = prevHidden;
      return fRect.right <= iRect.left || iRect.right <= fRect.left;
    });
    assert.equal(wideNonOverlap, true, "Fossil drawer and Inspector must sit side-by-side without overlap at 1440px");
    await page.setViewportSize({ width: 1280, height: 800 });

    await page.locator("#fossil-close-btn").click();

    // Lab drawer starts collapsed and opens/closes cleanly.
    const collapsedInitial = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed") && !el.hidden);
    assert.equal(collapsedInitial, true, "controls drawer must start collapsed");

    await page.locator("#controls-toggle").click();
    const expanded = await page
      .locator("#controls")
      .evaluate((el) => {
        const r = el.getBoundingClientRect();
        const closeBtn = document.getElementById("controls-close");
        const cRect = closeBtn.getBoundingClientRect();
        const topEl = document.elementFromPoint(cRect.left + cRect.width / 2, cRect.top + cRect.height / 2);
        return {
          open: !el.classList.contains("collapsed"),
          dockedLeft: r.left < 60 && r.right < window.innerWidth * 0.45,
          closeUnobstructed: Boolean(topEl && closeBtn.contains(topEl)),
        };
      });
    assert.equal(expanded.open, true, "clicking controls toggle must expand lab drawer");
    assert.equal(expanded.dockedLeft, true, "controls drawer must be left-docked on desktop >=1100px");
    assert.equal(expanded.closeUnobstructed, true, "Lab close button must stay unobstructed in sticky header");

    await page.locator("#scenario-select").selectOption("abyss");
    await page.locator("#scenario-select").selectOption("soup");

    // Verify Lab tabs switch cleanly and honest muted audio UI renders on Optics tab
    await page.locator("#tab-optics").click();
    const opticsState = await page.evaluate(() => ({
      opticsVisible: !document.getElementById("panel-optics").hidden,
      soundText: document.getElementById("lab-sound-btn")?.textContent?.trim() || "",
      volMuted: document.getElementById("volume-row")?.classList.contains("is-muted") || false,
    }));
    assert.equal(opticsState.opticsVisible, true, "Optics tab panel must become visible");
    assert.ok(opticsState.soundText.includes("Muted"), `Expected honest muted button label, got: ${opticsState.soundText}`);
    assert.equal(opticsState.volMuted, true, "Volume row must be visually dimmed while muted");

    // Unmuting hands parts to living lineages; muting clears them.
    await page.keyboard.press("m");
    await page.waitForFunction(() => document.querySelectorAll(".band-chip").length > 0, null, { timeout: 15_000 });
    await page.keyboard.press("m");
    await page.waitForFunction(() => document.getElementById("field-band").hidden, null, { timeout: 5_000 });

    await page.locator("#tab-about").click();
    const aboutVisible = await page.locator("#panel-about").evaluate((el) => !el.hidden);
    assert.equal(aboutVisible, true, "About tab panel must become visible");
    await page.locator("#tab-world").click();

    await page.locator("#shortcuts-btn").click();
    const popoverOpen = await page
      .locator("#shortcuts-popover")
      .evaluate((el) => el.matches(":popover-open"));
    assert.equal(popoverOpen, true, "shortcuts popover must open");
    await page.keyboard.press("Escape");

    await page.mouse.click(640, 400);
    const collapsedAfterOutside = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed"));
    assert.equal(collapsedAfterOutside, true, "clicking outside controls must collapse drawer");

    await page.locator("#controls-toggle").click();
    await page.keyboard.press("Escape");
    const collapsedAfterEsc = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed"));
    assert.equal(collapsedAfterEsc, true, "pressing Escape must collapse drawer");

    console.log(
      "Smoke test passed (zero-chrome idle boot, mouse-reveal dock, WebGPU microscopy, left-docked tabbed Lab, fossils, habitats & popover verified).",
    );
  } else {
    assert.equal(noticeHidden, false, "expected #status-notice when WebGPU is unavailable");
    const title = await page.locator("#status-notice-title").textContent();
    assert.equal(title, "WebGPU required", `unexpected notice title: ${title}`);
    const controlsInert = await page.locator("#controls").evaluate((el) => el.hidden && el.inert);
    assert.equal(controlsInert, true, "controls must be hidden and inert when WebGPU fails");
    console.log("Smoke test passed (headless no-GPU fallback notice verified).");
  }

  await context.close();
}

async function checkNoWebGpuFallback(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const { pageErrors, failedRequests } = attachListeners(page, origin);

  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, "gpu", {
      get: () => undefined,
      configurable: true,
    });
  });

  await page.goto(origin, { waitUntil: "domcontentloaded", timeout: 20_000 });
  await page.waitForFunction(
    () => {
      const notice = document.getElementById("status-notice");
      return Boolean(notice && !notice.hidden);
    },
    null,
    { timeout: 10_000 },
  );

  const title = await page.locator("#status-notice-title").textContent();
  const controlsInert = await page.locator("#controls").evaluate((el) => el.hidden && el.inert);
  assert.equal(title, "WebGPU required");
  assert.equal(controlsInert, true);
  assert.deepEqual(pageErrors, [], `unexpected page errors on fallback: ${pageErrors.join("; ")}`);
  assert.deepEqual(failedRequests, [], `failed same-origin requests: ${failedRequests.join("; ")}`);
  console.log("WebGPU-unavailable fallback smoke check passed.");
  await context.close();
}

async function checkMobileDock(browser) {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });
  const page = await context.newPage();
  const { pageErrors, consoleLogs, failedRequests } = attachListeners(page, origin);

  await page.goto(origin, { waitUntil: "domcontentloaded", timeout: 20_000 });
  const settled = await page
    .waitForFunction(
      () => {
        const notice = document.getElementById("status-notice");
        return Boolean((notice && !notice.hidden) || document.body.dataset.evoReady === "1");
      },
      null,
      { timeout: 15_000 },
    )
    .catch(() => null);
  if (!settled) await page.waitForTimeout(1500);

  const webgpuReady = await page.evaluate(() => document.body.dataset.evoReady === "1");
  assert.deepEqual(pageErrors, [], `mobile page errors: ${pageErrors.join("; ")}`);
  assert.deepEqual(failedRequests, [], `mobile failed requests: ${failedRequests.join("; ")}`);

  if (webgpuReady) {
    // Wake UI via touch tap on canvas (must reveal dock without feeding)
    await page.touchscreen.tap(195, 422);
    await page.waitForFunction(() => !document.body.classList.contains("ui-idle"), null, { timeout: 3_000 });

    const dockAudit = await page.evaluate(() => {
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const dock = document.getElementById("dock");
      const buttons = [...dock.querySelectorAll("button")].filter((b) => {
        const style = getComputedStyle(b);
        return style.display !== "none" && style.visibility !== "hidden";
      });
      const items = buttons.map((b) => {
        const r = b.getBoundingClientRect();
        return {
          id: b.id || b.dataset.warp || b.textContent.trim(),
          left: r.left,
          right: r.right,
          top: r.top,
          bottom: r.bottom,
          width: r.width,
          height: r.height,
        };
      });
      const cellsHidden = getComputedStyle(document.getElementById("hud-cells")).display === "none";
      const sepHidden = getComputedStyle(document.querySelector(".dock-sep-cells")).display === "none";
      return { vw, vh, items, cellsHidden, sepHidden };
    });

    assert.equal(dockAudit.cellsHidden, true, "#hud-cells must be hidden at 390px");
    assert.equal(dockAudit.sepHidden, true, "trailing separator before #hud-cells must be hidden at 390px");

    const ids = dockAudit.items.map((x) => x.id);
    assert.ok(ids.includes("dock-sound-btn"), "Toggle sound button must be visible at 390px");
    assert.ok(ids.includes("controls-toggle"), "Open lab settings button must be visible at 390px");

    for (const item of dockAudit.items) {
      assert.ok(
        item.width > 0 &&
          item.height > 0 &&
          item.left >= 0 &&
          item.right <= dockAudit.vw &&
          item.top >= 0 &&
          item.bottom <= dockAudit.vh,
        `mobile dock button "${item.id}" out of bounds at 390x844: ${JSON.stringify(item)}`,
      );
    }

    await holdDock(page);
    await page.locator("#controls-toggle").click();
    const controlsBox = await page.locator("#controls").boundingBox();
    assert.ok(
      controlsBox && controlsBox.x >= 0 && controlsBox.x + controlsBox.width <= 390,
      "lab controls bottom sheet must fit within 390px width",
    );
    await page.locator("#controls-close").click();

    await holdDock(page);
    await page.locator("#dock-status-btn").click();
    const fossilsBox = await page.locator("#fossil-drawer").boundingBox();
    assert.ok(
      fossilsBox && fossilsBox.x >= 0 && fossilsBox.x + fossilsBox.width <= 390,
      "fossil bottom sheet must fit within 390px width",
    );
    console.log("Mobile 390x844 dock & unified bottom-sheet layout check passed.");
  } else {
    console.log("Mobile 390x844 check skipped dock assertions (WebGPU unavailable in headless context).");
  }

  await context.close();
}

/** Find an on-screen creature in the paused tank by asking the hover label. */
function findCreature(page) {
  return page.evaluate(() => {
    const canvas = document.getElementById("simulation-canvas");
    for (let y = 120; y < innerHeight - 160; y += 8) {
      for (let x = 60; x < innerWidth - 60; x += 8) {
        canvas.dispatchEvent(
          new PointerEvent("pointermove", { clientX: x, clientY: y, pointerType: "mouse", bubbles: true }),
        );
        if (canvas.classList.contains("is-over-creature")) return { x, y };
      }
    }
    return null;
  });
}

/** Step through the lineage chart until `done`. A slow machine takes a while to record its first lineages. */
async function stepLineages(page, done) {
  await page.locator("#muller-canvas").focus();
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    await page.keyboard.press("ArrowRight");
    if (await done()) return true;
    await page.waitForTimeout(300);
  }
  return false;
}

/** Load a known tank and pause it, once `beforePause` has finished with the running one. */
async function openPausedTank(page, beforePause = () => page.waitForTimeout(1500)) {
  await page.goto(new URL("/?habitat=tidal&seed=21", origin).toString(), { waitUntil: "domcontentloaded" });
  const ready = await page
    .waitForFunction(() => document.body.dataset.evoReady === "1", null, { timeout: 15_000 })
    .catch(() => null);
  if (!ready) return null;
  await beforePause();
  await page.keyboard.press("Space");
  const spot = await findCreature(page);
  assert.ok(spot, "a creature must be on screen");
  return spot;
}

const inspectorOpen = (page) => page.locator("#inspector-card").evaluate((el) => !el.hidden);
const toastText = (page) => page.locator("#status-toast").textContent();

async function checkSelection(browser) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await context.newPage();
  const { pageErrors } = attachListeners(page, origin);
  const isolating = async () => /Isolating/.test(await page.locator("#muller-caption").textContent());
  const spot = await openPausedTank(page, async () => {
    await page.keyboard.press("e");
    assert.equal(await stepLineages(page, isolating), true, "the lineage chart must become selectable");
    await page.keyboard.press("Escape");
    await page.keyboard.press("e");
  });
  if (!spot) {
    console.log("Selection check skipped (WebGPU unavailable in headless context).");
    await context.close();
    return;
  }

  await page.mouse.click(spot.x, spot.y);
  assert.equal(await inspectorOpen(page), true, "clicking a creature must open the inspector");

  // Looking at another lineage closes the inspector without reporting a death.
  await page.keyboard.press("e");
  const closed = await stepLineages(page, async () => !(await inspectorOpen(page)));
  assert.equal(closed, true, "selecting another lineage must close the inspector");
  assert.doesNotMatch(await toastText(page), /died/, "a creature that is still alive must not be reported dead");
  await page.keyboard.press("Escape");
  await page.keyboard.press("e");

  // A new random world stays in its habitat, in the page and in the shared link.
  await page.locator("#scenario-select").evaluate((el) => {
    el.value = "soup";
    el.dispatchEvent(new Event("change"));
  });
  await page.keyboard.press("n");
  const world = await page.evaluate(() => ({
    habitat: new URL(location.href).searchParams.get("habitat"),
    seed: new URL(location.href).searchParams.get("seed"),
    select: document.getElementById("scenario-select").value,
  }));
  assert.equal(world.habitat, "soup", "the link must keep the habitat after a new random world");
  assert.equal(world.select, "soup", "the habitat menu must show the real habitat");
  assert.notEqual(world.seed, "29", "a new random world must have a new seed");
  assert.deepEqual(pageErrors, [], `selection page errors: ${pageErrors.join("; ")}`);
  await context.close();
  console.log("Selection check passed (inspect, switch lineage, random world link).");
}

/** Choose a creature, trace its line, let its family end, then follow one that outlived it. */
async function checkFamily(browser, viewport, attempts = 6) {
  const phone = viewport.width < 700;
  const context = await browser.newContext({ viewport, hasTouch: phone, isMobile: phone });
  const page = await context.newPage();
  const { pageErrors } = attachListeners(page, origin);
  const spot = await openPausedTank(page);
  if (spot) {
    if (phone) await page.touchscreen.tap(spot.x, spot.y);
    else await page.mouse.click(spot.x, spot.y);
    assert.match(await page.locator("#inspect-family").textContent(), /^Family: [1-9]\d* alive, \d+ born$/);

    await page.locator("#inspect-trace-btn").click();
    await page.locator("#trace").waitFor({ state: "visible" });
    assert.match(await page.locator(".trace-step").last().textContent(), /Generation 0.*founder/i);
    await page.keyboard.press("Escape");
    assert.equal(await page.locator("#trace").isVisible(), false, "Escape must close the trace");
    assert.equal(await inspectorOpen(page), true, "closing the trace must return to the creature");
    await page.locator("#inspect-close-btn").click();
    await page.locator("#family-visit").click();
    assert.equal(await inspectorOpen(page), true, "the family line must lead back to a member");

    if (!(await endFamily(page))) {
      await context.close();
      assert.ok(attempts > 1, "a family must end after its bottlenecks");
      return checkFamily(browser, viewport, attempts - 1);
    }
    assert.match(await page.locator("#family-title").textContent(), /^Your family lasted \d/);
    assert.match(await page.locator("#family-others").textContent(), /^Of the \d+ creatures alive when you chose it, \d+/);
    await page.locator("#family-next").click();
    assert.equal(await inspectorOpen(page), true, "following a survivor must open it");
    assert.equal(await page.locator("#family-ended").isVisible(), false, "a new family replaces the old notice");
    assert.deepEqual(pageErrors, [], `family page errors: ${pageErrors.join("; ")}`);
    console.log(`Family check passed at ${viewport.width}px (follow, trace, ending, survivor).`);
  }
  await context.close();
}

/** Bottlenecks end most families at once. @returns {Promise<boolean>} false for a lucky one */
async function endFamily(page) {
  const ended = page.locator("#family-ended:not([hidden])");
  for (let i = 0; i < 6; i++) {
    if (await ended.count()) return true;
    await page.locator("#cull").evaluate((el) => el.click());
  }
  return (await ended.count()) > 0;
}

async function checkWakingTap(browser) {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const spot = await openPausedTank(page);
  if (spot) {
    await page.waitForFunction(() => document.body.classList.contains("ui-idle"), null, { timeout: 15_000 });
    await page.touchscreen.tap(spot.x, spot.y);
    assert.equal(await inspectorOpen(page), true, "the first tap after an idle spell must open the creature");
    console.log("Waking tap check passed (first tap opens a creature).");
  }
  await context.close();
}

/** Leap ahead on a desktop and a phone, and read the card that follows. */
async function checkJump(browser, viewport) {
  const context = await browser.newContext({ viewport });
  const page = await context.newPage();
  const { pageErrors } = attachListeners(page, origin);
  if (await openPausedTank(page)) {
    await page.keyboard.press("g");
    assert.equal(await page.locator("#jump-veil").isVisible(), true, "a jump must dim the tank");
    const before = Number(await page.locator("#jump-count").textContent());
    await page.locator("#then-now").waitFor({ state: "visible", timeout: 90_000 });
    assert.equal(await page.locator("#jump-veil").isVisible(), false, "the veil must lift when the card opens");
    assert.ok(Number(await page.locator("#jump-count").textContent()) > before, "the generation count must rise");
    assert.match(await page.locator("#then-now-fact").textContent(), /of the \d+ creatures alive when you jumped still/);
    assert.match(await page.locator("#then-side").textContent(), /Then.*Generation 0.*The founder/s);
    const box = await page.locator("#then-now").boundingBox();
    assert.ok(
      box.x >= 0 && box.y >= 0 && box.x + box.width <= viewport.width && box.y + box.height <= viewport.height,
      `the card must fit in ${viewport.width}x${viewport.height}: ${JSON.stringify(box)}`,
    );
    await page.keyboard.press("Escape");
    assert.equal(await page.locator("#then-now").isVisible(), false, "Escape must close the card");

    await page.keyboard.press("g");
    await page.keyboard.press("Escape");
    await page.locator("#then-now").waitFor({ state: "visible", timeout: 10_000 });
    assert.match(await page.locator("#then-now").textContent(), /The jump stopped early/);
    assert.deepEqual(pageErrors, [], `jump page errors: ${pageErrors.join("; ")}`);
    console.log(`Jump check passed at ${viewport.width}x${viewport.height} (count, card, stop early).`);
  }
  await context.close();
}

const boxesOf = (page, selector) =>
  page.locator(selector).evaluateAll((els) =>
    els.map((el) => {
      const { left, top, right, bottom, width, height } = el.getBoundingClientRect();
      return { name: el.id || el.textContent.trim(), left, top, right, bottom, width, height };
    }).filter((b) => b.width > 0),
  );

/** On the smallest phones, upright and on their side, every control is on screen and big enough to tap. */
async function checkSmallPhone(browser, viewport) {
  const context = await browser.newContext({ viewport, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const { pageErrors } = attachListeners(page, origin);
  const size = `${viewport.width}x${viewport.height}`;
  const allFit = (boxes, minSize) => {
    assert.ok(boxes.length > 0, `no controls found at ${size}`);
    for (const b of boxes) {
      const inside = b.left >= 0 && b.top >= 0 && b.right <= viewport.width && b.bottom <= viewport.height;
      assert.ok(inside && b.width >= minSize && b.height >= minSize, `"${b.name}" at ${size}: ${JSON.stringify(b)}`);
    }
  };
  const spot = await openPausedTank(page);
  if (spot) {
    await holdDock(page);
    allFit(await boxesOf(page, "#dock button"), 40);
    await page.touchscreen.tap(spot.x, spot.y);
    assert.equal(await inspectorOpen(page), true, `a tap must open the creature at ${size}`);
    assert.equal(await page.locator("#inspect-follow-btn").getAttribute("aria-pressed"), "true", "a phone follows it");
    allFit(await boxesOf(page, "#inspector-card .inspect-actions button"), 36);
    await page.locator("#inspect-close-btn").click();

    await page.keyboard.press("g");
    await page.keyboard.press("Escape");
    await page.locator("#then-now").waitFor({ state: "visible", timeout: 10_000 });
    allFit(await boxesOf(page, ".then-now-actions button"), 40);
    assert.deepEqual(pageErrors, [], `small phone page errors: ${pageErrors.join("; ")}`);
    console.log(`Small phone check passed at ${size} (dock, follow, card buttons).`);
  }
  await context.close();
}

/** The graphics device is destroyed under the running page: it must draw the same world on a new one. */
async function checkLostDevice(browser) {
  const context = await browser.newContext({ viewport: { width: 1000, height: 700 } });
  const page = await context.newPage();
  const { pageErrors, consoleErrors } = attachListeners(page, origin);
  await page.addInitScript(() => {
    window.devices = [];
    if (typeof GPUAdapter !== "function") return;
    const { requestDevice } = GPUAdapter.prototype;
    GPUAdapter.prototype.requestDevice = async function (...args) {
      const device = await requestDevice.apply(this, args);
      window.devices.push(device);
      return device;
    };
  });
  if (await openPausedTank(page)) {
    const before = await page.evaluate(() => window.devices.length);
    await page.evaluate(() => window.devices.at(-1).destroy());
    await page.waitForFunction((n) => window.devices.length > n, before, { timeout: 20_000 });
    await page.waitForFunction(() => /Graphics restarted/.test(document.getElementById("status-toast").textContent), null, {
      timeout: 20_000,
    });
    // The world goes on: a leap still runs, and shows its card.
    await page.keyboard.press("g");
    await page.keyboard.press("Escape");
    await page.locator("#then-now").waitFor({ state: "visible", timeout: 10_000 });
    assert.equal(await page.locator("#status-notice").isHidden(), true, "a lost device must not end the page");
    assert.deepEqual(pageErrors, [], `lost device page errors: ${pageErrors.join("; ")}`);
    const others = consoleErrors.filter((line) => !line.includes("WebGPU device lost"));
    assert.deepEqual(others, [], `lost device console errors: ${others.join("; ")}`);
    console.log("Lost graphics device check passed (rebuilt, same world).");
  }
  await context.close();
}

/** Just after a deploy a new file can be missing for a moment: the page must wait for it and start. */
async function checkMissingFile(browser) {
  const context = await browser.newContext({ viewport: { width: 1000, height: 700 }, serviceWorkers: "block" });
  const page = await context.newPage();
  let refusals = 0;
  await page.route(/\/js\/camera\.js/, (route) => {
    refusals += 1;
    return refusals <= 3 ? route.fulfill({ status: 404, body: "" }) : route.continue();
  });
  await page.goto(origin, { waitUntil: "domcontentloaded", timeout: 20_000 });
  await page.waitForFunction(
    () => document.body.dataset.evoReady === "1" || document.getElementById("status-notice").hidden === false,
    null,
    { timeout: 45_000 },
  );
  assert.ok(refusals > 3, "the missing file must be asked for again");
  console.log("Missing file check passed (the page waits, then starts).");
  await context.close();
}

/** Everything in the Lab, and every way of moving about, does what it says. */
async function checkControls(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
  const page = await context.newPage();
  const { pageErrors, consoleErrors } = attachListeners(page, origin);
  if (!(await openPausedTank(page))) return context.close();
  const press = (id) => page.locator(id).evaluate((el) => el.click());
  const says = (pattern) => async () => assert.match(await toastText(page), pattern);
  const valueOf = (id) => page.locator(id).evaluate((el) => Number(el.value));
  const setSlider = (id, value) => page.locator(id).evaluate((el, v) => {
    el.value = v;
    el.dispatchEvent(new Event("input", { bubbles: true }));
  }, value);
  const picture = async () => (await page.locator("#simulation-canvas").screenshot()).toString("base64");

  for (const [id, readout, value] of [["#param-sunlight", "#val-sunlight", "1.8"], ["#glow", "#glow-value", "0.6"], ["#volume-slider", "#volume-value", "20"]]) {
    const start = await valueOf(id);
    await setSlider(id, value);
    assert.match(await page.locator(readout).textContent(), new RegExp(value));
    await page.locator(id).evaluate((el) => el.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })));
    assert.equal(await valueOf(id), start, `a double-click must reset ${id}`);
    await says(/reset to/)();
  }
  await page.keyboard.press("ArrowUp");
  assert.equal(await valueOf("#volume-slider"), 55, "the up arrow must raise the volume");

  await press("#color-mode");
  assert.equal(await page.locator("#color-mode-badge").textContent(), "Lineage");
  await press(".shock-btn[data-shock='2']");
  await says(/Mutagen pulse/)();
  await page.keyboard.press("4");
  await says(/warp 4/)();
  await page.keyboard.press("a");
  assert.equal(await page.locator("#autopilot-toggle").isChecked(), true, "A must start the autopilot");

  await page.mouse.move(640, 300);
  await page.mouse.wheel(0, -400);
  assert.equal(await page.locator("#autopilot-toggle").isChecked(), false, "zooming by hand must stop the autopilot");
  await page.waitForTimeout(300);
  const before = await picture();
  await page.mouse.down();
  await page.mouse.move(500, 420, { steps: 4 });
  await page.mouse.up();
  await page.waitForTimeout(300);
  assert.notEqual(await picture(), before, "dragging must move the water");
  assert.equal(await inspectorOpen(page), false, "a drag is not a tap");

  await press("#snapshot-save-btn");
  assert.equal(await page.locator(".snapshot-item").count(), 1, "a bookmark must be listed");
  const download = page.waitForEvent("download");
  await press("#snapshot-export-btn");
  const file = await (await download).path();
  await page.locator("#scenario-select").evaluate((el) => {
    el.value = "abyss";
    el.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await page.waitForFunction(() => /habitat=abyss/.test(location.search));
  for (const restore of [() => press(".snapshot-load-btn"), () => page.locator("#snapshot-import-input").setInputFiles(file)]) {
    await page.waitForTimeout(400);
    await restore();
    await page.waitForFunction(() => /^Restored/.test(document.getElementById("status-toast").textContent));
    assert.match(page.url(), /habitat=tidal&seed=21/);
    assert.equal(await page.locator("#scenario-select").inputValue(), "tidal");
    await page.locator("#new-seed").evaluate((el) => el.click());
  }
  await press(".snapshot-del-btn");
  assert.equal(await page.locator(".snapshot-item").count(), 0, "a deleted bookmark must go");

  assert.deepEqual(pageErrors, [], `controls page errors: ${pageErrors.join("; ")}`);
  assert.deepEqual(consoleErrors, [], `controls console errors: ${consoleErrors.join("; ")}`);
  console.log("Controls check passed (sliders, lens, pressures, camera, bookmarks, files).");
  await context.close();
}

async function checkCompanionPages(browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const { pageErrors, consoleErrors, failedRequests } = attachListeners(page, origin);

  for (const path of ["/biology", "/sound"]) {
    await page.goto(new URL(path, origin).toString(), { waitUntil: "domcontentloaded", timeout: 15_000 });
    const h1 = await page.locator("h1").textContent();
    assert.ok(h1 && h1.trim().length > 0, `expected non-empty h1 on ${path}`);
  }
  assert.deepEqual(pageErrors, [], `companion page errors: ${pageErrors.join("; ")}`);
  assert.deepEqual(consoleErrors, [], `companion console errors: ${consoleErrors.join("; ")}`);
  assert.deepEqual(failedRequests, [], `companion failed requests: ${failedRequests.join("; ")}`);
  console.log("Companion essay pages (/biology, /sound) smoke check passed.");
  await context.close();
}

const CHECKS = [
  (browser) => checkFamily(browser, { width: 1440, height: 900 }),
  (browser) => checkFamily(browser, { width: 390, height: 844 }),
  (browser) => checkJump(browser, { width: 1440, height: 900 }),
  (browser) => checkJump(browser, { width: 390, height: 844 }),
  checkMissingFile,
  checkControls,
  checkMobileDock,
  checkSelection,
  checkWakingTap,
  (browser) => checkSmallPhone(browser, { width: 360, height: 560 }),
  (browser) => checkSmallPhone(browser, { width: 844, height: 340 }),
  checkLostDevice,
  checkNoWebGpuFallback,
  checkCompanionPages,
];
// CI draws on the processor, where two tanks at once would run each other late.
const LANES = process.platform === "darwin" ? 3 : 1;

const browser = await launchBrowser();
try {
  await checkPrimaryBoot(browser);
  const waiting = [...CHECKS];
  const lane = async () => {
    while (waiting.length) await waiting.shift()(browser);
  };
  await Promise.all(Array.from({ length: LANES }, lane));
} finally {
  await browser.close();
}
