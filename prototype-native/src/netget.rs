//! Loads a big file (an update, a clip) to the disk. A connection that stops goes on where it broke off instead of from the start:
//! an update is 130 MB. No window code in here; whoever wants to show how far it is gets told.
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, RANGE};

/// so long without a single byte = that connection is dead
pub const QUIET: Duration = Duration::from_secs(20);
/// tries in a row that brought nothing
const EMPTY_TRIES: u32 = 3;
const TRIES: u32 = 20;

/// "bytes 100-199/200" -> (100, 200)
fn range(h: &str) -> Option<(u64, u64)> {
    let (part, all) = h.strip_prefix("bytes ")?.split_once('/')?;
    Some((part.split_once('-')?.0.parse().ok()?, all.parse().ok()?))
}

struct Got {
    have: u64,
    /// the server's mark of this very file: the rest of another one must not be put behind it
    mark: Option<String>,
}

/// `Err((why, over))`: over = asking again brings nothing
fn go(c: &Client, url: &str, f: &mut std::fs::File, g: &mut Got, on: &mut dyn FnMut(u64, u64)) -> Result<u64, (String, bool)> {
    let mut ask = c.get(url);
    match &g.mark {
        Some(m) if g.have > 0 => ask = ask.header(RANGE, format!("bytes={}-", g.have)).header(IF_RANGE, m),
        _ => g.have = 0,
    }
    let mut r = ask.send().map_err(|e| (crate::lib_net::describe(e), false))?;
    let code = r.status().as_u16();
    if !r.status().is_success() {
        return Err((format!("{url} answered {code}"), code / 100 == 4));
    }
    let head = |n| r.headers().get(n).and_then(|v| v.to_str().ok());
    let all = match (code, head(CONTENT_RANGE).and_then(range)) {
        // the mark is compared here too: GitHub sends the rest of a new file as well, whatever IF_RANGE says (tried 27 Dec 2026)
        (206, Some((from, all))) if from == g.have && head(ETAG) == g.mark.as_deref() => all,
        (206, _) => {
            g.mark = None;
            return Err((format!("{url} sent another part than asked for"), false));
        }
        // the whole file again: another one by now, or a server that can't send parts
        _ => {
            g.have = 0;
            // a weak mark ("W/...") doesn't promise the same bytes
            g.mark = head(ETAG).filter(|m| m.starts_with('"')).map(String::from);
            r.content_length().unwrap_or(0)
        }
    };
    let disk = |e: std::io::Error| (e.to_string(), true);
    f.set_len(g.have).map_err(disk)?;
    f.seek(SeekFrom::Start(g.have)).map_err(disk)?;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = r.read(&mut buf).map_err(|e| (format!("download of {url} broke off: {e}"), false))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(disk)?;
        g.have += n as u64;
        on(g.have, all);
    }
    if all > 0 && g.have != all {
        return Err((format!("download of {url} broke off: {} of {all} bytes", g.have), false));
    }
    Ok(g.have)
}

/// Blocking. `on(so far, all of it)` comes with every piece; all = 0 when the server doesn't say. Ok = the size and how often it broke off.
pub fn to_file(c: &Client, url: &str, to: &Path, pause: Duration, on: &mut dyn FnMut(u64, u64)) -> Result<(u64, u32), String> {
    let mut f = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let mut g = Got { have: 0, mark: None };
    let (mut empty, mut last) = (0, String::new());
    for broke in 0..TRIES {
        let before = g.have;
        match go(c, url, &mut f, &mut g, on) {
            Ok(n) => return Ok((n, broke)),
            Err((e, true)) => return Err(e),
            Err((e, _)) => last = e,
        }
        // without a mark the next try starts over, so what came doesn't count
        empty = if g.have > before && g.mark.is_some() { 0 } else { empty + 1 };
        if empty >= EMPTY_TRIES {
            break;
        }
        std::thread::sleep(pause);
    }
    Err(last)
}

