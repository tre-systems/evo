// Keeps the screen awake while the viewer asks for it. Browsers drop the lock when the page hides.

export class WakeLock {
  constructor() {
    this.toggle = document.getElementById("keep-awake");
    this.lock = null;
    const row = document.getElementById("wake-row");
    if (!("wakeLock" in navigator) || !row || !this.toggle) return;
    row.hidden = false;
    this.toggle.addEventListener("change", () => (this.toggle.checked ? this.acquire() : this.release()));
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden && this.toggle.checked && !this.lock) this.acquire();
    });
  }

  async acquire() {
    try {
      const lock = await navigator.wakeLock.request("screen");
      this.lock = lock;
      lock.addEventListener("release", () => {
        if (this.lock === lock) this.lock = null;
        if (!document.hidden) this.toggle.checked = false;
      });
    } catch {
      this.lock = null;
      this.toggle.checked = false;
    }
  }

  async release() {
    await this.lock?.release().catch(() => {});
    this.lock = null;
  }
}
