// What the documentation pages add: the reading theme, copy buttons on code, the table of contents that follows the page,
// the list of guides that folds on a small window, and a search over the guides. The pages read without any of it.
(function () {
  "use strict";
  var $ = function (sel, from) { return (from || document).querySelector(sel); };
  var $$ = function (sel, from) { return Array.prototype.slice.call((from || document).querySelectorAll(sel)); };
  var root = document.documentElement;

  // ── The reading theme: dark by default, a light page when asked, and remembered ──
  var themeBtn = $("#theme");
  if (themeBtn) {
    themeBtn.hidden = false;
    var label = $("span", themeBtn);
    var paint = function () {
      var light = root.dataset.theme === "light";
      themeBtn.setAttribute("aria-pressed", light ? "true" : "false");
      label.textContent = light ? themeBtn.getAttribute("data-dark") : themeBtn.getAttribute("data-light");
      themeBtn.setAttribute("aria-label", label.textContent);
    };
    themeBtn.addEventListener("click", function () {
      var next = root.dataset.theme === "light" ? "dark" : "light";
      root.dataset.theme = next;
      try { localStorage.setItem("ranzip-theme", next); } catch (e) { /* the page still changes, it is only not remembered */ }
      paint();
    });
    paint();
  }

  // ── Copy buttons on code blocks ──
  var page = $("main.doc");
  if (navigator.clipboard && page) {
    var words = { copy: page.getAttribute("data-copy"), copied: page.getAttribute("data-copied"), label: page.getAttribute("data-copy-label") };
    $$("pre.code").forEach(function (pre) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "copy";
      b.textContent = words.copy;
      b.setAttribute("aria-label", words.label);
      b.addEventListener("click", function () {
        navigator.clipboard.writeText($("code", pre).textContent).then(function () {
          b.textContent = words.copied;
          setTimeout(function () { b.textContent = words.copy; }, 1600);
        });
      });
      pre.appendChild(b);
    });
  }

  // ── The list of guides: closed on a small window, open on a large one ──
  var wrap = $(".side-wrap");
  if (wrap) {
    var small = window.matchMedia("(max-width: 960px)");
    var fold = function () { wrap.open = !small.matches; };
    fold();
    small.addEventListener("change", fold);
    var here = $("[aria-current=page]", wrap);
    // Only the list moves, never the page: the reader is at the top of the guide.
    if (here && !small.matches) wrap.scrollTop = Math.max(0, here.offsetTop - wrap.clientHeight / 2);
  }

  // ── The table of contents follows the heading that is in view ──
  var links = $$(".toc a");
  if (links.length && "IntersectionObserver" in window) {
    var byId = {};
    links.forEach(function (a) { byId[decodeURIComponent(a.getAttribute("href").slice(1))] = a; });
    var heads = $$(".doc h2[id], .doc h3[id]").filter(function (h) { return byId[h.id]; });
    var markHere = function (id) {
      links.forEach(function (a) { if (a === byId[id]) a.setAttribute("aria-current", "location"); else a.removeAttribute("aria-current"); });
    };
    var spy = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { if (e.isIntersecting) markHere(e.target.id); });
    }, { rootMargin: "-80px 0px -70% 0px" });
    heads.forEach(function (h) { spy.observe(h); });
  }

  // ── Search ──
  var open = $("#open-search");
  var dlg = $("#search");
  if (!open || !dlg || typeof dlg.showModal !== "function") return;
  open.hidden = false;
  var input = $("#q");
  var list = $("#results");
  var status = $("#search-status");
  var index = null;
  var loading = null;
  var chosen = -1;
  var shown = [];
  var attr = function (n) { return dlg.getAttribute("data-" + n); };

  function load() {
    if (index) return Promise.resolve(index);
    if (!loading) {
      status.textContent = attr("loading");
      loading = fetch(open.getAttribute("data-index"))
        .then(function (r) { if (!r.ok) throw new Error(String(r.status)); return r.json(); })
        .then(function (data) { index = data; status.textContent = attr("hint"); return data; })
        .catch(function () { loading = null; status.textContent = attr("failed"); return []; });
    }
    return loading;
  }

  // Words of the question must all be found, in the title, the heading or the text; the title and the heading weigh more.
  function find(query) {
    var words = query.toLowerCase().split(/\s+/).filter(Boolean);
    var out = [];
    if (!words.length) return { words: words, items: out };
    index.forEach(function (e) {
      var t = e.t.toLowerCase(), h = e.h.toLowerCase(), x = e.x.toLowerCase();
      var score = 0;
      for (var i = 0; i < words.length; i++) {
        var w = words[i];
        var s = (t.indexOf(w) >= 0 ? 6 : 0) + (h.indexOf(w) >= 0 ? 4 : 0) + (x.indexOf(w) >= 0 ? 1 : 0);
        if (!s) return;
        score += s;
      }
      if (h && t.indexOf(words[0]) === 0) score += 1;
      out.push({ e: e, score: score });
    });
    out.sort(function (a, b) { return b.score - a.score; });
    return { words: words, items: out.slice(0, 8) };
  }

  function mark(text, words) {
    var frag = document.createDocumentFragment();
    var re = new RegExp("(" + words.map(function (w) { return w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"); }).join("|") + ")", "ig");
    text.split(re).forEach(function (part, i) {
      if (i % 2) { var m = document.createElement("mark"); m.textContent = part; frag.appendChild(m); }
      else if (part) frag.appendChild(document.createTextNode(part));
    });
    return frag;
  }

  function pick(i) {
    chosen = i;
    $$("li", list).forEach(function (li, n) { li.setAttribute("aria-selected", n === i ? "true" : "false"); });
    var li = $$("li", list)[i];
    if (li) li.scrollIntoView({ block: "nearest" });
  }

  function show() {
    var q = input.value.trim();
    list.textContent = "";
    shown = [];
    chosen = -1;
    if (!q) { status.textContent = attr("hint"); return; }
    if (!index) return;
    var r = find(q);
    if (!r.items.length) { status.textContent = attr("none"); return; }
    status.textContent = "";
    var base = open.getAttribute("data-index").replace(/search\.json$/, "");
    r.items.forEach(function (it, n) {
      var li = document.createElement("li");
      li.setAttribute("role", "option");
      var a = document.createElement("a");
      a.href = base + it.e.p + "/" + (it.e.a ? "#" + it.e.a : "");
      var title = document.createElement("strong");
      title.appendChild(mark(it.e.t + (it.e.h ? " › " + it.e.h : ""), r.words));
      var snippet = document.createElement("span");
      snippet.appendChild(mark(it.e.x, r.words));
      a.appendChild(title);
      a.appendChild(snippet);
      li.appendChild(a);
      li.addEventListener("mousemove", function () { pick(n); });
      list.appendChild(li);
      shown.push(a);
    });
    pick(0);
  }

  function openSearch() {
    if (!dlg.open) dlg.showModal();
    input.focus();
    input.select();
    load().then(show);
  }
  open.addEventListener("click", openSearch);
  document.addEventListener("keydown", function (e) {
    var typing = /^(input|textarea|select)$/i.test(e.target.tagName) || e.target.isContentEditable;
    if ((e.key === "/" && !typing && !e.metaKey && !e.ctrlKey) || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k")) { e.preventDefault(); openSearch(); }
  });
  input.addEventListener("input", show);
  input.addEventListener("keydown", function (e) {
    if (e.key === "ArrowDown") { e.preventDefault(); if (shown.length) pick((chosen + 1) % shown.length); }
    else if (e.key === "ArrowUp") { e.preventDefault(); if (shown.length) pick((chosen + shown.length - 1) % shown.length); }
    else if (e.key === "Enter" && shown[chosen]) { e.preventDefault(); window.location.href = shown[chosen].href; }
  });
  dlg.addEventListener("click", function (e) { if (e.target === dlg) dlg.close(); });
  list.addEventListener("click", function () { dlg.close(); });
}());
