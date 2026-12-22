// Keyboard behavior for the Lab's tabs and the dock's toolbar, for browsers without `focusgroup`.

// Roving-tabindex keyboard fallback when native `focusgroup` is unavailable.
export function setupToolbarKeys(bar) {
  if (!bar || "focusGroup" in HTMLElement.prototype) return;
  const items = [...bar.querySelectorAll("button")];
  if (items.length === 0) return;
  items.forEach((b, i) => {
    b.tabIndex = i === 0 ? 0 : -1;
  });
  bar.addEventListener("focusin", ({ target }) => {
    if (items.includes(target)) {
      items.forEach((b) => {
        b.tabIndex = b === target ? 0 : -1;
      });
    }
  });
  bar.addEventListener("keydown", (e) => {
    const idx = items.indexOf(document.activeElement);
    if (idx < 0) return;
    let next = -1;
    if (e.key === "ArrowRight") next = (idx + 1) % items.length;
    else if (e.key === "ArrowLeft") next = (idx - 1 + items.length) % items.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    if (next >= 0) {
      e.preventDefault();
      items[next].focus();
    }
  });
}

/** Show one Lab panel at a time, and open the right one when the page is searched. */
export function setupLabTabs() {
  const tablist = document.querySelector(".lab-tabs");
  if (!tablist) return;
  const tabs = [...tablist.querySelectorAll('[role="tab"]')];
  const panels = [...document.querySelectorAll('#controls-body [role="tabpanel"]')];

  const activate = (tab, { moveFocus = false } = {}) => {
    const target = tab.dataset.tab;
    for (const t of tabs) {
      const sel = t === tab;
      t.setAttribute("aria-selected", String(sel));
      t.toggleAttribute("focusgroupstart", sel);
      if (!("focusGroup" in HTMLElement.prototype)) {
        t.tabIndex = sel ? 0 : -1;
      }
    }
    for (const p of panels) {
      const match = p.dataset.panel === target;
      if (match) {
        p.hidden = false;
      } else {
        p.hidden = "until-found";
      }
    }
    if (moveFocus) tab.focus();
  };

  for (const t of tabs) {
    t.addEventListener("click", () => activate(t));
  }

  for (const p of panels) {
    p.addEventListener("beforematch", () => {
      const matchTab = tabs.find((t) => t.dataset.tab === p.dataset.panel);
      if (matchTab) activate(matchTab);
    });
  }

  // Keyboard arrow navigation when native focusgroup isn't present (selection follows focus)
  if (!("focusGroup" in HTMLElement.prototype)) {
    tabs.forEach((t, i) => {
      t.tabIndex = i === 0 ? 0 : -1;
    });
    tablist.addEventListener("keydown", (e) => {
      const idx = tabs.indexOf(document.activeElement);
      if (idx < 0) return;
      let next = -1;
      if (e.key === "ArrowRight") next = (idx + 1) % tabs.length;
      else if (e.key === "ArrowLeft") next = (idx - 1 + tabs.length) % tabs.length;
      else if (e.key === "Home") next = 0;
      else if (e.key === "End") next = tabs.length - 1;
      if (next >= 0) {
        e.preventDefault();
        activate(tabs[next], { moveFocus: true });
      }
    });
  }
}
