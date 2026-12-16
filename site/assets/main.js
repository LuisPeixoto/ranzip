// Small enhancements. The page reads and works without any of this: it only adds the tabs of the installers, the
// scroll of the journey, the small movement of the hero, the reveal of each block and the approval demo.
(function () {
  "use strict";
  var root = document.documentElement;
  var reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var $ = function (sel, from) { return (from || document).querySelector(sel); };
  var $$ = function (sel, from) { return Array.prototype.slice.call((from || document).querySelectorAll(sel)); };
  root.classList.add("enhanced");

  // ── Reveal each block once, when it comes into view ──
  if ("IntersectionObserver" in window && !reduced) {
    root.classList.add("reveal-on");
    var seen = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { e.target.classList.add("in"); seen.unobserve(e.target); }
      });
    }, { rootMargin: "0px 0px -8% 0px" });
    $$(".reveal").forEach(function (el) { seen.observe(el); });
  }

  // ── The journey: the picture follows the step that is in the middle of the window ──
  var steps = $$(".step");
  var pics = $$(".stage-frame img");
  var counter = $("#stage-n");
  function show(n) {
    steps.forEach(function (s) { s.classList.toggle("on", Number(s.getAttribute("data-step")) === n); });
    pics.forEach(function (p) { p.classList.toggle("on", Number(p.getAttribute("data-step")) === n); });
    if (counter) counter.textContent = (n < 10 ? "0" : "") + n;
  }
  if (steps.length && "IntersectionObserver" in window) {
    show(1);
    var mid = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { if (e.isIntersecting) show(Number(e.target.getAttribute("data-step"))); });
    }, { rootMargin: "-42% 0px -42% 0px" });
    steps.forEach(function (s) { mid.observe(s); });
  }

  // ── The hero: a slow glow, and a light movement of the flame with the pointer ──
  var hero = $(".hero");
  if (hero && !reduced && window.matchMedia("(pointer: fine)").matches) {
    var tx = 0, ty = 0, cx = 0, cy = 0, frame = 0;
    var follow = function () {
      cx += (tx - cx) * 0.06;
      cy += (ty - cy) * 0.06;
      hero.style.setProperty("--px", cx.toFixed(3));
      hero.style.setProperty("--py", cy.toFixed(3));
      frame = Math.abs(tx - cx) + Math.abs(ty - cy) > 0.002 ? requestAnimationFrame(follow) : 0;
    };
    hero.addEventListener("pointermove", function (e) {
      var r = hero.getBoundingClientRect();
      tx = ((e.clientX - r.left) / r.width) * 2 - 1;
      ty = ((e.clientY - r.top) / Math.min(r.height, window.innerHeight)) * 2 - 1;
      if (!frame) frame = requestAnimationFrame(follow);
    }, { passive: true });
    hero.addEventListener("pointerleave", function () { tx = 0; ty = 0; if (!frame) frame = requestAnimationFrame(follow); });
  }

  // ── Installers: one system at a time, the one the visitor uses first ──
  var panels = $$(".os");
  function system() {
    var nav = navigator;
    var p = (nav.userAgentData && nav.userAgentData.platform) || nav.platform || "";
    var ua = nav.userAgent || "";
    if (/iphone|ipad|android/i.test(ua) || (/mac/i.test(p) && nav.maxTouchPoints > 1)) return null;
    if (/mac/i.test(p)) return "mac";
    if (/win/i.test(p)) return "win";
    if (/linux|x11|cros/i.test(p + " " + ua)) return "linux";
    return null;
  }
  var mine = system();
  var names = { mac: "macOS", win: "Windows", linux: "Linux" };
  var pickSystem = null;
  if (panels.length) {
    var tabs = document.createElement("div");
    tabs.className = "tabs";
    tabs.setAttribute("role", "tablist");
    pickSystem = function (id, focus) {
      panels.forEach(function (p) { p.classList.toggle("on", p.getAttribute("data-os") === id); });
      $$("button", tabs).forEach(function (b) {
        var on = b.getAttribute("data-os") === id;
        b.setAttribute("aria-selected", on ? "true" : "false");
        b.tabIndex = on ? 0 : -1;
        if (on && focus) b.focus();
      });
    };
    panels.forEach(function (p) {
      var id = p.getAttribute("data-os");
      var b = document.createElement("button");
      b.type = "button";
      b.setAttribute("role", "tab");
      b.setAttribute("data-os", id);
      b.setAttribute("aria-controls", p.id);
      b.textContent = names[id];
      b.addEventListener("click", function () { pickSystem(id); });
      tabs.appendChild(b);
      p.setAttribute("role", "tabpanel");
    });
    tabs.addEventListener("keydown", function (e) {
      var ids = panels.map(function (p) { return p.getAttribute("data-os"); });
      var at = ids.indexOf($("button[aria-selected=true]", tabs).getAttribute("data-os"));
      if (e.key === "ArrowRight") pickSystem(ids[(at + 1) % ids.length], true);
      else if (e.key === "ArrowLeft") pickSystem(ids[(at + ids.length - 1) % ids.length], true);
      else return;
      e.preventDefault();
    });
    panels[0].parentNode.parentNode.insertBefore(tabs, panels[0].parentNode);
    pickSystem(mine || "mac");
  }
  var download = $("#download");
  if (download && mine) download.textContent = download.getAttribute("data-for") + " " + names[mine];
  if (download && pickSystem) download.addEventListener("click", function () { if (mine) pickSystem(mine); });

  // ── The language menu closes when you click elsewhere or press Escape ──
  var lang = $(".lang");
  if (lang) {
    document.addEventListener("click", function (e) { if (!lang.contains(e.target)) lang.open = false; });
    lang.addEventListener("keydown", function (e) { if (e.key === "Escape") { lang.open = false; $("summary", lang).focus(); } });
  }

  // ── The approval demo ──
  var demo = $("#demo");
  if (!demo) return;
  var input = $("#demo-value");
  var fpEl = $("#demo-fp");
  var log = $("#demo-log");
  var yes = $("#demo-approve");
  var no = $("#demo-refuse");
  var again = $("#demo-again");
  var text = function (name) { return demo.getAttribute("data-" + name) || ""; };

  // The fingerprint of a call: SHA-256 of the tool, a newline and the arguments, the same text that site/lib/demo.mjs hashes.
  function fingerprintOf(value) {
    var call = "notes.put\n" + JSON.stringify({ key: "release-note", value: value });
    var bytes = new TextEncoder().encode(call);
    if (window.crypto && crypto.subtle) {
      return crypto.subtle.digest("SHA-256", bytes).then(function (d) {
        return Array.prototype.map.call(new Uint8Array(d), function (b) { return (b < 16 ? "0" : "") + b.toString(16); }).join("").slice(0, 12);
      });
    }
    // A browser without SubtleCrypto (an insecure page): a short checksum, so the demo still shows that the call changed.
    var h = 2166136261;
    for (var i = 0; i < bytes.length; i++) { h ^= bytes[i]; h = Math.imul(h, 16777619); }
    return Promise.resolve(("00000000" + (h >>> 0).toString(16)).slice(-8) + "0000");
  }

  var current = demo.getAttribute("data-fp");
  var approved = null;
  var token = 0;
  var lines = 0;

  function add(kind, message) {
    if (!lines) log.textContent = "";
    var li = document.createElement("li");
    li.className = kind;
    li.textContent = message;
    log.appendChild(li);
    lines++;
    while (log.children.length > 7) log.firstChild.remove();
  }
  function sync() {
    yes.disabled = approved === current;
    again.hidden = approved !== current;
  }
  function fill(template, values) {
    return template.replace(/\{(\w+)\}/g, function (m, k) { return values[k] === undefined ? m : values[k]; });
  }

  yes.disabled = false;
  no.disabled = false;
  yes.addEventListener("click", function () {
    approved = current;
    add("yes", fill(text("approved"), { fp: current }));
    add("yes", text("ran"));
    sync();
  });
  no.addEventListener("click", function () { add("no", text("refused")); });
  again.addEventListener("click", function () {
    add("no", text("reused"));
    approved = null;
    sync();
  });
  input.addEventListener("input", function () {
    var seq = ++token;
    fingerprintOf(input.value).then(function (fp) {
      if (seq !== token || fp === current) return;
      var before = current;
      current = fp;
      fpEl.textContent = fp + "…";
      fpEl.classList.remove("flash");
      void fpEl.offsetWidth;
      fpEl.classList.add("flash");
      if (approved && approved !== current) {
        add("ask", fill(text("changed"), { old: before, new: current }));
        approved = null;
      }
      sync();
    });
  });
}());
