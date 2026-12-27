//! Windows keeps its own copy of every program's icon. After the update that brought the fox the taskbar button still showed the old logo,
//! while the window beside it had the new one (a tester's PC, 27 Dec 2026): Echo's file was exchanged and nobody told Windows. So the first
//! start with a new picture says it, once: for Echo's file, for its shortcuts, and that the kept icons are to be read again.
use std::path::{Path, PathBuf};

/// goes up with every new picture in the program file; the picture's name is what is written down
const PICTURE: &str = "icon_told_fox";

/// Echo's own shortcuts: Start menu, desktop, pinned to the taskbar. `there` = is the file there?
fn shortcuts(roaming: &Path, home: &Path, there: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    [
        roaming.join("Microsoft/Windows/Start Menu/Programs/Echo.lnk"),
        roaming.join("Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar/Echo.lnk"),
        home.join("Desktop/Echo.lnk"),
    ]
    .into_iter()
    .filter(|f| there(f))
    .collect()
}

/// a moment after the start, on a worker
pub fn tell() {
    if !cfg!(windows) || !crate::lib_fx::once(PICTURE) {
        return;
    }
    let dir = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    let mut files = shortcuts(&dir("APPDATA"), &dir("USERPROFILE"), Path::is_file);
    files.extend(std::env::current_exe());
    #[cfg(windows)]
    windows(&files);
    crate::lib_net::log_line(&format!("icon: Windows was told about Echo's new picture ({} files)", files.len()));
}

#[cfg(windows)]
fn windows(files: &[PathBuf]) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_IDLIST, SHCNF_PATHW};
    for f in files {
        // Windows takes no "/" in these paths
        let path: Vec<u16> = f.as_os_str().encode_wide().map(|c| if c == u16::from(b'/') { u16::from(b'\\') } else { c }).chain(Some(0)).collect();
        // SAFETY: the path ends in a zero and lives until the call is back.
        unsafe { SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW, path.as_ptr().cast(), std::ptr::null()) };
    }
    // SAFETY: this message takes no paths.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shortcuts_that_are_there_are_named() {
        let (r, h) = (Path::new("r"), Path::new("h"));
        assert_eq!(shortcuts(r, h, |_| true).len(), 3);
        assert_eq!(shortcuts(r, h, |f| f.starts_with("h")), [h.join("Desktop/Echo.lnk")]);
        assert!(shortcuts(r, h, |_| false).is_empty());
    }

    /// the program file's icon is a new one: PICTURE needs a new name, or everybody's taskbar keeps the old one
    #[test]
    fn a_new_picture_gets_a_new_name() {
        let ico = include_bytes!("../echo.ico");
        assert_eq!((PICTURE, ico.len()), ("icon_told_fox", ICO));
    }
    const ICO: usize = 79313;
}
