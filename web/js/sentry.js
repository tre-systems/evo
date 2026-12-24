// Sends errors, and nothing else, to Sentry: no visits, no timings, no recordings, no IP address.
//
// Only the live site reports. Errors from before Sentry has loaded wait in a queue.
(() => {
  const config = window.TRE_STATIC_SENTRY_CONFIG;
  if (!config?.dsn || !location.hostname.endsWith(".tre.systems")) return;

  // Sentry's own additions that no bug here needs: a record of every visit, and language and time zone.
  const UNWANTED = ["BrowserSession", "CultureContext"];
  // Expected browser capability absence when WebGPU is exposed without a compatible adapter.
  const IGNORE_ERRORS = [/Failed to find WebGPU adapter:\s*NotFound\b/i];
  const waiting = [];
  const keep = (event) => waiting.push(event.error ?? event.reason);
  window.addEventListener("error", keep);
  window.addEventListener("unhandledrejection", keep);
  // For errors the page catches itself, in order to explain them.
  window.evoReport = (error) => waiting.push(error);

  const start = () => {
    window.removeEventListener("error", keep);
    window.removeEventListener("unhandledrejection", keep);
    window.Sentry.init({
      dsn: config.dsn,
      environment: config.environment,
      release: config.release,
      sendDefaultPii: false,
      ignoreErrors: IGNORE_ERRORS,
      integrations: (defaults) => defaults.filter(({ name }) => !UNWANTED.includes(name)),
      initialScope: { tags: { app: config.app } },
    });
    window.evoReport = (error) => window.Sentry.captureException(error);
    waiting.filter(Boolean).forEach(window.evoReport);
  };

  const script = document.createElement("script");
  script.src = "https://browser.sentry-cdn.com/10.57.0/bundle.min.js";
  script.integrity = "sha384-DrN6siLNRQWFz/zCPN8nLWIk7qRtquxHYIOsj2QHKfBaDvLI7pDeY4DCsoZp+/ey";
  script.crossOrigin = "anonymous";
  script.onload = start;
  document.head.appendChild(script);
})();
