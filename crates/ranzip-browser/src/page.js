(() => {
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none';
  };
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  for (const old of document.querySelectorAll('[data-rz-ref]')) old.removeAttribute('data-rz-ref');
  const selector =
    'a[href],button,input:not([type=hidden]),select,textarea,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=switch],[role=option],[onclick]';
  const labelOf = (el) => {
    const aria = el.getAttribute('aria-label');
    if (aria) return clean(aria);
    if (el.labels && el.labels.length) return clean([...el.labels].map((l) => l.innerText).join(' '));
    const by = el.getAttribute('aria-labelledby');
    if (by) {
      const text = clean(by.split(/\s+/).map((id) => (document.getElementById(id) || {}).innerText || '').join(' '));
      if (text) return text;
    }
    return clean(el.innerText) || clean(el.getAttribute('placeholder')) || clean(el.getAttribute('title')) || clean(el.getAttribute('alt')) || clean(el.value) || clean(el.name);
  };
  const kindOf = (el) => {
    const tag = el.tagName.toLowerCase();
    if (tag === 'input') return el.type || 'text';
    if (tag === 'a') return 'link';
    return el.getAttribute('role') || tag;
  };
  const found = [...document.querySelectorAll(selector)].filter(visible).slice(0, 150);
  const controls = found.map((el, i) => {
    el.setAttribute('data-rz-ref', String(i + 1));
    const c = { ref: i + 1, kind: kindOf(el), label: labelOf(el).slice(0, 120) };
    if (el.tagName === 'A') c.href = (el.getAttribute('href') || '').slice(0, 200);
    if (el.placeholder) c.placeholder = clean(el.placeholder).slice(0, 80);
    if (el.disabled) c.disabled = true;
    if (el.checked) c.checked = true;
    if ('value' in el && el.type !== 'password' && ['text', 'search', 'email', 'number', 'tel', 'url', 'textarea', 'select-one'].includes(el.type || 'text')) {
      const v = clean(String(el.value)).slice(0, 80);
      if (v) c.value = v;
    }
    return c;
  });
  const headings = [...document.querySelectorAll('h1,h2,h3,h4')].filter(visible).map((h) => clean(h.innerText).slice(0, 120)).filter(Boolean).slice(0, 60);
  const body = document.body ? document.body.innerText : '';
  return {
    title: document.title,
    path: location.pathname + location.search + location.hash,
    text: body.slice(0, 8192),
    text_cut: body.length > 8192,
    headings,
    controls,
    more_controls: document.querySelectorAll(selector).length > found.length,
  };
})()
