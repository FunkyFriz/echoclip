//! Tests for encshut.rs with a made-up graphics encoder: like NVIDIA's it works on a thread of its own and says through events how far it is.
//! It notices when its work still runs and the encoder is shut down or gone, which is where the real one crashed. Runs on every Windows, no
//! graphics card needed.
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use windows::core::{implement, Result, GUID, HRESULT, IUnknown, PROPVARIANT};
use windows::Win32::Foundation::{E_NOTIMPL, S_OK};
use windows::Win32::Media::MediaFoundation::*;

#[derive(Default)]
struct Seen {
    did: Mutex<Vec<(&'static str, Instant)>>,
    events: Mutex<VecDeque<i32>>,
    /// pictures it still works on
    busy: AtomicUsize,
    shut: AtomicBool,
    gone: AtomicBool,
    /// work that ran on an encoder that was shut down or gone
    crashed: AtomicUsize,
}

impl Seen {
    fn note(&self, what: &'static str) {
        self.did.lock().unwrap().push((what, Instant::now()));
    }
    fn order(&self) -> Vec<&'static str> {
        self.did.lock().unwrap().iter().map(|d| d.0).collect()
    }
    fn at(&self, what: &str) -> Instant {
        self.did.lock().unwrap().iter().find(|d| d.0 == what).unwrap_or_else(|| panic!("no {what}")).1
    }
    fn wait_gone(&self) {
        let t = Instant::now();
        while !self.gone.load(SeqCst) {
            assert!(t.elapsed() < Duration::from_secs(8), "it is never let go of: {:?}", self.order());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[implement(IMFTransform, IMFMediaEventGenerator, IMFShutdown)]
struct Fake {
    seen: Arc<Seen>,
    /// says that it's done when it is asked to finish
    answers: bool,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.seen.note("gone");
        self.seen.gone.store(true, SeqCst);
    }
}

const WORK: Duration = Duration::from_millis(40);

impl IMFTransform_Impl for Fake_Impl {
    fn ProcessInput(&self, _: u32, _: Option<&IMFSample>, _: u32) -> Result<()> {
        let s = self.seen.clone();
        s.busy.fetch_add(1, SeqCst);
        std::thread::spawn(move || {
            std::thread::sleep(WORK);
            if s.shut.load(SeqCst) || s.gone.load(SeqCst) {
                s.crashed.fetch_add(1, SeqCst);
            }
            s.events.lock().unwrap().extend([METransformNeedInput.0, METransformHaveOutput.0]);
            s.busy.fetch_sub(1, SeqCst);
        });
        Ok(())
    }
    fn ProcessMessage(&self, m: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        match m {
            MFT_MESSAGE_NOTIFY_END_OF_STREAM => self.seen.note("end"),
            MFT_MESSAGE_COMMAND_FLUSH => self.seen.note("flush"),
            MFT_MESSAGE_COMMAND_DRAIN => {
                self.seen.note("drain");
                let (s, answers) = (self.seen.clone(), self.answers);
                std::thread::spawn(move || {
                    while s.busy.load(SeqCst) > 0 {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    if answers {
                        s.events.lock().unwrap().push_back(METransformDrainComplete.0);
                    }
                    // the last bit of such a work item runs after it has said that it's done
                    std::thread::sleep(Duration::from_millis(200));
                    if s.gone.load(SeqCst) {
                        s.crashed.fetch_add(1, SeqCst);
                    }
                });
            }
            _ => {}
        }
        Ok(())
    }
    fn ProcessOutput(&self, _: u32, _: u32, _: *mut MFT_OUTPUT_DATA_BUFFER, _: *mut u32) -> Result<()> {
        self.seen.note("output");
        Ok(())
    }
    fn GetStreamLimits(&self, _: *mut u32, _: *mut u32, _: *mut u32, _: *mut u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetStreamCount(&self, _: *mut u32, _: *mut u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetStreamIDs(&self, _: u32, _: *mut u32, _: u32, _: *mut u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetInputStreamInfo(&self, _: u32, _: *mut MFT_INPUT_STREAM_INFO) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetOutputStreamInfo(&self, _: u32) -> Result<MFT_OUTPUT_STREAM_INFO> { Err(E_NOTIMPL.into()) }
    fn GetAttributes(&self) -> Result<IMFAttributes> { Err(E_NOTIMPL.into()) }
    fn GetInputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> { Err(E_NOTIMPL.into()) }
    fn GetOutputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> { Err(E_NOTIMPL.into()) }
    fn DeleteInputStream(&self, _: u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn AddInputStreams(&self, _: u32, _: *const u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetInputAvailableType(&self, _: u32, _: u32) -> Result<IMFMediaType> { Err(E_NOTIMPL.into()) }
    fn GetOutputAvailableType(&self, _: u32, _: u32) -> Result<IMFMediaType> { Err(E_NOTIMPL.into()) }
    fn SetInputType(&self, _: u32, _: Option<&IMFMediaType>, _: u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn SetOutputType(&self, _: u32, _: Option<&IMFMediaType>, _: u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetInputCurrentType(&self, _: u32) -> Result<IMFMediaType> { Err(E_NOTIMPL.into()) }
    fn GetOutputCurrentType(&self, _: u32) -> Result<IMFMediaType> { Err(E_NOTIMPL.into()) }
    fn GetInputStatus(&self, _: u32) -> Result<u32> { Err(E_NOTIMPL.into()) }
    fn GetOutputStatus(&self) -> Result<u32> { Err(E_NOTIMPL.into()) }
    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn ProcessEvent(&self, _: u32, _: Option<&IMFMediaEvent>) -> Result<()> { Err(E_NOTIMPL.into()) }
}

impl IMFMediaEventGenerator_Impl for Fake_Impl {
    fn GetEvent(&self, flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
        assert_eq!(flags, MF_EVENT_FLAG_NO_WAIT, "waiting here could take forever");
        let kind = self.seen.events.lock().unwrap().pop_front().ok_or(MF_E_NO_EVENTS_AVAILABLE)?;
        // SAFETY: makes an event out of plain values.
        unsafe { MFCreateMediaEvent(kind as u32, &GUID::zeroed(), S_OK, None) }
    }
    fn BeginGetEvent(&self, _: Option<&IMFAsyncCallback>, _: Option<&IUnknown>) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn EndGetEvent(&self, _: Option<&IMFAsyncResult>) -> Result<IMFMediaEvent> { Err(E_NOTIMPL.into()) }
    fn QueueEvent(&self, _: u32, _: *const GUID, _: HRESULT, _: *const PROPVARIANT) -> Result<()> { Err(E_NOTIMPL.into()) }
}

impl IMFShutdown_Impl for Fake_Impl {
    fn Shutdown(&self) -> Result<()> {
        self.seen.note("shutdown");
        self.seen.shut.store(true, SeqCst);
        Ok(())
    }
    fn GetShutdownStatus(&self) -> Result<MFSHUTDOWN_STATUS> { Err(E_NOTIMPL.into()) }
}

/// An encoder that gets `pictures` and is let go of at once, the way the recorder does. -> what it saw, and how long the recorder was held up
fn one(nvidia: bool, answers: bool, pictures: u32) -> (Arc<Seen>, Duration) {
    let seen = Arc::new(Seen::default());
    let mft: IMFTransform = Fake { seen: seen.clone(), answers }.into();
    let end = Ender::new(mft.clone(), nvidia, |l| println!("{l}"));
    for _ in 0..pictures {
        end.fed();
        // SAFETY: a call on my own encoder.
        unsafe { mft.ProcessInput(0, None, 0) }.unwrap();
    }
    let t = Instant::now();
    drop(end);
    drop(mft);
    (seen, t.elapsed())
}

/// one test for all of it: the kept encoders are counted for the whole program
#[test]
fn an_encoder_that_still_works_is_not_pulled_away() {
    // the way it was, on the same encoder: this is the crash
    let (s, _) = one(false, true, 1);
    assert_eq!(s.order(), ["end", "flush", "shutdown", "gone"], "all of it before the recorder goes on");
    std::thread::sleep(WORK * 3);
    assert_eq!(s.crashed.load(SeqCst), 1, "the made-up encoder notices it");

    // NVIDIA's finishes both pictures, and the recorder doesn't wait for it
    let (s, held) = one(true, true, 2);
    assert!(held < Duration::from_millis(30), "{held:?}");
    s.wait_gone();
    assert_eq!(s.order(), ["end", "drain", "output", "output", "shutdown", "gone"]);
    assert!(s.at("gone") - s.at("shutdown") >= KEEP - Duration::from_millis(50));
    assert_eq!(s.crashed.load(SeqCst), 0);

    // one that never got a picture isn't asked to finish, one that doesn't answer isn't waited for
    let (s, _) = one(true, true, 0);
    s.wait_gone();
    assert_eq!(s.order(), ["end", "flush", "shutdown", "gone"]);
    let (s, _) = one(true, false, 1);
    s.wait_gone();
    assert_eq!(s.order(), ["end", "drain", "output", "flush", "shutdown", "gone"]);
    let took = s.at("flush") - s.at("drain");
    assert!((FINISH..FINISH * 3).contains(&took), "{took:?}");

    // a setting that is changed again and again: they don't pile up, and each one finishes its picture first
    let t = Instant::now();
    let all: Vec<_> = (0..12).map(|_| { std::thread::sleep(Duration::from_millis(60)); one(true, true, 1).0 }).collect();
    let there = all.iter().filter(|s| !s.gone.load(SeqCst)).count();
    assert!(there <= 5, "{there} at the same time");
    all.iter().for_each(|s| s.wait_gone());
    assert!(t.elapsed() < Duration::from_secs(6));
    assert!(all.iter().all(|s| s.order() == ["end", "drain", "output", "shutdown", "gone"]));

    // the graphics card has no room for a new one while the old one is kept: it goes at once, and the new one starts
    let (s, _) = one(true, true, 1);
    let t = Instant::now();
    let r = make(|| if s.gone.load(SeqCst) { Ok(()) } else { Err("no room".into()) }); // English for everybody
    assert!(r.is_ok() && t.elapsed() < Duration::from_millis(700), "{:?} after {:?}", r, t.elapsed());

    // both switches
    DRAIN_OFF.store(true, SeqCst);
    assert_eq!(one(true, true, 1).0.order(), ["end", "flush", "shutdown", "gone"]);
    OFF.store(true, SeqCst);
    assert_eq!(one(true, true, 1).0.order(), ["gone"]);
}
