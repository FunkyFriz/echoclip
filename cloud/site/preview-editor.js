// The Editor page of the homepage's app preview (the app's ed_home.slint and ed_clips.slint): the edits to go on with and the
// preview's nine clips to start a new one. A click puts a clip into the edit, its number is its place in it, and the bar at the
// bottom has the picked ones in their order. Opening the editor itself only says what it does. Loaded when the mouse is on the
// preview, like preview-rows.js; the words are the app's own (its language pack).
window.ECHO_ED = ({ page, clips, tx, esc, svg, toast }) => {
  const t = (s) => esc(tx(s)), X = svg('<path d="M6 6l12 12 M18 6L6 18"/>'), PLUS = svg('<path d="M12 5v14 M5 12h14"/>');
  const CUT = svg('<path d="M6 3a3 3 0 1 0 0 6a3 3 0 1 0 0-6z M6 15a3 3 0 1 0 0 6a3 3 0 1 0 0-6z M20 4L8.1 15.9 M14.5 14.5L20 20 M8.1 8.1L12 12"/>');
  // where the pieces of the edits start and how long they are, in % of the whole
  const CUTS = [[[0, 22], [22, 31], [53, 12], [65, 35]], [[0, 48], [48, 17], [65, 35]], [[0, 37], [37, 63]]];
  const name = (c) => c.querySelector("strong").textContent, when = (c) => c.querySelector(".mmeta small").textContent.split("·")[0].trim(), length = (c) => c.querySelector(".mthumb b").textContent;
  const mbps = (c) => { const m = c._mb * 8 / c._s; return (m >= 9.95 ? m.toFixed(0) : m.toFixed(1)) + " Mbps"; };
  const pic = (c, wide) => { const i = c.querySelector(".mthumb img:not(.mgame)"); return `<img src="${i.getAttribute("src")}" srcset="${i.getAttribute("srcset") || ""}" sizes="${wide}px" alt="" loading="lazy">`; };
  const card = (c) => `<div class="ecard" data-n="${c._n}"><span class="epic">${pic(c, 230)}<b>${length(c)}</b></span><strong>${esc(name(c))}</strong><small>1080p · 60 fps · ${mbps(c)}</small><i class="enr">${PLUS}</i></div>`;
  const edit = (c, i) => `<div class="eedit">${pic(c, 320)}<b>${length(c)}</b><div><strong>${esc(name(c))}</strong><small><span>${esc(when(c))}</span>1080p · 60 fps</small><u>${CUTS[i].map(([at, len]) => `<i style="left:${at}%;width:calc(${len}% - 2px)"></i>`).join("")}</u></div></div>`;
  page.innerHTML = '<div class="etop"><span class="ename"></span><span class="ecount"></span><span class="asearch"></span></div><div class="ebox"></div><div class="etray"><div></div><em></em><s></s><i class="eclear"></i><span class="pbtn pri"></span></div>';
  const box = page.querySelector(".ebox"), tray = page.querySelector(".etray"), picked = [];
  const numbers = () => {
    box.querySelectorAll(".ecard").forEach((x) => { const at = picked.indexOf(clips[x.dataset.n]) + 1; x.classList.toggle("on", !!at); x.querySelector(".enr").innerHTML = at || PLUS; });
    tray.classList.toggle("up", !!picked.length); box.classList.toggle("low", !!picked.length);
    if (!picked.length) return;   // the bar keeps its clips while it slides out
    const all = picked.reduce((n, c) => n + c._s, 0);
    tray.firstChild.innerHTML = picked.map((c, i) => `<span data-at="${i}" title="${esc(name(c)).replace(/"/g, "&quot;")}">${pic(c, 84)}<b>${i + 1}</b>${X}</span>`).join("");
    tray.querySelector("em").textContent = `${Math.floor(all / 60)}:${String(all % 60).padStart(2, "0")}`;
    tray.querySelector(".pbtn").innerHTML = CUT + t(picked.length < 2 ? "Edit clip" : ["Edit {} clips", String(picked.length)]);
    tray.querySelector(".eclear").title = tx("Clear"); tray.querySelector(".eclear").innerHTML = X;
  };
  // the open list of the sidebar: its name, "9 clips · 922.5 MB", its clips under their days ([word, clips])
  const show = (list, count, search, days) => {
    page.querySelector(".ename").textContent = list; page.querySelector(".ecount").textContent = count;
    page.querySelector(".asearch").innerHTML = search;
    box.innerHTML = `<h4>${t("Continue editing")}</h4><div class="eedits">${clips.filter((c) => c.querySelector('.mmarks [data-m="edited"]')).slice(0, CUTS.length).map(edit).join("")}</div>` +
      `<h4>${t("New edit")}${days.length ? `<small>${t("They play in the order you click them.")}</small>` : ""}</h4>` +
      (days.map(([word, of]) => `<p class="agroup">${esc(word)}<em>${of.length}</em></p><div class="ecards">${of.map(card).join("")}</div>`).join("") || `<p class="enone">${t("No clips match")}</p>`);
    box.scrollTop = 0; numbers();
  };
  const click = (at) => {
    const c = at.closest(".ecard"), out = at.closest(".etray [data-at]");
    if (c) { const x = clips[c.dataset.n], i = picked.indexOf(x); if (i < 0) picked.push(x); else picked.splice(i, 1); numbers(); }
    else if (out) { picked.splice(out.dataset.at, 1); numbers(); }
    else if (at.closest(".eclear")) { picked.length = 0; numbers(); }
    else if (at.closest(".eedit, .etray .pbtn")) toast("edit");
  };
  return { show, click };
};