/// "131 MB in 74 s (1.8 MB/s)", for the log
pub fn took(bytes: u64, since: Instant, broke: u32) -> String {
    let (mb, s) = (bytes as f64 / 1048576.0, since.elapsed().as_secs_f64().max(0.1));
    let again = if broke > 0 { format!(", the connection broke off {broke} times") } else { String::new() };
    format!("{mb:.0} MB in {s:.0} s ({:.1} MB/s){again}", mb / s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    /// a server on this PC; `answer(n, from)` = the head and the bytes of answer n, which then hangs up. Returns what was asked for.
    fn serve(answer: impl Fn(usize, Option<u64>) -> (String, Vec<u8>) + Send + 'static) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Option<u64>>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/f", l.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for (n, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut from = None;
                for line in BufReader::new(s.try_clone().unwrap()).lines() {
                    let line = line.unwrap().to_lowercase();
                    if let Some(x) = line.strip_prefix("range: bytes=") {
                        from = x.trim_end_matches('-').parse().ok();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                seen.lock().unwrap().push(from);
                let (head, body) = answer(n, from);
                let _ = s.write_all(format!("HTTP/1.1 {head}\r\nconnection: close\r\n\r\n").as_bytes()).and_then(|_| s.write_all(&body));
            }
        });
        (url, asked)
    }
    fn load(url: &str, name: &str) -> (Result<(u64, u32), String>, Vec<u8>, (u64, u64)) {
        let f = std::env::temp_dir().join(format!("echo-netget-{}-{name}", std::process::id()));
        let mut last = (0, 0);
        let c = crate::lib_net::client(Some(Duration::from_secs(5))).unwrap();
        let r = to_file(&c, url, &f, Duration::from_millis(5), &mut |a, b| last = (a, b));
        let b = std::fs::read(&f).unwrap_or_default();
        let _ = std::fs::remove_file(&f);
        (r, b, last)
    }
    fn file() -> Vec<u8> {
        (0..300_000u32).map(|i| (i % 251) as u8).collect()
    }

    /// it broke off five times: every time it went on from there, and the file is right
    #[test]
    fn a_broken_download_goes_on_where_it_stopped() {
        let (url, asked) = serve(|_, from| {
            let (b, at) = (file(), from.unwrap_or(0) as usize);
            let piece = b[at..(at + 50_000).min(b.len())].to_vec();
            let head = if at == 0 { "200 OK".into() } else { format!("206 Partial Content\r\ncontent-range: bytes {at}-{}/{}", b.len() - 1, b.len()) };
            (format!("{head}\r\netag: \"a\"\r\ncontent-length: {}", b.len() - at), piece)
        });
        let (r, b, last) = load(&url, "on");
        assert_eq!(r, Ok((300_000, 5)));
        assert!(b == file());
        assert_eq!(last, (300_000, 300_000));
        assert_eq!(*asked.lock().unwrap(), [None, Some(50_000), Some(100_000), Some(150_000), Some(200_000), Some(250_000)]);
    }

    /// another file by now (the server sends all of it), and a server without a mark: from the start, never two files in one
    #[test]
    fn another_file_starts_over() {
        for mark in ["etag: \"new\"\r\n", ""] {
            let (url, _) = serve(move |n, _| if n == 0 { (format!("200 OK\r\n{mark}content-length: 9000"), vec![7; 4000]) } else { (format!("200 OK\r\n{mark}content-length: 300000"), file()) });
            let (r, b, _) = load(&url, if mark.is_empty() { "plain" } else { "new" });
            assert_eq!(r, Ok((300_000, 1)));
            assert!(b == file());
        }
    }

    /// GitHub's way: the rest of another file, although only the same one was asked for
    #[test]
    fn the_rest_of_another_file_is_not_taken() {
        let (url, asked) = serve(|n, from| match (n, from) {
            (0, _) => ("200 OK\r\netag: \"old\"\r\ncontent-length: 300000".into(), vec![7; 4000]),
            (_, Some(at)) => (format!("206 Partial Content\r\netag: \"new\"\r\ncontent-range: bytes {at}-299999/300000\r\ncontent-length: {}", 300_000 - at), file()[at as usize..].to_vec()),
            _ => ("200 OK\r\netag: \"new\"\r\ncontent-length: 300000".into(), file()),
        });
        let (r, b, _) = load(&url, "github");
        assert_eq!(r, Ok((300_000, 2)));
        assert!(b == file());
        assert_eq!(*asked.lock().unwrap(), [None, Some(4000), None]);
    }

    #[test]
    fn it_gives_up_when_nothing_comes() {
        let (url, asked) = serve(|_, _| ("404 Not Found\r\ncontent-length: 0".into(), vec![]));
        assert!(load(&url, "404").0.unwrap_err().ends_with("answered 404"));
        assert_eq!(asked.lock().unwrap().len(), 1);
        let (url, asked) = serve(|_, _| ("200 OK\r\netag: \"a\"\r\ncontent-length: 9".into(), vec![]));
        assert!(load(&url, "empty").0.is_err());
        assert_eq!(asked.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_range_is_read() {
        assert_eq!(range("bytes 100-199/200"), Some((100, 200)));
        assert_eq!((range("bytes 100-199/*"), range("x")), (None, None));
    }
}
