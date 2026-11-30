// Helpers evaluated inside the page. Everything returned is treated as untrusted text.
(() => {
  const SELECTOR =
    'a[href],button,input:not([type=hidden]),textarea,select,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[contenteditable=""],[contenteditable=true],[onclick]';

  const clean = (s) => String(s || "").replace(/\s+/g, " ").trim().slice(0, 90);

  const label = (el) => {
    const secret = el.type === "password";
    return clean(
      el.getAttribute("aria-label") ||
        (el.labels && el.labels[0] && el.labels[0].innerText) ||
        el.innerText ||
        (!secret && el.value) ||
        el.getAttribute("placeholder") ||
        el.getAttribute("title") ||
        el.getAttribute("alt") ||
        el.getAttribute("name") ||
        (el.querySelector("img[alt]") && el.querySelector("img[alt]").alt),
    );
  };

  const find = (id) => document.querySelector('[data-opcoda-id="' + Number(id) + '"]');

  return {
    snapshot(offset, length) {
      document.querySelectorAll("[data-opcoda-id]").forEach((e) => e.removeAttribute("data-opcoda-id"));
      const elements = [];
      for (const el of document.querySelectorAll(SELECTOR)) {
        const box = el.getBoundingClientRect();
        const style = getComputedStyle(el);
        if (box.width < 2 || box.height < 2 || style.visibility === "hidden" || style.display === "none") continue;
        // Offer what is on screen and a little beyond it.
        if (box.bottom < -50 || box.top > innerHeight * 2) continue;
        const id = elements.length + 1;
        el.setAttribute("data-opcoda-id", id);
        elements.push({
          id,
          tag: el.tagName.toLowerCase(),
          kind: el.getAttribute("role") || el.type || "",
          label: label(el),
          href: el.href ? String(el.href).slice(0, 140) : "",
        });
        if (id >= 90) break;
      }
      const text = (document.body ? document.body.innerText : "").replace(/\n\s*\n\s*\n+/g, "\n\n");
      return {
        url: location.href,
        title: document.title,
        text: text.slice(offset, offset + length),
        textLength: text.length,
        elements,
        scrollY: Math.round(scrollY),
        pageHeight: document.documentElement.scrollHeight,
        viewHeight: innerHeight,
      };
    },

    // What an element is and where using it leads, for the approval prompt.
    describe(id) {
      const el = find(id);
      if (!el) return null;
      const link = el.closest("a[href]");
      const form = el.form || el.closest("form");
      const leads = link ? link.href : form ? form.action : "";
      return { tag: el.tagName.toLowerCase(), label: label(el), href: String(leads || "").slice(0, 300) };
    },

    // Prepare an element for a click and report where it is.
    target(id) {
      const el = find(id);
      if (!el) return null;
      // Keep navigation in this tab.
      const link = el.closest("a[target],form[target]");
      if (link) link.target = "_self";
      el.scrollIntoView({ block: "center", inline: "center" });
      const box = el.getBoundingClientRect();
      return { x: box.left + box.width / 2, y: box.top + box.height / 2, label: label(el), tag: el.tagName.toLowerCase() };
    },

    // Focus a field and select its content so typing replaces it.
    focus(id, text) {
      const el = find(id);
      if (!el) return { error: "missing" };
      if (el.type === "password") return { error: "password" };
      if (el.type === "file") return { error: "file" };
      el.scrollIntoView({ block: "center" });
      if (el.tagName === "SELECT") {
        const wanted = text.trim().toLowerCase();
        const option = [...el.options].find((o) => o.text.trim().toLowerCase() === wanted || o.value.toLowerCase() === wanted);
        if (!option) return { error: "option", options: [...el.options].map((o) => o.text.trim()).slice(0, 40) };
        el.value = option.value;
        el.dispatchEvent(new Event("input", { bubbles: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
        return { done: true };
      }
      el.focus();
      if (typeof el.select === "function") el.select();
      else if (el.isContentEditable) getSelection().selectAllChildren(el);
      else return { error: "not-editable" };
      return {};
    },
  };
})()
