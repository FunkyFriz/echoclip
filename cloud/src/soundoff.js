// "Sound off" for one clip link, after a copyright claim about its music: everybody who opens the link gets the picture without any sound.
// The stored file stays as it is and "sound on" brings it back at once. Only the bytes of the picture go out, everything else in the
// file becomes zeros of the same length, so jumping in the video works and a file that can't be read plays nothing instead of its sound.

/// shares.quiet: 1 = no sound. The table remembers the clip too, or a new link for it would have its sound again
export const QUIET_COLUMNS = [["quiet", "INTEGER NOT NULL DEFAULT 0"]];
export const QUIET_TABLE = "CREATE TABLE IF NOT EXISTS quiet_clips (user_id TEXT NOT NULL, key TEXT NOT NULL, hash TEXT, at INTEGER NOT NULL, PRIMARY KEY (user_id, key))";

const INDEX_MAX = 48e6;   // the index of a clip of some hours; more doesn't fit in the server's memory
const type = (d, at) => String.fromCharCode(d.getUint8(at), d.getUint8(at + 1), d.getUint8(at + 2), d.getUint8(at + 3));

/// the boxes in d between two places: [{ t, at, body, end }]. Throws when one sticks out
function boxes(d, from, to) {
  const out = [];
  for (let at = from; at + 8 <= to;) {
    let size = d.getUint32(at), body = at + 8;
    if (size === 1) { size = Number(d.getBigUint64(at + 8)); body = at + 16; } else if (size === 0) size = to - at;
    if (size < body - at || at + size > to) throw new Error("a box sticks out");
    out.push({ t: type(d, at + 4), at, body, end: at + size });
    at += size;
  }
  return out;
}

/// where a track's samples lie in the file, put together where they touch: [[from, to], ...]
function samples(d, stbl) {
  const all = Object.fromEntries(boxes(d, stbl.body, stbl.end).map((b) => [b.t, b])), { stsc, stsz } = all, big = !!all.co64, co = all.co64 || all.stco;
  if (!stsc || !stsz || !co) throw new Error("no sample table");
  const one = d.getUint32(stsz.body + 4), count = d.getUint32(stsz.body + 8), chunks = d.getUint32(co.body + 4), runs = d.getUint32(stsc.body + 4), out = [];
  if ((!one && stsz.body + 12 + count * 4 > stsz.end) || co.body + 8 + chunks * (big ? 8 : 4) > co.end || stsc.body + 8 + runs * 12 > stsc.end) throw new Error("a table is cut off");
  let n = 0, run = 0, last = null;
  for (let c = 0; c < chunks && n < count; c++) {
    while (run + 1 < runs && d.getUint32(stsc.body + 8 + (run + 1) * 12) <= c + 1) run++;
    const at = co.body + 8 + c * (big ? 8 : 4), from = big ? Number(d.getBigUint64(at)) : d.getUint32(at);
    let to = from;
    for (let i = runs ? d.getUint32(stsc.body + 12 + run * 12) : 0; i > 0 && n < count; i--, n++) to += one || d.getUint32(stsz.body + 12 + n * 4);
    if (last && last[1] === from) last[1] = to; else if (to > from) out.push(last = [from, to]);
  }
  return out;
}

/// What of a file may go out: { keep: [[from, to]] in order, free: [places where "trak" becomes "free"] }, or null for a file that isn't
/// an MP4 with its index in one piece. read(from, length) -> the bytes there
export async function pictureOnly(read, size) {
  try {
    const keep = [], free = [];
    let picture = [], index = false;
    for (let at = 0, n = 0; at + 8 <= size; n++) {
      if (n > 40) return null;
      const h = new DataView((await read(at, Math.min(16, size - at))).buffer), t = type(h, 4), long = h.getUint32(0) === 1;
      const len = long ? Number(h.getBigUint64(8)) : h.getUint32(0) || size - at, head = long ? 16 : 8;
      if (len < head || at + len > size || t === "moof") return null;
      if (t === "moov") {
        if (index || len > INDEX_MAX) return null;
        index = true;
        const d = new DataView((await read(at, len)).buffer), inside = boxes(d, head, len);
        if (inside.some((b) => b.t === "mvex")) return null;   // the sound would be in pieces all over the file
        keep.push([at, at + head]);
        for (const b of inside) {
          if (b.t !== "trak") { keep.push([at + b.at, at + (b.t === "mvhd" ? b.end : b.body)]); continue; }
          const mdia = boxes(d, b.body, b.end).find((x) => x.t === "mdia"), parts = mdia ? boxes(d, mdia.body, mdia.end) : [];
          const hdlr = parts.find((x) => x.t === "hdlr"), minf = parts.find((x) => x.t === "minf");
          if (hdlr && minf && type(d, hdlr.body + 8) === "vide") {
            picture = picture.concat(samples(d, boxes(d, minf.body, minf.end).find((x) => x.t === "stbl")));
            keep.push([at + b.at, at + b.end]);
          } else { keep.push([at + b.at, at + b.body]); free.push(at + b.at + 4); }
        }
      } else keep.push([at, at + (t === "ftyp" ? len : head)]);
      at += len;
    }
    if (!index || !picture.length) return null;
    const all = keep.concat(picture).sort((a, b) => a[0] - b[0]), out = [];
    for (const [a, b] of all) { const l = out[out.length - 1]; if (l && a <= l[1]) l[1] = Math.max(l[1], b); else out.push([a, b]); }
    return { keep: out, free };
  } catch { return null; }
}

