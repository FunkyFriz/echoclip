//! Windows: the graphics chip the picture is worked on. Normally the one the monitor hangs on. Some have no video part at all (a
//! laptop's Radeon R7 M440, error reports of 23 Dec 2026): Echo can't shrink and convert the picture there, so every way of recording
//! failed, the processor's too, while the Intel chip next to it could do all of it.
//!
//! The proof is Windows' own answer: the device has no video part (`ID3D11VideoDevice`). Every way needs one, so a PC that lands here
//! recorded nothing before. Another chip is only taken when it gives a device and has the part itself; else the error stays the same.
//! On that chip the screen comes through Windows Graphics Capture, the only way that works across two chips. ⚠ Not run on such a laptop.
//!
//! A chip from before DirectX 11 (an ATI Mobility Radeon HD 4500 of 2008) can't record either: Windows gives it a device, but only an
//! older kind, and both the screen capture and the encoder need 11.
//!
//! When nothing worked, the error says which of the two it was (`why`): "update your graphics drivers" sent people off to change something
//! that can't help, since no driver gives a chip a video part. It stays for everything Windows didn't answer clearly: a chip that gives no
//! device, a list without the monitor's own chip, and Microsoft's software adapter, which is what a PC without a driver has.

use std::sync::atomic::{AtomicU8, Ordering};

/// what the last start found out about the chips
static FOUND: AtomicU8 = AtomicU8::new(CLEAR);
const CLEAR: u8 = 0;
/// no chip in this PC has a video part, or none has DirectX 11
#[cfg_attr(not(windows), allow(dead_code))]
const NONE_HAS: u8 = 1;
/// another chip has one, and Windows didn't give it the screen
const REFUSED: u8 = 2;

/// Windows Graphics Capture said no on the other chip
pub fn refused() {
    FOUND.store(REFUSED, Ordering::Relaxed);
}

/// why no way of recording worked, when it's the chips
pub fn why() -> Option<&'static str> {
    text(FOUND.load(Ordering::Relaxed))
}

fn text(found: u8) -> Option<&'static str> {
    match found {
        NONE_HAS => Some("Recorder failed to start: this PC's graphics chip can't record video"),
        REFUSED => Some("Recorder failed to start: your monitor's graphics chip can't record video. In Windows' graphics settings, set Echo to the other chip, then restart Echo"),
        _ => None,
    }
}

/// The monitor's chip has no video part and no other took over: is it sure that none can? `others` = the other real ones, None = it
/// gave no device; `listed` = Windows' list had the monitor's own chip in it.
#[cfg_attr(not(windows), allow(dead_code))]
fn none_can(own_maker: u32, listed: bool, others: &[Option<bool>]) -> bool {
    own_maker != SOFTWARE && listed && others.iter().all(|o| *o == Some(false))
}

/// Windows' answer for a chip that gave no device to record with: `level` = the best DirectX it does have. Some(false) = older than 11,
/// so no driver helps. None = no answer that settles it: the driver may be missing or just being replaced.
#[cfg_attr(not(windows), allow(dead_code))]
fn too_old(level: Option<i32>) -> Option<bool> {
    const DIRECTX_11: i32 = 0xb000;
    level.filter(|l| *l > 0).map(|l| l >= DIRECTX_11).filter(|modern| !modern)
}

/// Microsoft's software adapter
const SOFTWARE: u32 = 0x1414;

/// Which of `chips` (id, maker) stands in for `own`: the first other real one that has a video part. None = `own` has one itself
/// (`own_video`), or no other does.
#[cfg_attr(not(windows), allow(dead_code))]
fn pick(chips: &[((i32, u32), u32)], own: (i32, u32), own_video: bool, mut video: impl FnMut(usize) -> bool) -> Option<usize> {
    if own_video {
        return None;
    }
    (0..chips.len()).find(|&i| chips[i].0 != own && chips[i].1 != SOFTWARE && video(i))
}

#[cfg(windows)]
pub use win::{device, Chip};

