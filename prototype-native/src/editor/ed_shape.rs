//! The shape of the finished video (1 Jan 2027, a player crops for Twitter and wanted a square): 9:16, 1:1 or any width to
//! height. The edit keeps it in `keep["shape"]` as [width, height]; without it the shape is 9:16, the only one there was, so
//! older edits stay as they are. Whether anything is cut at all is `Proj::vertical`, the frame's place (ed_place.rs).
//! The frame is the biggest part of that shape in the clip's picture. One that is narrower than the clip moves left and
//! right, a wider one up and down. Preview (`frame`) and export (`cut_for`) ask here; nobody else works a shape out.
use crate::ed_cam::R;
use crate::ed_place::Way;
use crate::editor::Editor;
use serde_json::json;

/// the narrowest and the widest shape (width / height)
const LOW: f64 = 0.2;
const HIGH: f64 = 5.0;
/// this close to the clip's own shape there is nothing to cut
const SAME: f64 = 0.01;
const KEY: &str = "shape";
/// optional free 2D crop rectangle `[x, y, w, h]` as shares of the clip's picture
const CROP_KEY: &str = "crop";
/// smallest side of a free 2D crop box (as a share of the picture)
const MIN_FRAC: f64 = 0.02;
/// the Crop menu's presets; dragging a single edge snaps softly to them when within a few pixels
const PRESETS: &[Shape] = &[
    Shape::TALL,
    Shape { w: 4.0, h: 5.0 },
    Shape { w: 1.0, h: 1.0 },
    Shape { w: 4.0, h: 3.0 },
    Shape { w: 16.0, h: 9.0 },
    Shape { w: 21.0, h: 9.0 },
];

