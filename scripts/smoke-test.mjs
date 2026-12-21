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
  const webgpuReady = consoleLogs.some((line) =>
    line.includes("WebGPU renderer initialized successfully!"),
  );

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

      // Moving the mouse reveals the bottom command dock cleanly.
      await page.mouse.move(640, 400);
      const activeAfterMove = await page.evaluate(() => !document.body.classList.contains("ui-idle"));
      assert.equal(activeAfterMove, true, "moving mouse must reveal the dock UI");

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
      if (process.env.CI) {
        const probe = async (label, url, launchOpts = {}) => {
          let pb;
          try {
            pb = await chromium.launch(launchOpts);
            const pctx = await pb.newContext({ viewport: { width: 1280, height: 800 } });
            const pp = await pctx.newPage();
            const ev = attachListeners(pp, url);
            await pp.goto(url, { waitUntil: "domcontentloaded", timeout: 20_000 });
            await pp
              .waitForFunction(() => document.body.dataset.evoReady === "1", null, { timeout: 10_000 })
              .catch(() => {});
            await pp.waitForTimeout(4000);
            const ready = await pp.evaluate(() => ({
              evoReady: document.body.dataset.evoReady || null,
              noticeHidden: document.getElementById("status-notice")?.hidden,
              noticeTitle: document.getElementById("status-notice-title")?.textContent || "",
              dockHidden: document.getElementById("dock")?.hidden,
            }));
            console.error(`SMOKE_PROBE[${label}]:`, JSON.stringify({ ready, ...ev }));
          } catch (pe) {
            console.error(`SMOKE_PROBE[${label}]_ERR:`, pe?.message || String(pe));
          } finally {
            await pb?.close().catch(() => {});
          }
        };
        const baseArgs = [
          "--enable-unsafe-webgpu",
          "--use-gl=angle",
          "--use-angle=swiftshader",
          "--enable-unsafe-swiftshader",
          "--disable-gpu-sandbox",
          "--disable-dev-shm-usage",
        ];
        await probe("live-21ba090", "https://evo.tre.systems/", { headless: true, args: baseArgs });
        await probe("head-full-chromium", origin, { headless: true, channel: "chromium", args: baseArgs });
        await probe("head-no-watchdog", origin, {
          headless: true,
          args: [...baseArgs, "--disable-gpu-watchdog"],
        });
      }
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

  const webgpuReady = consoleLogs.some((line) =>
    line.includes("WebGPU renderer initialized successfully!"),
  );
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

    await page.locator("#controls-toggle").click();
    const controlsBox = await page.locator("#controls").boundingBox();
    assert.ok(
      controlsBox && controlsBox.x >= 0 && controlsBox.x + controlsBox.width <= 390,
      "lab controls bottom sheet must fit within 390px width",
    );
    await page.locator("#controls-close").click();

    await page.locator("#fossils-btn").click();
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

const browser = await launchBrowser();
try {
  await checkPrimaryBoot(browser);
  await checkMobileDock(browser);
  await checkNoWebGpuFallback(browser);
  await checkCompanionPages(browser);
} finally {
  await browser.close();
}