#[cfg(windows)]
mod win {
    use windows::core::Interface;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_DESC1};

    pub struct Chip {
        pub device: ID3D11Device,
        pub ctx: ID3D11DeviceContext,
        pub desc: DXGI_ADAPTER_DESC1,
        /// it isn't the monitor's chip: what was wrong with that one
        pub instead: Option<String>,
    }

    fn make(chip: &IDXGIAdapter1) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
        let (mut device, mut ctx) = (None, None);
        // SAFETY: a live adapter, and two places for the results that outlive the call.
        unsafe {
            D3D11CreateDevice(
                chip,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )
        }
        .map_err(|e| format!("D3D11CreateDevice: {e}"))?; // English for everybody
        Ok((device.ok_or("no device")?, ctx.ok_or("no context")?))
    }

    /// the best DirectX a chip has, asked without anything else that could be refused
    fn level(chip: &IDXGIAdapter1) -> Option<i32> {
        let all = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_9_3, D3D_FEATURE_LEVEL_9_1];
        let mut got = D3D_FEATURE_LEVEL::default();
        // SAFETY: a live adapter, and a place for the answer that outlives the call; no device is asked for.
        unsafe {
            D3D11CreateDevice(chip, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), Some(&all), D3D11_SDK_VERSION, None, Some(&mut got), None)
        }
        .ok()?;
        Some(got.0)
    }

    /// the monitor's chip gave no device: note it when every chip here is older than DirectX 11
    fn look_for_old(own: &IDXGIAdapter1, own_desc: &DXGI_ADAPTER_DESC1) {
        if super::too_old(level(own)).is_none() {
            return;
        }
        let chips = all();
        let others: Vec<_> = chips.iter().filter(|c| id(&c.1) != id(own_desc) && c.1.VendorId != super::SOFTWARE).map(|c| super::too_old(level(&c.0))).collect();
        if super::none_can(own_desc.VendorId, chips.iter().any(|c| id(&c.1) == id(own_desc)), &others) {
            note(super::NONE_HAS);
        }
    }

    fn desc(chip: &IDXGIAdapter1) -> Result<DXGI_ADAPTER_DESC1, String> {
        // SAFETY: GetDesc1 on a live adapter.
        unsafe { chip.GetDesc1() }.map_err(|e| format!("adapter desc: {e}")) // English for everybody
    }

    fn id(d: &DXGI_ADAPTER_DESC1) -> (i32, u32) {
        (d.AdapterLuid.HighPart, d.AdapterLuid.LowPart)
    }

    fn all() -> Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)> {
        // SAFETY: DXGI calls on a factory made here.
        unsafe {
            let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return vec![] };
            (0..16).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| { let d = desc(&a).ok()?; Some((a, d)) }).collect()
        }
    }

    fn note(found: u8) {
        super::FOUND.store(found, super::Ordering::Relaxed);
    }

    /// The device to record with for a monitor on the chip `own`
    pub fn device(own: &IDXGIAdapter1, log: fn(&str)) -> Result<Chip, String> {
        note(super::CLEAR);
        let own_desc = desc(own)?;
        let (device, ctx) = make(own).inspect_err(|_| look_for_old(own, &own_desc))?;
        let missing = device.cast::<ID3D11VideoDevice>().err().map(|e| format!("ID3D11VideoDevice: {e}")); // English for everybody
        let Some(why) = missing else {
            return Ok(Chip { device, ctx, desc: own_desc, instead: None });
        };
        let chips = all();
        let ids: Vec<_> = chips.iter().map(|c| (id(&c.1), c.1.VendorId)).collect();
        let (mut made, mut answers) = (None, vec![]);
        let at = super::pick(&ids, id(&own_desc), false, |i| {
            let m = make(&chips[i].0).ok();
            let video = m.as_ref().map(|m| m.0.cast::<ID3D11VideoDevice>().is_ok());
            answers.push(video);
            made = m.filter(|_| video == Some(true));
            made.is_some()
        });
        let (Some(i), Some((device, ctx))) = (at, made) else {
            if super::none_can(own_desc.VendorId, ids.iter().any(|c| c.0 == id(&own_desc)), &answers) {
                note(super::NONE_HAS);
            }
            return Ok(Chip { device, ctx, desc: own_desc, instead: None }); // Capture::new says what is missing, as before
        };
        let name = |d: &DXGI_ADAPTER_DESC1| crate::gpucap::wide(&d.Description).trim().to_string();
        log(&format!("gpu: {} has no video part - recording with {}", name(&own_desc), name(&chips[i].1)));
        Ok(Chip { device, ctx, desc: chips[i].1, instead: Some(why) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_chip_only_when_the_monitors_has_no_video_part() {
        let (radeon, intel, soft, nvidia) = (((0, 1), 0x1002), ((0, 2), 0x8086), ((0, 3), SOFTWARE), ((0, 4), 0x10DE));
        // the laptop: Radeon without, Intel with
        assert_eq!(pick(&[radeon, intel, soft], radeon.0, false, |i| i == 1), Some(1));
        assert_eq!(pick(&[soft, nvidia, radeon, intel], radeon.0, false, |_| true), Some(1), "never the software one");
        assert_eq!(pick(&[radeon, nvidia, intel], radeon.0, false, |i| i == 2), Some(2), "the first that has one");
        // everybody else stays where they are
        assert_eq!(pick(&[radeon, intel], radeon.0, true, |_| true), None, "the monitor's chip has one");
        assert_eq!(pick(&[radeon, soft], radeon.0, false, |_| true), None, "no other chip");
        assert_eq!(pick(&[radeon, intel], radeon.0, false, |_| false), None, "the other one has none either");
        assert_eq!(pick(&[], radeon.0, false, |_| true), None);
    }

    #[test]
    fn only_a_chip_from_before_directx_11_is_too_old() {
        assert_eq!(too_old(Some(0xa100)), Some(false), "10.1: a Radeon HD 4500");
        assert_eq!(too_old(Some(0x9300)), Some(false));
        // what a driver can cause keeps the advice about drivers
        assert_eq!(too_old(Some(0xb000)), None, "it has 11, something else was refused");
        assert_eq!(too_old(Some(0xc100)), None);
        assert_eq!(too_old(None), None, "no answer at all");
        assert!(none_can(0x1002, true, &[too_old(Some(0xa000))]) && !none_can(0x1002, true, &[too_old(Some(0xb000))]));
    }

    #[test]
    fn the_error_names_the_chip_only_when_windows_answered_for_all() {
        assert!(none_can(0x1002, true, &[]), "one chip, without a video part");
        assert!(none_can(0x1002, true, &[Some(false)]));
        assert!(!none_can(0x1002, true, &[Some(false), None]), "one gave no device: its driver may be the reason");
        assert!(!none_can(0x1002, false, &[]), "Windows gave no list");
        assert!(!none_can(SOFTWARE, true, &[]), "a PC without a graphics driver: updating it is the right advice");
        assert_eq!(text(CLEAR), None);
        assert_ne!(text(NONE_HAS), text(REFUSED));
        assert!([NONE_HAS, REFUSED].iter().all(|f| text(*f).is_some_and(|t| t.starts_with("Recorder failed to start: "))));
    }
}