/// the bytes of the file from `at` on, with everything but the picture as zeros
export function blank(plan, at, bytes) {
  const out = new Uint8Array(bytes.length), end = at + bytes.length, k = plan.keep;
  let lo = 0, hi = k.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (k[m][1] <= at) lo = m + 1; else hi = m; }
  for (; lo < k.length && k[lo][0] < end; lo++) { const a = Math.max(k[lo][0], at), b = Math.min(k[lo][1], end); out.set(bytes.subarray(a - at, b - at), a - at); }
  for (const f of plan.free) for (let i = 0; i < 4; i++) if (f + i >= at && f + i < end) out[f + i - at] = "free".charCodeAt(i);
  return out;
}

// the last few files somebody watched: a player asks for a clip in many pieces
const plans = new Map();
async function planOf(env, key, o) {
  const k = `${key} ${o.etag}`;
  if (!plans.has(k)) {
    if (plans.size > 3) plans.delete(plans.keys().next().value);
    plans.set(k, pictureOnly(async (offset, length) => new Uint8Array(await (await env.BUCKET.get(key, { range: { offset, length } })).arrayBuffer()), o.size));
  }
  const p = plans.get(k);
  p.catch(() => {}).then((x) => { if (!x) plans.delete(k); });
  return p;
}

/// can this stored file go out without its sound?
export async function canQuiet(env, key) {
  const o = await env.BUCKET.head(key);
  return !!o && !!(await planOf(env, key, o));
}

/// o.body (len bytes of the file `key` from `off` on) without the sound, or null when that can't be done
export async function quietBody(env, key, o, off, len) {
  const plan = await planOf(env, key, o);
  if (!plan) return null;
  let at = off;
  const out = o.body.pipeThrough(new TransformStream({ transform(c, ctl) { ctl.enqueue(blank(plan, at, c)); at += c.length; } }));
  // a stream of our own has no length, and Safari wants one
  return globalThis.FixedLengthStream ? out.pipeThrough(new FixedLengthStream(len)) : out;
}
/// its own mark: a browser that has a piece with sound may not put the two together
export const quietTag = (etag) => etag.replace(/"$/, '-q"');

/// a new link of a clip whose sound was turned off before (the same file under another name counts too) has none either
export async function stillQuiet(env, userId, key, id) {
  await env.DB.prepare(`UPDATE shares SET quiet = 1 WHERE id = ?1 AND EXISTS (SELECT 1 FROM quiet_clips q WHERE q.user_id = ?2
    AND (q.key = ?3 OR q.hash = (SELECT o.hash FROM objects o WHERE o.key = ?3)))`).bind(id, userId, key).run();
}

const mailOf = (on, s, why) => {
  const clip = `"${s.title || s.id}" (https://echoclip.link/s/${s.id})`;
  return on ? ["The sound of a clip link of yours was turned off", `Echo's moderators turned off the sound of your shared clip ${clip}. The link still works, without sound.\n\nWhy: ${why}\n\nThe clip on your PC and in your Echo Cloud still has its sound. If you think this is wrong, answer this mail and somebody else looks at it again.`]
    : ["The sound of your clip link is back", `Your shared clip ${clip} has its sound again.`];
};

/// POST /mod/quiet and /mod/loud (mod.js). key = the file the link plays now. -> { error, status } or { ok: true }
export async function setQuiet(d, env, who, on, id, why) {
  const bad = (error, status = 400) => ({ error, status });
  const s = await env.DB.prepare("SELECT id, user_id, key, title, kind FROM shares WHERE id = ?").bind(id).first();
  if (!s) return bad("No share link with that id", 404);
  if (s.kind === "image") return bad("A picture has no sound");
  if (on && !why) return bad("Say why - the person reads it");
  if (on) {
    const sw = await env.DB.prepare("SELECT tmp, done FROM swaps WHERE key = ?").bind(s.key).first();
    // while the smaller copy is made the link plays the hidden original
    if (!((sw && !sw.done && sw.tmp && (await canQuiet(env, sw.tmp))) || (await canQuiet(env, s.key)))) return bad("The sound of this file can't be turned off. Hide the link instead");
  }
  const own = await env.DB.prepare("SELECT hash FROM objects WHERE key = ?").bind(s.key).first(), hash = (own && own.hash) || null;
  await env.DB.batch(on ? [
    env.DB.prepare("UPDATE shares SET quiet = 1 WHERE id = ?").bind(id),
    env.DB.prepare("INSERT OR REPLACE INTO quiet_clips (user_id, key, hash, at) VALUES (?, ?, ?, ?)").bind(s.user_id, s.key, hash, Math.floor(Date.now() / 1000)),
  ] : [
    env.DB.prepare("UPDATE shares SET quiet = 0 WHERE id = ?").bind(id),
    env.DB.prepare("DELETE FROM quiet_clips WHERE user_id = ?1 AND (key = ?2 OR hash = ?3)").bind(s.user_id, s.key, hash),
  ]);
  if (on) await d.closeReports(env, "s", id, who, "done");
  await d.modLog(env, who, on ? "turned off the sound of share link" : "turned the sound back on", "/s/" + id, why, s.user_id);
  await d.mailUser(env, s.user_id, ...mailOf(on, s, why));
  return { ok: true };
}
