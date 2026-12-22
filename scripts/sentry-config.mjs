// The settings `web/js/sentry.js` reads. Without a SENTRY_DSN, error reporting stays off.

export function sentryConfig(env, release) {
  const config = {
    app: "evo",
    dsn: env.SENTRY_DSN || "",
    environment: env.SENTRY_ENVIRONMENT || "production",
    release: env.SENTRY_RELEASE || env.GITHUB_SHA || release,
  };
  return `window.TRE_STATIC_SENTRY_CONFIG = ${JSON.stringify(config, null, 2)};\n`;
}