fn fmt_side(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    let s = format!("{r:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn r4(x: f64) -> f64 { (x * 10000.0).round() / 10000.0 }
fn r5(x: f64) -> f64 { (x * 100000.0).round() / 100000.0 }

/// a free 2D crop rectangle in normalized picture coordinates (`x, y, w, h` in 0..=1)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropBox { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

impl CropBox {
    pub fn from_json(v: Option<&serde_json::Value>) -> Option<CropBox> {
        let n = |i: usize| v?.get(i)?.as_f64().filter(|x| x.is_finite());
        Some(CropBox { x: n(0)?, y: n(1)?, w: n(2)?, h: n(3)? }.tidy())
    }

    pub fn tidy(mut self) -> CropBox {
        self.w = self.w.clamp(MIN_FRAC, 1.0);
        self.h = self.h.clamp(MIN_FRAC, 1.0);
        self.x = self.x.clamp(0.0, 1.0 - self.w);
        self.y = self.y.clamp(0.0, 1.0 - self.h);
        self
    }

    pub fn is_full(self) -> bool { self.w >= 1.0 - 1e-4 && self.h >= 1.0 - 1e-4 }

    pub fn ratio(self, own: f64) -> f64 { (self.w * own / self.h.max(1e-6)).max(0.01) }
}

/// a ratio as a stored Shape, keeping 4-decimal precision so an anchored edge never drifts and rounding never crosses `own`
fn shape_for(ratio: f64, down: bool, own: f64) -> Shape {
    let r = ratio.clamp(LOW, HIGH);
    let (w, h) = if r >= 1.0 { (r4(r).clamp(1.0, HIGH), 1.0) } else { (1.0, r4(1.0 / r).clamp(1.0, 1.0 / LOW)) };
    let s = Shape { w, h };
    if (s.ratio() > own) == down {
        return s;
    }
    let step = 0.0001;
    if r >= 1.0 {
        Shape { w: if down { (w + step).min(HIGH) } else { (w - step).max(1.0) }, h: 1.0 }
    } else {
        Shape { w: 1.0, h: if down { (h - step).max(1.0) } else { (h + step).min(1.0 / LOW) } }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape { pub w: f64, pub h: f64 }

impl Shape {
    pub const TALL: Shape = Shape { w: 9.0, h: 16.0 };

    pub fn new(w: f64, h: f64) -> Option<Shape> {
        let ok = (1.0..=9999.0).contains(&w) && (1.0..=9999.0).contains(&h) && (LOW..=HIGH).contains(&(w / h));
        ok.then_some(Shape { w, h })
    }

    /// "4:5", also "2,39 : 1"
    pub fn parse(s: &str) -> Option<Shape> {
        let (w, h) = s.split_once(':')?;
        let n = |v: &str| v.trim().replace(',', ".").parse::<f64>().ok();
        Shape::new(n(w)?, n(h)?)
    }

    pub fn ratio(self) -> f64 { self.w / self.h }

    pub fn name(self) -> String { format!("{}:{}", fmt_side(self.w), fmt_side(self.h)) }

    /// the biggest part of this shape in a picture `w` by `h`
    fn part(self, w: f64, h: f64) -> (f64, f64) {
        if self.ratio() < w / h { (h * self.ratio(), h) } else { (w, w / self.ratio()) }
    }

    /// that part in whole pixels; the side that is cut comes out even, as a video needs it
    fn pixels(self, w: u32, h: u32) -> (u32, u32) {
        let (pw, ph) = self.part(w as f64, h as f64);
        let even = |x: f64, all: u32| (x.round() as u32 / 2 * 2).clamp(2, all.max(2));
        if self.ratio() < w as f64 / h as f64 { (even(pw, w), h) } else if ph < h as f64 { (w, even(ph, h)) } else { (w, h) }
    }
}

/// what an export cuts out of the picture
#[derive(Clone, Debug, PartialEq)]
pub struct Cut { pub w: u32, pub h: u32, pub way: Way, pub at: Option<(u32, u32)> }

impl Cut {
    /// ffmpeg's filter for it, in a picture `w` by `h`
    pub fn filter(&self, w: u32, h: u32) -> String {
        if let Some((x, y)) = self.at {
            let (cw, ch) = (self.w.min(w), self.h.min(h));
            let (x, y) = (x.min(w.saturating_sub(cw)), y.min(h.saturating_sub(ch)));
            return format!("crop={cw}:{ch}:{x}:{y}");
        }
        self.way.crop((w, h), (self.w, self.h))
    }

    /// a height that is meant for a whole picture `w` by `h` (1080 for YouTube), for this part of it: no wider than that picture
    /// would come out, or than 16:9 when it's upright. 21:9 out of 16:9 gives 1920x822, 16:9 out of 9:16 gives 1920x1080.
    pub fn height(&self, all: u32, w: u32, h: u32) -> u32 {
        let wide = all as f64 * (w as f64 / h.max(1) as f64).max(16.0 / 9.0);
        let tall = wide * self.h as f64 / self.w.max(1) as f64;
        // a hundredth is only the even pixels of the cut
        if tall * 1.01 >= all as f64 { all } else { (tall.round() as u32 / 2 * 2).max(2) }
    }

    /// the Echo logo at the picture's bottom right is still in it while the frame stands at `place`. Its middle is about a tenth
    /// of the height from the right edge and a sixteenth from the bottom (recorder.rs `watermark_graph`).
    pub fn keeps_corner(&self, place: f64, w: u32, h: u32) -> bool {
        if let Some((x, y)) = self.at {
            let right_gap = w.saturating_sub(x.saturating_add(self.w)) as f64;
            let bot_gap = h.saturating_sub(y.saturating_add(self.h)) as f64;
            return right_gap < h as f64 * 0.1 && bot_gap < h as f64 * 0.05;
        }
        let edge = |all: u32, part: u32| { let (all, part) = (all as f64, part as f64); all - (place * all - part / 2.0).clamp(0.0, all - part) - part };
        edge(w, self.w) < h as f64 * 0.1 && edge(h, self.h) < h as f64 * 0.05
    }
}

impl Editor {
    pub fn own_ratio(&self) -> f64 { self.w.max(1) as f64 / self.h.max(1) as f64 }

    /// the free 2D crop rectangle, when the user cropped both width and height (or started a Free crop)
    pub fn crop_box(&self) -> Option<CropBox> {
        self.p.vertical?;
        CropBox::from_json(self.p.keep.get(CROP_KEY))
    }

    /// the current crop rectangle as normalized picture coordinates (whether 1D shape or free 2D crop)
    pub fn crop_norm(&self) -> Option<CropBox> {
        if let Some(c) = self.crop_box() {
            return Some(c);
        }
        let (v, s) = (self.place()?, self.cut_shape()?);
        let own = self.own_ratio();
        let (w, h) = if s.ratio() < own { (s.ratio() / own, 1.0) } else { (1.0, own / s.ratio()) };
        let at = |part: f64| (v - part / 2.0).clamp(0.0, (1.0 - part).max(0.0));
        Some(CropBox { x: at(w), y: at(h), w, h }.tidy())
    }

    /// the edit's shape, also while nothing is cut
    fn shape_kept(&self) -> Shape {
        let n = |i: usize| self.p.keep.get(KEY).and_then(|v| v.get(i)).and_then(|v| v.as_f64());
        n(0).zip(n(1)).and_then(|(w, h)| Shape::new(w, h)).unwrap_or(Shape::TALL)
    }

    /// what the video is cut to, None = the whole picture
    pub fn cut_shape(&self) -> Option<Shape> { self.p.vertical.map(|_| self.shape_kept()) }

    /// label shown on the Crop button ("9:16", "1:4.51", "Free", or "" when off)
    pub fn crop_name(&self) -> String {
        if let Some(c) = self.crop_box() {
            if c.is_full() { return "Free".into(); }
            let r = c.ratio(self.own_ratio());
            if let Some(&p) = PRESETS.iter().find(|p| (r / p.ratio() - 1.0).abs() < 0.005) {
                return p.name();
            }
            return if r >= 1.0 { format!("{}:1", fmt_side(r)) } else { format!("1:{}", fmt_side(1.0 / r)) };
        }
        self.cut_shape().map(|s| s.name()).unwrap_or_default()
    }

    /// it is cut to 9:16 (full height, for Webcam on top)
    pub fn tall(&self) -> bool { self.crop_box().is_none() && self.cut_shape() == Some(Shape::TALL) }

    /// width / height of the finished video
    pub fn out_ratio(&self) -> f64 {
        let own = if self.h > 0 { self.own_ratio() } else { 16.0 / 9.0 };
        if let Some(c) = self.crop_box() {
            return c.ratio(own);
        }
        self.cut_shape().map_or(own, Shape::ratio)
    }

    /// the frame moves up and down: its shape is wider than the clip
    pub fn down(&self) -> bool { self.crop_box().is_none() && self.cut_shape().is_some_and(|s| s.ratio() > self.own_ratio()) }

    /// where the mouse is along the way the frame moves, and how long that way is
    pub fn along(&self, x: f64, y: f64) -> (f64, f64) {
        if self.down() { (y, self.geo.ch.max(1.0)) } else { (x, self.geo.cw.max(1.0)) }
    }

    /// where texts, captions and keys are placed in the preview: the picture, the frame in it, or with the webcam on top the
    /// finished picture beside the clip
    pub fn frame(&self) -> R {
        let g = self.geo;
        let whole = (g.cx, g.cy, g.cw, g.ch);
        if self.p.vertical.is_none() { return whole; }
        if let Some(o) = g.out { return o; }
        if let Some(c) = self.crop_box() {
            return (g.cx + c.x * g.cw, g.cy + c.y * g.ch, c.w * g.cw, c.h * g.ch);
        }
        let (Some(v), Some(s)) = (self.place(), self.cut_shape()) else { return whole };
        let (fw, fh) = s.part(g.cw, g.ch);
        let at = |all: f64, part: f64| (v * all - part / 2.0).clamp(0.0, (all - part).max(0.0));
        (g.cx + at(g.cw, fw), g.cy + at(g.ch, fh), fw, fh)
    }

    /// the menu: a shape by its name, "" = the whole picture, "free" = draggable 4-edge box. Gives the line to show.
    pub fn choose_shape(&mut self, name: &str) -> Option<&'static str> {
        if name == "free" {
            if self.crop_box().is_some() { return None; }
            self.push_hist();
            self.p.keep.remove(KEY);
            self.p.keep.insert(CROP_KEY.into(), json!([0.0, 0.0, 1.0, 1.0]));
            self.p.vertical = Some(0.5);
            self.rechunk_caps();
            return Some("Drag the frame to choose what stays in view");
        }
        let want = Shape::parse(name);
        if want.is_none() && !name.is_empty() { return Some("A shape can be from 1:5 to 5:1"); }
        let same = want.is_some_and(|s| (s.ratio() / self.own_ratio() - 1.0).abs() < SAME);
        let want = want.filter(|_| !same);
        let had_crop = self.crop_box().is_some();
        if !had_crop && want == self.cut_shape() { return same.then_some("The clip has this shape already"); }
        self.push_hist();
        let (was, down) = (self.p.vertical, self.down());
        self.p.keep.remove(CROP_KEY);
        self.p.keep.remove(KEY);
        if let Some(s) = want.filter(|s| *s != Shape::TALL) { self.p.keep.insert(KEY.into(), json!([s.w, s.h])); }
        self.p.vertical = want.map(|_| if had_crop { 0.5 } else { was.unwrap_or(0.5) });
        if want.is_some() && was.is_some() && !had_crop && self.down() != down {
            self.p.vertical = Some(0.5); // the place was along the other way
        }
        self.rechunk_caps();
        match want { Some(_) => Some("Drag the frame to choose what stays in view"), None => same.then_some("The clip has this shape already") }
    }

    /// store a new cut shape without changing whether cropping is on or resetting its place
    pub fn set_shape(&mut self, s: Shape) {
        self.p.keep.remove(KEY);
        if s != Shape::TALL {
            self.p.keep.insert(KEY.into(), json!([s.w, s.h]));
        }
    }

    /// store a crop rectangle: collapses to a 1D `Shape` when one axis is full (and ratio is within 1:5..5:1),
    /// otherwise keeps a free 2D `keep["crop"]` rectangle
    pub fn apply_crop_box(&mut self, c: CropBox) {
        let c = c.tidy();
        let own = self.own_ratio();
        let r = c.ratio(own);
        let full_w = c.x <= 1e-4 && c.w >= 1.0 - 1e-4;
        let full_h = c.y <= 1e-4 && c.h >= 1.0 - 1e-4;
        let preset_match = |down: bool| {
            PRESETS.iter().copied().find(|p| (p.ratio() > own) == down && (r / p.ratio() - 1.0).abs() < 1e-4)
        };
        if full_h && !full_w && (LOW..=HIGH).contains(&r) && r < own {
            self.p.keep.remove(CROP_KEY);
            let s = preset_match(false).unwrap_or_else(|| shape_for(r, false, own));
            self.set_shape(s);
            if self.p.vertical.is_none() { self.p.vertical = Some(0.5); }
            self.set_place(c.x + c.w / 2.0);
        } else if full_w && !full_h && (LOW..=HIGH).contains(&r) && r > own {
            self.p.keep.remove(CROP_KEY);
            let s = preset_match(true).unwrap_or_else(|| shape_for(r, true, own));
            self.set_shape(s);
            if self.p.vertical.is_none() { self.p.vertical = Some(0.5); }
            self.set_place(c.y + c.h / 2.0);
        } else {
            self.p.keep.remove(KEY);
            self.p.keep.insert(CROP_KEY.into(), json!([r5(c.x), r5(c.y), r5(c.w), r5(c.h)]));
            self.p.vertical = Some(0.5);
        }
    }

    /// move a free 2D crop rectangle on both axes, snapping to smart guides
    pub fn move_crop_box(&mut self, orig: CropBox, dx: f64, dy: f64) {
        let g = self.geo;
        if g.cw < 2.0 || g.ch < 2.0 { return; }
        let mut x = (orig.x + dx / g.cw).clamp(0.0, 1.0 - orig.w);
        let mut y = (orig.y + dy / g.ch).clamp(0.0, 1.0 - orig.h);
        let r = (g.cx + x * g.cw, g.cy + y * g.ch, orig.w * g.cw, orig.h * g.ch);
        let (sx, sy) = self.snap_rect(r, None, false, (true, true));
        x = (x + sx / g.cw).clamp(0.0, 1.0 - orig.w);
        y = (y + sy / g.ch).clamp(0.0, 1.0 - orig.h);
        self.apply_crop_box(CropBox { x, y, w: orig.w, h: orig.h });
    }

    /// drag any edge or corner of the crop frame (`edge`: (-1/0/1, -1/0/1)) keeping the opposite edge/corner anchored
    pub fn resize_frame(&mut self, orig: CropBox, edge: (i8, i8), dx: f64, dy: f64) {
        let g = self.geo;
        if g.cw < 2.0 || g.ch < 2.0 { return; }
        let min_w = (g.cw * MIN_FRAC).max(16.0 * g.sf.max(1.0)).min(g.cw);
        let min_h = (g.ch * MIN_FRAC).max(16.0 * g.sf.max(1.0)).min(g.ch);
        let (l0, r0) = (g.cx + orig.x * g.cw, g.cx + (orig.x + orig.w) * g.cw);
        let (t0, b0) = (g.cy + orig.y * g.ch, g.cy + (orig.y + orig.h) * g.ch);
        self.guides.clear();
        let (mut l, mut r) = match edge.0 {
            -1 => {
                let (lo, hi) = (g.cx, (r0 - min_w).max(g.cx));
                let raw = (l0 + dx).clamp(lo, hi);
                (self.snap_frame_edge(raw, lo, hi, false).unwrap_or(raw), r0)
            }
            1 => {
                let (lo, hi) = ((l0 + min_w).min(g.cx + g.cw), g.cx + g.cw);
                let raw = (r0 + dx).clamp(lo, hi);
                (l0, self.snap_frame_edge(raw, lo, hi, false).unwrap_or(raw))
            }
            _ => (l0, r0),
        };
        let (mut t, mut b) = match edge.1 {
            -1 => {
                let (lo, hi) = (g.cy, (b0 - min_h).max(g.cy));
                let raw = (t0 + dy).clamp(lo, hi);
                (self.snap_frame_edge(raw, lo, hi, true).unwrap_or(raw), b0)
            }
            1 => {
                let (lo, hi) = ((t0 + min_h).min(g.cy + g.ch), g.cy + g.ch);
                let raw = (b0 + dy).clamp(lo, hi);
                (t0, self.snap_frame_edge(raw, lo, hi, true).unwrap_or(raw))
            }
            _ => (t0, b0),
        };
        // softly snap single-axis edge drags to named presets when Alt isn't held and no guide caught the edge
        if !self.snap_free && self.guides.is_empty() && (edge.0 == 0) != (edge.1 == 0) {
            let ptol = 4.0 * g.sf.max(1.0);
            let (pw, ph) = (r - l, b - t);
            let mut best: Option<(f64, f64)> = None;
            for &p in PRESETS {
                let pr = p.ratio();
                if edge.0 != 0 {
                    let want = ph * pr;
                    let fits = want >= min_w && if edge.0 < 0 { r0 - want >= g.cx - 1e-6 } else { l0 + want <= g.cx + g.cw + 1e-6 };
                    let diff = (want - pw).abs();
                    if fits && diff <= ptol && best.is_none_or(|(bd, _)| diff < bd) { best = Some((diff, want)); }
                } else {
                    let want = pw / pr;
                    let fits = want >= min_h && if edge.1 < 0 { b0 - want >= g.cy - 1e-6 } else { t0 + want <= g.cy + g.ch + 1e-6 };
                    let diff = (want - ph).abs();
                    if fits && diff <= ptol && best.is_none_or(|(bd, _)| diff < bd) { best = Some((diff, want)); }
                }
            }
            if let Some((_, want)) = best {
                if edge.0 < 0 { l = (r0 - want).max(g.cx); }
                else if edge.0 > 0 { r = (l0 + want).min(g.cx + g.cw); }
                else if edge.1 < 0 { t = (b0 - want).max(g.cy); }
                else { b = (t0 + want).min(g.cy + g.ch); }
            }
        }
        // snap sub-pixel border jitter flush to the picture edge so dragging back to full collapses cleanly
        let flush = |v: f64, lo: f64, hi: f64| if (v - lo).abs() < 0.5 { lo } else if (v - hi).abs() < 0.5 { hi } else { v };
        l = flush(l, g.cx, g.cx + g.cw);
        r = flush(r, g.cx, g.cx + g.cw);
        t = flush(t, g.cy, g.cy + g.ch);
        b = flush(b, g.cy, g.cy + g.ch);
        let c = CropBox { x: (l - g.cx) / g.cw, y: (t - g.cy) / g.ch, w: (r - l) / g.cw, h: (b - t) / g.ch };
        self.apply_crop_box(c);
        self.rechunk_caps();
    }

    /// TikTok's 9:16 is cut along the same way as the edit's own shape, so the frame's place counts for it too
    pub fn tiktok_goes_along(&self) -> bool { self.p.vertical.is_some() && self.crop_box().is_none() && (Shape::TALL.ratio() > self.own_ratio()) == self.down() }

    /// what the export with that preset cuts out of a picture `w` by `h`. TikTok is 9:16 whatever the edit is.
    pub fn cut_for(&self, preset: &str, w: u32, h: u32) -> Option<Cut> {
        if preset != "tt" {
            if let Some(c) = self.crop_box() {
                let even = |x: f64, all: u32| (x.round() as u32 / 2 * 2).clamp(2, (all / 2 * 2).max(2));
                let (pw, ph) = (even(c.w * w as f64, w), even(c.h * h as f64, h));
                if pw >= w / 2 * 2 && ph >= h / 2 * 2 {
                    return None;
                }
                let px = ((c.x * w as f64).round() as u32 / 2 * 2).min(w.saturating_sub(pw));
                let py = ((c.y * h as f64).round() as u32 / 2 * 2).min(h.saturating_sub(ph));
                return Some(Cut { w: pw, h: ph, way: Way::still(0.5), at: Some((px, py)) });
            }
        }
        let s = if preset == "tt" { Shape::TALL } else { self.cut_shape()? };
        let (pw, ph) = s.pixels(w, h);
        let way = match self.p.vertical {
            Some(v) if preset != "tt" || self.tiktok_goes_along() => self.way(v),
            _ => Way::still(0.5),
        };
        Some(Cut { w: pw, h: ph, way, at: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Geo, Proj, Seg};

    fn ed(w: u32, h: u32) -> Editor {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 20.0, w, h);
        e.geo = Geo { ow: 1600.0, oh: 900.0, cx: 0.0, cy: 0.0, cw: 1600.0, ch: 900.0, sf: 1.0, out: None };
        e
    }

    #[test]
    fn shapes_are_read_and_refused() {
        assert_eq!(Shape::parse("9:16"), Some(Shape::TALL));
        assert_eq!(Shape::parse(" 2,39 : 1").map(Shape::name), Some("2.39:1".into()));
        assert_eq!(Shape::parse("1080:1350").map(Shape::ratio), Some(0.8));
        for bad in ["", "1", "0:1", "1:0", "-4:5", "x:1", "1:6", "6:1", "nan:1", "inf:1", "1:2:3", "99999:99999"] { assert_eq!(Shape::parse(bad), None, "{bad}"); }
    }

    #[test]
    fn an_edit_from_before_is_nine_by_sixteen() {
        let mut e = ed(1920, 1080);
        assert_eq!((e.cut_shape(), e.frame()), (None, (0.0, 0.0, 1600.0, 900.0)));
        e.p.vertical = Some(0.5);
        assert!(e.tall() && !e.down());
        let c = e.cut_for("", 1920, 1080).unwrap();
        assert_eq!((c.w, c.h, c.filter(1920, 1080)), (608, 1080, "crop=608:1080:656:0".into()));
        assert_eq!(e.cut_for("tt", 1920, 1080), Some(c));
        // a broken shape in the file counts as none
        e.p.keep.insert(KEY.into(), json!([0, "x"]));
        assert!(e.tall());
    }

    #[test]
    fn a_square_moves_across_and_a_wide_one_up_and_down() {
        let mut e = ed(1920, 1080);
        assert!(e.choose_shape("1:1").is_some());
        assert_eq!(e.frame(), (350.0, 0.0, 900.0, 900.0));
        e.set_place(1.0);
        assert_eq!(e.cut_for("", 1920, 1080).unwrap().filter(1920, 1080), "crop=1080:1080:840:0");
        assert_eq!(e.along(3.0, 7.0), (3.0, 1600.0));
        // 4:5 goes the same way: it stays where the square was
        e.choose_shape("4:5");
        assert_eq!(e.p.vertical, Some(1.0 - 9.0 / 32.0));
        // 2:1 is wider than the clip: in the middle again, all of the width
        e.p.segs[0].extra.insert("vx".into(), json!(0.9));
        e.choose_shape("2:1");
        assert!(e.down() && e.way(0.5) == Way::still(0.5), "its own place at the right isn't one at the bottom");
        assert_eq!(e.frame(), (0.0, 50.0, 1600.0, 800.0));
        e.set_place(0.0);
        let c = e.cut_for("", 1920, 1080).unwrap();
        assert_eq!((c.filter(1920, 1080), c.height(1080, 1920, 1080), c.height(720, 1920, 1080)), ("crop=1920:960:0:0".into(), 960, 640));
        // TikTok stays upright, from the middle
        assert_eq!(e.cut_for("tt", 1920, 1080).unwrap().filter(1920, 1080), "crop=608:1080:656:0");
        assert_eq!(e.along(3.0, 7.0), (7.0, 900.0));
    }

    #[test]
    fn the_shape_is_kept_undone_and_taken_away() {
        let mut e = ed(1920, 1080);
        e.choose_shape("4:3");
        assert_eq!(Proj::from_state(&e.p.state_json(), 20.0), e.p);
        assert_eq!(e.cut_shape().map(Shape::name), Some("4:3".into()));
        e.choose_shape("9:16");
        assert!(e.tall() && !e.p.keep.contains_key(KEY), "9:16 is written as it always was");
        assert!(e.undo());
        assert_eq!(e.cut_shape().map(Shape::name), Some("4:3".into()));
        let n = e.hist.len();
        e.choose_shape("4:3");
        e.choose_shape("1:9");
        assert_eq!(e.hist.len(), n, "the same again, or one that can't be: no step");
        e.choose_shape("");
        assert_eq!((e.cut_shape(), e.p.keep.contains_key(KEY)), (None, false));
        // the shape the clip has is the whole picture
        assert_eq!(e.choose_shape("1920:1080"), Some("The clip has this shape already"));
        assert_eq!(e.cut_shape(), None);
    }

    #[test]
    fn every_part_fits_and_is_even() {
        for (w, h) in [(1920, 1080), (641, 361), (1080, 1920), (3440, 1440), (64, 64), (1080, 2400)] {
            let mut e = ed(w, h);
            e.p.segs.push(Seg::new(0.0, 1.0, 20.0));
            e.p.segs[1].extra = json!({"vx": 0.9, "vy": 0.9}).as_object().cloned().unwrap();
            for s in ["9:16", "4:5", "1:1", "4:3", "16:9", "21:9", "1:5", "5:1"] {
                e.choose_shape(s);
                let Some(c) = e.cut_for("", w, h) else { continue };
                assert!(c.w <= w && c.h <= h && (c.w == w || c.h == h), "{w}x{h} {s}: {c:?}");
                assert!((c.w == w || c.w % 2 == 0) && (c.h == h || c.h % 2 == 0), "{w}x{h} {s}: {c:?}");
                let r = Shape::parse(s).unwrap().ratio();
                assert!((c.w as f64 / c.h as f64 / r - 1.0).abs() < 0.2, "{w}x{h} {s}: {c:?}");
            }
        }
    }

    /// an upright clip cut to 16:9 came out 608 wide for YouTube, as if 1080 was meant for the upright picture
    #[test]
    fn a_height_is_meant_for_the_part() {
        let of = |s: &str, w, h, all| { let mut e = ed(w, h); e.choose_shape(s); e.cut_for("yt", w, h).unwrap().height(all, w, h) };
        assert_eq!((of("16:9", 1080, 1920, 1080), of("1:1", 1080, 1920, 1080), of("21:9", 1080, 1920, 1080)), (1080, 1080, 820));
        assert_eq!((of("21:9", 1920, 1080, 1080), of("9:16", 1920, 1080, 1080), of("1:1", 1920, 1080, 720)), (822, 1080, 720));
        assert_eq!((of("3:1", 3440, 1440, 1080), of("16:9", 3440, 1440, 1080)), (860, 1080));
    }

    #[test]
    fn tiktok_takes_the_place_when_it_goes_the_same_way() {
        // a phone's clip, taller than 9:16
        let mut e = ed(1080, 2400);
        e.choose_shape("9:16");
        e.set_place(0.0);
        assert_eq!(e.cut_for("tt", 1080, 2400), e.cut_for("", 1080, 2400));
        assert_eq!(e.cut_for("tt", 1080, 2400).unwrap().filter(1080, 2400), "crop=1080:1920:0:0");
        let mut e = ed(1920, 1080);
        assert!(!e.tiktok_goes_along());
        e.choose_shape("1:1");
        assert!(e.tiktok_goes_along());
        e.choose_shape("21:9");
        e.set_place(1.0);
        assert!(!e.tiktok_goes_along() && e.cut_for("tt", 1920, 1080).unwrap().way == Way::still(0.5));
    }

    #[test]
    fn the_frame_turns_back_at_once_at_the_edge() {
        for (w, h, s) in [(1920, 1080, "21:9"), (1920, 1080, "4:3"), (1080, 1920, "1:1")] {
            let mut e = ed(w, h);
            e.choose_shape(s);
            for far in [-3.0, 3.0] {
                e.set_place(far);
                let (a, v) = (e.frame(), e.place().unwrap());
                e.set_place(v - 0.01 * far.signum());
                let b = e.frame();
                assert!((a.0 - b.0).abs() + (a.1 - b.1).abs() > 5.0, "{s}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_piece_keeps_its_place_for_each_way() {
        let mut e = ed(1920, 1080);
        e.p.segs.push(Seg::new(0.0, 1.0, 20.0));
        e.choose_shape("9:16");
        e.p.segs[1].extra.insert("vx".into(), json!(0.9));
        e.choose_shape("");
        e.choose_shape("21:9");
        assert_eq!(e.way(0.5), Way::still(0.5));
        e.choose_shape("1:1");
        assert_ne!(e.way(0.5), Way::still(0.5), "back across it counts again");
    }

    #[test]
    fn the_logos_corner_goes_with_the_bottom_too() {
        assert!(!Cut { w: 1920, h: 872, way: Way::still(0.5), at: None }.keeps_corner(0.5, 1920, 1080), "most of the logo is cut off");
        let c = |w, h| Cut { w, h, way: Way::still(0.5), at: None };
        assert!(!c(1080, 1080).keeps_corner(0.5, 1920, 1080) && c(1080, 1080).keeps_corner(1.0, 1920, 1080));
        assert!(!c(1920, 800).keeps_corner(0.5, 1920, 1080) && c(1920, 800).keeps_corner(1.0, 1920, 1080));
        assert!(c(1920, 1040).keeps_corner(0.5, 1920, 1080), "only a strip goes");
        // free 2D crop box: bottom-right box keeps the corner, middle box does not
        assert!(Cut { w: 400, h: 300, way: Way::still(0.5), at: Some((1520, 780)) }.keeps_corner(0.5, 1920, 1080));
        assert!(!Cut { w: 400, h: 300, way: Way::still(0.5), at: Some((500, 300)) }.keeps_corner(0.5, 1920, 1080));
    }

    #[test]
    fn dragging_side_edges_keeps_the_opposite_edge_anchored() {
        let mut e = ed(1920, 1080);
        e.choose_shape("1:1");
        // 1:1 on 1600x900: left=350, right=1250
        assert_eq!(e.frame(), (350.0, 0.0, 900.0, 900.0));
        // drag right edge +120 px (Alt / free so no snap)
        assert!(e.stage_mouse("adown", 1250.0, 450.0));
        assert!(e.stage_mouse("move", 1370.0, 450.0));
        e.stage_mouse("up", 1370.0, 450.0);
        let (fx, fy, fw, fh) = e.frame();
        assert!((fx - 350.0).abs() < 0.5, "left stayed at 350: {fx}");
        assert!((fx + fw - 1370.0).abs() < 0.5, "right moved to 1370: {}", fx + fw);
        assert_eq!((fy, fh), (0.0, 900.0));
        assert!(!e.down() && e.crop_box().is_none(), "full-height drag stays a 1D shape");
        assert_eq!(e.crop_name(), "1.13:1");
        // drag left edge -150 px: right stays at 1370
        assert!(e.stage_mouse("adown", fx, 450.0));
        assert!(e.stage_mouse("move", fx - 150.0, 450.0));
        e.stage_mouse("up", fx - 150.0, 450.0);
        let (fx2, _, fw2, _) = e.frame();
        assert!((fx2 - 200.0).abs() < 0.5, "left moved to 200: {fx2}");
        assert!((fx2 + fw2 - 1370.0).abs() < 0.5, "right stayed at 1370: {}", fx2 + fw2);
        // undo restores the previous drag in one step
        assert!(e.undo());
        assert!((e.frame().0 - 350.0).abs() < 0.5);
        assert_eq!(Proj::from_state(&e.p.state_json(), 20.0), e.p);
    }

    #[test]
    fn dragging_top_and_bottom_edges_keeps_the_opposite_edge_anchored() {
        let mut e = ed(1920, 1080);
        e.choose_shape("21:9");
        // 21:9 on 1600x900: full width, h = 1600 * 9 / 21 = 685.714, top = 107.143, bottom = 792.857
        let (fx0, fy0, fw0, fh0) = e.frame();
        assert!(e.down() && (fx0 - 0.0).abs() < 0.1 && (fw0 - 1600.0).abs() < 0.1);
        let bot0 = fy0 + fh0;
        // drag bottom edge up by 100 px (free)
        assert!(e.stage_mouse("adown", 800.0, bot0));
        assert!(e.stage_mouse("move", 800.0, bot0 - 100.0));
        e.stage_mouse("up", 800.0, bot0 - 100.0);
        let (fx, fy, fw, fh) = e.frame();
        assert_eq!((fx, fw), (0.0, 1600.0));
        assert!((fy - fy0).abs() < 0.5, "top stayed at {fy0}: {fy}");
        assert!((fy + fh - (bot0 - 100.0)).abs() < 0.5, "bottom moved: {}", fy + fh);
        assert!(e.down() && e.crop_box().is_none(), "full-width drag stays a 1D shape");
        let c = e.cut_for("", 1920, 1080).unwrap();
        assert!(c.w == 1920 && c.h < 1080 && c.h % 2 == 0, "{c:?}");
        // drag top edge up by 80 px: bottom stays anchored
        let bot1 = fy + fh;
        assert!(e.stage_mouse("adown", 800.0, fy));
        assert!(e.stage_mouse("move", 800.0, fy - 80.0));
        e.stage_mouse("up", 800.0, fy - 80.0);
        let (_, fy2, _, fh2) = e.frame();
        assert!((fy2 - (fy - 80.0)).abs() < 0.5, "top moved: {fy2}");
        assert!((fy2 + fh2 - bot1).abs() < 0.5, "bottom stayed at {bot1}: {}", fy2 + fh2);
    }

    #[test]
    fn free_2d_crop_works_on_all_four_edges_corners_and_moves_anywhere() {
        let mut e = ed(1920, 1080);
        // start Free crop directly on a 16:9 clip
        assert!(e.choose_shape("free").is_some());
        assert_eq!(e.crop_name(), "Free");
        assert_eq!(e.frame(), (0.0, 0.0, 1600.0, 900.0));
        assert_eq!(e.cut_for("", 1920, 1080), None, "full frame cuts nothing");
        // drag top edge down by 675 px to bottom quarter (y0=4 -> y=679, so dy=675 -> fy=675, fh=225)
        assert!(e.stage_mouse("adown", 800.0, 4.0));
        assert!(e.stage_mouse("move", 800.0, 679.0));
        e.stage_mouse("up", 800.0, 679.0);
        let (_, fy, _, fh) = e.frame();
        assert!((fy - 675.0).abs() < 0.5 && (fh - 225.0).abs() < 0.5, "{:?}", e.frame());
        // drag left and right edges inward to a very narrow ~1.24:5.593 strip (w = 50px, h = 225px -> ratio 0.222)
        assert!(e.stage_mouse("adown", 4.0, 780.0));
        assert!(e.stage_mouse("move", 1004.0, 780.0));
        e.stage_mouse("up", 1004.0, 780.0);
        assert!(e.stage_mouse("adown", 1596.0, 780.0));
        assert!(e.stage_mouse("move", 1046.0, 780.0));
        e.stage_mouse("up", 1046.0, 780.0);
        let (fx, fy, fw, fh) = e.frame();
        assert!((fx - 1000.0).abs() < 1.0 && (fy - 675.0).abs() < 1.0 && (fw - 50.0).abs() < 1.0 && (fh - 225.0).abs() < 1.0, "{:?}", e.frame());
        assert_eq!(e.crop_name(), "1:4.5");
        let cut = e.cut_for("", 1920, 1080).unwrap();
        assert_eq!(cut.filter(1920, 1080), "crop=60:270:1200:810");
        // drag the interior of the box awkwardly into the middle of the screen (moves both X and Y!)
        assert!(e.stage_mouse("adown", fx + fw / 2.0, fy + fh / 2.0));
        assert!(e.stage_mouse("move", fx + fw / 2.0 - 300.0, fy + fh / 2.0 - 350.0));
        e.stage_mouse("up", fx + fw / 2.0 - 300.0, fy + fh / 2.0 - 350.0);
        let (mx, my, mw, mh) = e.frame();
        assert!((mx - 700.0).abs() < 1.0 && (my - 325.0).abs() < 1.0 && (mw - 50.0).abs() < 1.0 && (mh - 225.0).abs() < 1.0, "{:?}", e.frame());
        // grab the bottom-right corner to resize both axes together
        assert!(e.stage_mouse("adown", mx + mw, my + mh));
        assert!(e.stage_mouse("move", mx + mw + 200.0, my + mh + 100.0));
        e.stage_mouse("up", mx + mw + 200.0, my + mh + 100.0);
        let (cx, cy, cw, ch) = e.frame();
        assert!((cx - mx).abs() < 1.0 && (cy - my).abs() < 1.0, "top-left stayed anchored");
        assert!((cw - 250.0).abs() < 1.0 && (ch - 325.0).abs() < 1.0);
        // persists across save/load and clears cleanly on Original
        assert_eq!(Proj::from_state(&e.p.state_json(), 20.0), e.p);
        e.choose_shape("");
        assert!(e.crop_box().is_none() && e.cut_shape().is_none());
    }

    #[test]
    fn edge_drag_snaps_to_presets_and_guides_and_respects_webcam() {
        let mut e = ed(1920, 1080);
        e.choose_shape("4:3");
        // 4:3 on 1600x900: w=1200, left=200, right=1400. Drag right edge near 1:1 (left=200, right=1100 -> w=900)
        assert!(e.stage_mouse("down", 1400.0, 450.0));
        assert!(e.stage_mouse("move", 1102.0, 450.0));
        assert_eq!(e.cut_shape(), Some(Shape { w: 1.0, h: 1.0 }), "snapped softly to 1:1");
        assert!((e.frame().0 - 200.0).abs() < 0.5);
        // drag right edge near the picture's middle (x=800) -> snaps to guide at 800
        assert!(e.stage_mouse("move", 803.0, 450.0));
        assert_eq!(e.guides, vec![(true, 800.0)]);
        assert!((e.frame().0 + e.frame().2 - 800.0).abs() < 0.5);
        assert!(e.stage_mouse("up", 803.0, 450.0));
        assert!(e.guides.is_empty());
        // dragging the top edge of a 1:1 frame transitions smoothly into a 2D box (y0=3 -> y=303, dy=300)
        e.choose_shape("1:1");
        let (x_before, _, w_before, _) = e.frame();
        assert!(e.stage_mouse("adown", x_before + w_before / 2.0, 3.0));
        assert!(e.stage_mouse("move", x_before + w_before / 2.0, 303.0));
        e.stage_mouse("up", x_before + w_before / 2.0, 303.0);
        assert!(e.crop_box().is_some());
        let (fx, fy, fw, fh) = e.frame();
        assert!((fx - x_before).abs() < 0.5 && (fw - 900.0).abs() < 0.5 && (fy - 300.0).abs() < 0.5 && (fh - 600.0).abs() < 0.5, "{:?}", e.frame());
        // webcam on top (9:16): edge drag is disabled so the frame stays 9:16
        e.choose_shape("9:16");
        e.set_cam(crate::ed_cam::Cam::default());
        let f = e.crop_px().unwrap();
        assert!(e.stage_mouse("down", f.0 + f.2, 450.0));
        assert!(e.stage_mouse("move", f.0 + f.2 + 80.0, 450.0));
        assert!(e.tall(), "webcam-on-top frame moves rather than resizing");
    }
}
