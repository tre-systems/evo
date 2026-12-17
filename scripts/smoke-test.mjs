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

  // Wait until either WebGPU initializes or the persistent notice appears.
  const settled = await page.waitForFunction(
    () => {
      const notice = document.getElementById("status-notice");
      const noticeVisible = notice && !notice.hidden;
      return noticeVisible || document.body.dataset.evoReady === "1";
    },
    null,
    { timeout: 15_000 },
  ).catch(() => null);

  // Also check console log in case app ran without a data marker (give renderer 1.5s to settle).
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

    // Controls start collapsed so the simulation stays full-bleed by default.
    const collapsedInitial = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed") && !el.hidden);
    assert.equal(collapsedInitial, true, "controls panel must start collapsed");

    // Clicking the handle expands controls; clicking outside collapses them.
    await page.locator("#controls-toggle").click();
    const expanded = await page
      .locator("#controls")
      .evaluate((el) => !el.classList.contains("collapsed"));
    assert.equal(expanded, true, "clicking controls toggle must expand panel");

    await page.mouse.click(40, 40);
    const collapsedAfterOutside = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed"));
    assert.equal(collapsedAfterOutside, true, "clicking outside controls must collapse panel");

    // Re-expand and verify Escape also collapses the panel.
    await page.locator("#controls-toggle").click();
    await page.keyboard.press("Escape");
    const collapsedAfterEsc = await page
      .locator("#controls")
      .evaluate((el) => el.classList.contains("collapsed"));
    assert.equal(collapsedAfterEsc, true, "pressing Escape must collapse panel");
    console.log("Smoke test passed (live WebGPU canvas + controls toggle verified).");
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
  const { pageErrors, consoleErrors, failedRequests } = attachListeners(page, origin);

  await page.addInitScript(() => {
    Object.defineProperty(navigator, "gpu", { value: undefined, configurable: true });
  });

  await page.goto(origin, { waitUntil: "domcontentloaded", timeout: 20_000 });
  await page.locator("#status-notice:not([hidden])").waitFor({ timeout: 10_000 });

  assert.deepEqual(pageErrors, [], `unexpected page errors in fallback: ${pageErrors.join("; ")}`);
  assert.deepEqual(consoleErrors, [], `unexpected console errors in fallback: ${consoleErrors.join("; ")}`);
  assert.deepEqual(failedRequests, [], `failed requests in fallback: ${failedRequests.join("; ")}`);

  const title = await page.locator("#status-notice-title").textContent();
  assert.equal(title, "WebGPU required");
  const controlsInert = await page.locator("#controls").evaluate((el) => el.hidden && el.inert);
  assert.equal(controlsInert, true, "controls must be hidden and inert without WebGPU");

  console.log("WebGPU-unavailable fallback smoke check passed.");
  await context.close();
}

const browser = await launchBrowser();
try {
  await checkPrimaryBoot(browser);
  await checkNoWebGpuFallback(browser);
} finally {
  await browser.close();
}
