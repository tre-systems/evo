import assert from "node:assert/strict";
import { chromium } from "playwright-core";

const origin = new URL(process.argv[2] ?? "http://127.0.0.1:8788").toString();

async function launchBrowser() {
  const args = ["--enable-unsafe-webgpu"];
  if (process.platform === "darwin") {
    args.push("--use-gl=angle", "--use-angle=metal");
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
  const pageErrors = [];
  const consoleErrors = [];
  const consoleLogs = [];
  const failedRequests = [];

  page.on("pageerror", (err) => pageErrors.push(err.message));
  page.on("console", (msg) => {
    if (msg.type() === "error") consoleErrors.push(msg.text());
    else consoleLogs.push(msg.text());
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
    await page.locator("#fossil-close-btn").click();

    // Lab drawer starts collapsed and opens/closes cleanly.
    const collapsedInitial = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed") && !el.hidden);
    assert.equal(collapsedInitial, true, "controls drawer must start collapsed");

    await page.locator("#controls-toggle").click();
    const expanded = await page
      .locator("#controls")
      .evaluate((el) => !el.classList.contains("collapsed"));
    assert.equal(expanded, true, "clicking controls toggle must expand lab drawer");

    await page.locator("#scenario-select").selectOption("abyss");
    await page.locator("#scenario-select").selectOption("soup");
    await page.locator("#shortcuts-btn").click();
    const popoverOpen = await page
      .locator("#shortcuts-popover")
      .evaluate((el) => el.matches(":popover-open"));
    assert.equal(popoverOpen, true, "shortcuts popover must open");
    await page.keyboard.press("Escape");

    await page.mouse.click(40, 40);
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
      "Smoke test passed (zero-chrome idle boot, mouse-reveal dock, WebGPU microscopy, fossils, habitats & popover verified).",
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
  await checkNoWebGpuFallback(browser);
  await checkCompanionPages(browser);
} finally {
  await browser.close();
}
