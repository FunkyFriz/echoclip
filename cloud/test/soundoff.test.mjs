// A link whose sound is turned off gives out the picture byte for byte and nothing of the sound, whatever piece a player asks for.
import { test } from "node:test";
import assert from "node:assert/strict";
import { signIn, testSite } from "./testsite.mjs";
import { blank, pictureOnly, stillQuiet } from "../src/soundoff.js";

const site = await testSite();
site.db.exec("INSERT INTO mods (user_id, email, added, level) VALUES ('u1', 'u1@example.com', 1, 'helper')");
const MOD = await signIn(site.db, "u1", "echo_u1");
const text = (s) => [...s].map((c) => c.charCodeAt(0)), u32 = (...n) => n.flatMap((x) => [x >>> 24, (x >>> 16) & 255, (x >>> 8) & 255, x & 255]);
const box = (t, ...c) => { const b = c.flat(); return [...u32(b.length + 8), ...text(t), ...b]; };
const PIC = 0xaa, SOUND = 0x55;
/// a small MP4: two pieces of picture (sizes 5 and 7, then 9) with sound (each 4 long) between them
function mp4({ inPieces = false, cut = false, soundOnly = false } = {}) {
  const trak = (kind, sizes, per, at) => box("trak", box("mdia", box("hdlr", u32(0, 0), text(kind), u32(0, 0, 0)), box("minf", box("stbl",
    box("stsc", u32(0, per.length), per.flatMap(([c, n]) => u32(c, n, 1))), box("stsz", u32(0, 0, cut ? sizes.length + 99 : sizes.length), u32(...sizes)), box("stco", u32(0, at.length), u32(...at))))));
  const make = (d) => [...box("ftyp", text("isom"), u32(0)), ...box("moov", box("mvhd", u32(1, 2, 3)), ...(soundOnly ? [] : [trak("vide", [5, 7, 9], [[1, 2], [2, 1]], [d, d + 20])]), trak("soun", [4, 4, 4], [[1, 2], [2, 1]], [d + 12, d + 29]), ...(inPieces ? [box("mvex")] : []))];
  const head = make(0).length + 8, data = [...Array(12).fill(PIC), ...Array(8).fill(SOUND), ...Array(9).fill(PIC), ...Array(4).fill(SOUND)];
  return new Uint8Array([...make(head), ...box("mdat", data)]);
}
const plan = (b) => pictureOnly(async (a, n) => b.slice(a, a + n), b.length);

test("the picture stays, the sound and its track go, in every piece", async () => {
  const b = mp4(), p = await plan(b), whole = blank(p, 0, b);
  assert.deepEqual([...whole.slice(-33)], [...Array(12).fill(PIC), ...Array(8).fill(0), ...Array(9).fill(PIC), ...Array(4).fill(0)]);
  const name = Buffer.from(whole).toString("latin1");
  assert.ok(name.includes("vide") && name.includes("free") && !name.includes("soun"));
  assert.equal(name.split("trak").length, 2);
  for (let a = 0; a < b.length; a++) for (const n of [1, 3, 50]) assert.deepEqual(blank(p, a, b.subarray(a, a + n)), whole.slice(a, a + n), `${a} ${n}`);
});

test("a file that can't be read is refused, never sent with its sound", async () => {
  for (const o of [{ inPieces: true }, { cut: true }, { soundOnly: true }]) assert.equal(await plan(mp4(o)), null, JSON.stringify(o));
  assert.equal(await plan(mp4().slice(0, 90)), null);
  assert.equal(await plan(new Uint8Array(text("not a video at all, only some text"))), null);
});

test("a moderator turns it off and on, and a new link for the same clip has none either", async () => {
  const { env, db, get } = site, id = "longn001", { key, user_id: owner } = db.prepare("SELECT key, user_id FROM shares WHERE id = ?").get(id);
  let file = mp4(), tag = "e1";
  const meta = () => ({ size: file.length, etag: tag, httpEtag: `"${tag}"` });
  env.BUCKET = { ...env.BUCKET, head: async (k) => (k === key ? meta() : null), get: async (k, { range } = {}) => {
    if (k !== key) return null;
    let offset = 0, length = file.length;
    if (range instanceof Headers) { const m = /bytes=(\d+)-(\d*)/.exec(range.get("range")); offset = +m[1]; length = (m[2] ? +m[2] + 1 : file.length) - offset; } else if (range) ({ offset, length } = range);
    const part = file.slice(offset, offset + length);
    return { ...meta(), range: { offset, length }, body: new Blob([part]).stream(), arrayBuffer: async () => part.buffer };
  } };
  const call = async (what, b) => { const r = await get("/mod/" + what, { method: "POST", headers: MOD, body: JSON.stringify(b) }); return { status: r.status, ...(await r.json()) }; };
  const bytes = async (range) => { const r = await get(`/s/${id}.mp4`, range ? { headers: { range } } : {}); return { r, b: new Uint8Array(await r.arrayBuffer()) }; };
  assert.deepEqual((await bytes()).b, file);
  assert.match((await call("quiet", { id })).error, /Say why/);
  assert.equal((await call("quiet", { id, why: "Copyright claim" })).ok, true);
  const { r, b } = await bytes();
  assert.ok(!b.includes(SOUND) && b.includes(PIC) && b.length === file.length);
  assert.equal(r.headers.get("cache-control"), "private, no-store");
  assert.equal(r.headers.get("etag"), '"e1-q"');
  const part = await bytes(`bytes=${file.length - 25}-${file.length - 10}`);
  assert.equal(part.r.status, 206);
  assert.deepEqual(part.b, b.slice(-25, -9));
  assert.match(await (await get("/s/" + id, { headers: { accept: "text/html" } })).text(), /The sound of this clip was turned off/);
  // the link goes, a new one for the same clip comes, also under another name when it's the same file
  db.prepare("INSERT OR REPLACE INTO objects (key, user_id, hash) VALUES (?, ?, 'h1'), ('other name', ?, 'h1'), ('other clip', ?, 'h2')").run(key, owner, owner, owner);
  await call("quiet", { id, why: "Copyright claim" });
  const is = async (k) => { db.prepare("UPDATE shares SET quiet = 0 WHERE id = ?").run(id); await stillQuiet(env, owner, k, id); return db.prepare("SELECT quiet FROM shares WHERE id = ?").get(id).quiet; };
  assert.deepEqual([await is(key), await is("other name"), await is("other clip")], [1, 1, 0]);
  assert.equal((await call("loud", { id })).ok, true);
  assert.deepEqual((await bytes()).b, file);
  assert.deepEqual([await is(key), await is("other name")], [0, 0], "forgotten");
  // a file it can't do that with: said at once, and nothing goes out when one takes the place of the clip later
  file = mp4({ inPieces: true }); tag = "e2";
  assert.match((await call("quiet", { id, why: "x" })).error, /can't be turned off/);
  db.prepare("UPDATE shares SET quiet = 1 WHERE id = ?").run(id);
  const none = await bytes();
  assert.equal(none.r.status, 403);
  assert.ok(!none.b.includes(SOUND));
});
