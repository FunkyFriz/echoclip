// Draws a Settings page in the homepage's app preview, from the rows in preview-settings.js, at the sizes of the app's own
// settings.slint (RowView). Switches, choices, lists and sliders work, and rows are dimmed by the switch they depend on, like
// in Echo. Nothing is saved. Loaded with the rows when Settings is opened.
window.ECHO_ROWS = ({ page, tx, esc, svg, toast, menu }) => {
  const t = (s) => esc(tx(s)), attr = (v) => esc(JSON.stringify(v)).replace(/"/g, "&quot;");
  const DOWN = svg('<path d="M6 9l6 6 6-6"/>'), TICK = svg('<path d="M5 12.5l4.5 4.5L19 7.5"/>');
  const PLUS = svg('<path d="M12 5v14M5 12h14"/>'), X = svg('<path d="M6 6l12 12 M18 6L6 18"/>');
  const PAL = ["rgb(var(--accent-rgb))", "#3ddc97", "#4fb8f0", "#f0a93a", "#e0609e", "#8a96a8", "#f07a1a", "#6a6ff0"];
  const ICONS = { "Counter-Strike 2": "cs", "Genshin Impact": "gi", Minecraft: "mc", "Overwatch 2": "ow", "Star Wars Battlefront II": "sw" };
  const PLAY = svg('<path d="M7 5l12 7-12 7z"/>'), FOLDER = svg('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>');
  const btn = (s, cls = "", pre = "") => `<span class="pbtn${cls}" data-b="1">${pre}${t(s)}</span>`;
  const sw = (on, faint) => `<span class="ec-sw${on ? " on" : ""}${faint ? " faint" : ""}"></span>`;
  const sel = ([list, i], cls = "") => `<span class="psel${cls}" data-o="${attr(list)}" data-i="${i}"><u>${t(list[i])}</u>${DOWN}</span>`;
  const seg = ([list, i, lines, pages]) => `<span class="pseg"${lines ? ` data-l="${attr(lines)}"` : ""}${pages ? ` data-p="${attr(pages)}"` : ""}>${list.map((x, n) => `<i${n === i ? ' class="on"' : ""}>${t(x)}</i>`).join("")}</span>`;
  // v = where the knob is (0..100), lo..hi = its own unit; round = the plain line of a slider that isn't a volume
  const slider = (v, text, lo, hi, unit, round) => `<span class="ec-sl${round ? " rnd" : ""}" style="--v:${v / 100}" data-lo="${lo}" data-hi="${hi}" data-u="${esc(unit)}"><b></b></span><em class="pnum">${esc(text)}</em>`;
  const tick = (name, on) => `<span class="pchk${on ? " on" : ""}"><i>${TICK}</i>${t(name)}</span>`;
  const fields = (v) => `<span class="pfs">${v.map((x) => Array.isArray(x) ? `<span><small>${t(x[1])}</small><span class="pf">${esc(x[0])}</span></span>` : `<span class="pf">${esc(x)}</span>`).join("")}</span>`;
  // a key: its keys, or a word to set one; the × in front of it shows under the mouse
  const keys = (list, word = "Set key") => `${list.length ? `<i class="px" data-k="hotkey">${X}</i>` : ""}<span class="pkeys${list.length ? "" : " no"}" data-k="hotkey">${list.length ? list.map((k) => `<kbd>${esc(k)}</kbd>`).join("") : PLUS + t(word)}</span>`;
  // the page's language in its own words, like the app's Language row: "Deutsch"
  const ownLang = () => { try { const c = document.documentElement.lang || "en", w = new Intl.DisplayNames([c], { type: "language" }).of(c); return w[0].toUpperCase() + w.slice(1); } catch { return "English"; } };
  const own = (on) => FOLDER + t(on ? "Own folder" : "Main folder");
  const DC = svg('<path d="M20.3 4.4a19.8 19.8 0 0 0-4.9-1.5l-.6 1.2a18.3 18.3 0 0 0-5.5 0l-.7-1.2a19.7 19.7 0 0 0-4.9 1.5C.5 9 -.3 13.6.1 18.1a19.9 19.9 0 0 0 6 3l1.3-2-1.9-.9.4-.3a14.2 14.2 0 0 0 12.1 0l.4.3-1.9.9 1.2 2a19.8 19.8 0 0 0 6-3c.5-5.2-.8-9.7-3.4-13.7zM8 15.3c-1.2 0-2.2-1.1-2.2-2.4s1-2.4 2.2-2.4 2.2 1.1 2.2 2.4-1 2.4-2.2 2.4zm8 0c-1.2 0-2.2-1.1-2.2-2.4s1-2.4 2.2-2.4 2.2 1.1 2.2 2.4-1 2.4-2.2 2.4z"/>');
  // what stands at the right of a row (seg: under its name)
  const END = {
    sw: (v) => sw(v), sel: (v) => sel(v), seg, num: fields,
    sl: (v) => Array.isArray(v) ? slider(v[0], v[1], v[2], v[3], " " + v[4], true) : slider(v, v + "%", 0, 100, "%"),
    vol: ([v, max, on, faint]) => slider(v / max * 100, v + "%", 0, max, "%") + sw(on, faint),
    btn: (v) => Array.isArray(v) ? btn(v[0], " dc", DC) + btn(v[1]) : btn(v, " one"),
    btns: (v) => `<span class="pbs">${v.map((x) => btn(x)).join("")}</span>`,
    val: ([v, b]) => `<span class="pval">${v === "English" ? esc(ownLang()) : t(v)}</span>${b ? btn(b) : ""}`,
    swbtn: ([on, bs]) => bs.map((b) => btn(b)).join("") + sw(on),
    selbtn: ([l, i, b]) => sel([l, i]) + btn(b), selsw: ([l, i, on]) => sel([l, i]) + sw(on),
    selchk: ([l, i, name, on]) => sel([l, i]) + tick(name, on),
    sel2: (v) => v.map((x) => sel(x)).join(""),
    hk: ([list, len, i, word]) => keys(list, word) + (len ? sel([len, i], " short") : ""), hksw: ([list, on]) => keys(list) + sw(on),
    snd: ([l, i, on]) => sel([l, i]) + `<i class="pplay" data-b="1">${PLAY}</i>` + sw(on),
  };
  // rows that use the whole width
  const WIDE = {
    banner: ([, big, gpu, nums]) => `<div class="phero"><div><b>${t(big)}</b><small><i></i>${t(gpu)}</small></div>${nums.map(([n, what]) => `<span><strong>${t(n)}</strong><small>${t(what)}</small></span>`).join("")}</div>`,
    presets: ([, list, on]) => `<div class="prow pwide"><span class="ppre">${list.map(([n, what], i) => `<i${i === on ? ' class="on"' : ""}><b>${t(n)}</b><small>${t(what)}</small></i>`).join("")}</span></div>`,
    themes: ([, list, on]) => `<div class="prow pwide"><div class="pthm">${list.map(([n, ac, bg], i) => `<i class="${i === on ? "on" : ""}${parseInt(bg.slice(1, 3), 16) > 128 ? " lt" : ""}" style="--ac:${ac};--bg:${bg}"><u><s></s><span></span><span></span></u>${t(n)}</i>`).join("")}</div></div>`,
    usage: ([, list]) => `<div class="prow pwide puse"><span class="pubar">${list.map(([, , part], i) => `<i style="width:${part * 100}%;background:${PAL[i % 8]}"></i>`).join("")}</span><div>${list.map(([n, size], i) => `<span><i style="background:${PAL[i % 8]}"></i>${esc(n)}<b>${esc(size)}</b></span>`).join("")}</div></div>`,
    game: ([, n, [rec, dir]]) => `<div class="prow pgame"><img src="/img/app/game-${ICONS[n]}.webp" alt="" width="26" height="26"><b>${esc(n)}</b><i class="px" data-b="1">${X}</i><span class="pown${dir ? " on" : ""}">${own(dir)}</span>${sw(rec)}</div>`,
    path: ([, n, sub, [dir, a, b]]) => `<div class="prow ppath"><div><b>${t(n)}</b><span class="pf">${esc(dir)}</span>${btn(a)}${btn(b)}</div><small>${t(sub)}</small></div>`,
    info: ([, s]) => `<div class="prow pinfo"><small>${t(s)}</small></div>`,
    para: ([, s]) => `<div class="prow pinfo para"><small>${t(s)}</small></div>`,
  };
  const row = (r) => {
    if (WIDE[r[0]]) return WIDE[r[0]](r);
    const [kind, name, sub, value, off] = r;
    return `<div class="prow${kind === "seg" ? " pcol" : ""}" data-n="${attr(name)}"${off ? ` data-off="${attr(off)}"` : ""}><div class="pl"><b>${t(name)}</b>${sub ? `<small>${t(sub)}</small>` : ""}</div>${END[kind](value)}</div>`;
  };
  // a row stays dimmed, or isn't there, while the switch or the list it needs is off ("!Name" = while it's on, "Name:2" = the second one)
  const isOn = (x) => {
    const s = x.querySelector(".ec-sw"), o = x.querySelector(".psel");
    return s ? s.classList.contains("on") : !o || !/^(Off|Nothing)/.test(JSON.parse(o.dataset.o)[o.dataset.i]);
  };
  const dim = () => {
    const rows = [...page.querySelectorAll(".prow[data-n]")], name = (x) => JSON.parse(x.dataset.n);
    rows.forEach((x) => {
      if (!x.dataset.off) return;
      const [why, of, gone] = JSON.parse(x.dataset.off), not = of[0] === "!", [who, nr = 1] = of.replace("!", "").split(":");
      const by = rows.filter((y) => name(y) === who)[nr - 1], off = !!by && isOn(by) === not;
      x.hidden = off && !!gone; x.classList.toggle("off", off); x.title = off && why ? tx(why) : "";
    });
    page.querySelectorAll(".pgrp").forEach((g) => { g.hidden = ![...g.querySelectorAll(".prow")].some((x) => !x.hidden); });
  };
  const open = (id) => {
    const [head, sub, rows, note] = window.ECHO_SET[id];
    let html = "", group = false;
    for (const r of rows) {
      const title = r.length === 1 ? r[0] : r[0] === "box" ? r[1] : null;
      if (title === null) { html += row(r); continue; }
      html += `${group ? "</div>" : ""}<div class="pgrp">${title ? `<p class="${title === "Echo Cloud" ? "ac" : ""}">${t(title)}${r[3] ? `<b>${esc(r[2])}</b>` : r[2] ? btn(r[2], " sm xs") : ""}</p>` : ""}`; group = true;
    }
    page.innerHTML = `<h3>${t(head)}</h3><p class="psub${sub ? "" : " none"}">${sub ? t(sub) : ""}</p>${html}${group ? "</div>" : ""}${note ? `<p class="pnote">${t(note)}</p>` : ""}`;
    page.scrollTop = 0; dim();
  };
  page.addEventListener("pointerdown", (e) => {
    const s = e.target.closest(".ec-sl"); if (!s || s.closest(".off")) return;
    const { lo, hi, u } = s.dataset;
    const set = (x) => { const r = s.getBoundingClientRect(), n = Math.max(0, Math.min(1, (x - r.left) / r.width)); s.style.setProperty("--v", n); s.nextElementSibling.textContent = Math.round(+lo + n * (hi - lo)) + u; };
    set(e.clientX); s.setPointerCapture(e.pointerId); e.preventDefault();
    s.onpointermove = (m) => set(m.clientX); s.onpointerup = s.onpointercancel = () => { s.onpointermove = null; };
  });
  // a click on a part of a page; false = nothing of this page was meant
  const click = (at) => {
    const r = at.closest(".prow"), i = at.closest(".pseg i, .ppre i, .pthm > i"), o = at.closest(".psel"), c = at.closest(".pchk"), s = at.closest(".ec-sw"), f = at.closest(".pown");
    if (r && r.classList.contains("off")) return true;
    if (i) {
      const all = [...i.parentNode.children], n = all.indexOf(i), { l, p } = i.parentNode.dataset;
      if (p) { open(JSON.parse(p)[n]); return true; }
      all.forEach((x) => x.classList.toggle("on", x === i));
      if (l) r.querySelector(".pl small").textContent = tx(JSON.parse(l)[n]);
    } else if (o) {
      const list = JSON.parse(o.dataset.o), u = o.querySelector("u");
      menu(o, list.map((x, n) => `<button${n === +o.dataset.i ? ' class="on"' : ""}>${TICK}${t(x)}</button>`).join(""), (b) => { u.textContent = b.textContent; o.dataset.i = [...b.parentNode.children].indexOf(b); dim(); });
    } else if (c) c.classList.toggle("on");
    else if (f) f.innerHTML = own(f.classList.toggle("on"));
    else if (s) { s.classList.toggle("on"); dim(); if (r.classList.contains("pgame")) r.classList.toggle("no", !s.classList.contains("on")); }
    else if (at.closest(".pkeys, .px[data-k]")) toast("hotkey");
    else if (at.closest("[data-b]")) toast("button");
    else return !!r;
    return true;
  };
  return { open, click };
};
