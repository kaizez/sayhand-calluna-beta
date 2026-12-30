//! Speech written down by Windows itself, on this PC: the desktop recognizer (SAPI 5), run inside this program and fed with the recording.
//! No key, no account, and nothing of the sound goes anywhere. `Windows.Media.SpeechRecognition` is not used on purpose: its free dictation
//! is a service of Microsoft on the internet.
//!
//! Nothing here depends on the rest of the program, so the part for other systems can be tested on its own:
//! `rustc --edition 2024 --test src/local_speech.rs`.

/// Every reason why this cannot be used begins like this, so that the user is told all of it and nothing else is tried instead.
pub const UNAVAILABLE: &str = "Windows 本机识别不可用 / Windows local speech unavailable";

fn unavailable(why: &str) -> String {
    format!("{UNAVAILABLE} - {why}")
}

/// Whether there is a recognizer that can take dictation. Err: why not.
pub fn check() -> Result<(), String> {
    system::check().map_err(|e| unavailable(&e))
}

/// The words in a recording of one channel with so many samples a second. It blocks until all of it has been listened to.
pub fn recognize(sound: &[i16], rate: u32) -> Result<String, String> {
    system::recognize(sound, rate).map_err(|e| unavailable(&e))
}

#[cfg(not(windows))]
mod system {
    const WHY: &str = "只支持 Windows / only on Windows";

    pub fn check() -> Result<(), String> {
        Err(WHY.into())
    }

    pub fn recognize(_: &[i16], _: u32) -> Result<String, String> {
        Err(WHY.into())
    }
}

#[cfg(windows)]
mod system {
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::WAVEFORMATEX;
    use windows::Win32::Media::Speech::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use windows::core::{GUID, Interface, PCWSTR, PWSTR};

    /// SPDFID_WaveFormatEx of sapi.h: the format is described by a WAVEFORMATEX.
    const WAVE_FORMAT: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
    /// Listening to a recording takes less time than making it did, so whatever takes this much longer is stuck.
    const PATIENCE: Duration = Duration::from_secs(30);

    /// COM for one thread of our own, which ends with the work.
    fn on_own_thread<T: Send>(work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
        std::thread::scope(|s| {
            let done = s.spawn(move || {
                unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(|e| code("COM", &e))?;
                // everything the work has made is gone again when it returns
                let done = work();
                unsafe { CoUninitialize() };
                done
            });
            done.join().unwrap_or_else(|_| Err("内部错误 / internal error".into()))
        })
    }

    /// Only the number: the words of Windows for it could be taken for trouble with the network.
    fn code(what: &str, e: &windows::core::Error) -> String {
        format!("{what} 0x{:08X}", e.code().0 as u32)
    }

    /// A recognizer of our own that can take dictation, not yet listening to anything.
    struct Ready {
        recognizer: ISpRecognizer,
        context: ISpRecoContext,
        grammar: ISpRecoGrammar,
    }

    /// `input`: what it listens to. None: nothing, only to see whether all of it is there.
    unsafe fn ready(input: Option<&ISpStream>) -> Result<Ready, String> {
        const NONE: &str = "没有安装语音识别组件，请在 Windows 语言设置里添加语音识别 / no speech recognizer: add speech recognition for your language in Windows settings";
        unsafe {
            let recognizer: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL).map_err(|e| format!("{NONE} ({})", code("SAPI", &e)))?;
            if let Some(input) = input {
                recognizer.SetInput(input, true).map_err(|e| code("SetInput", &e))?;
            }
            let context = recognizer.CreateRecoContext().map_err(|e| format!("{NONE} ({})", code("CreateRecoContext", &e)))?;
            let grammar = context.CreateGrammar(0).map_err(|e| code("CreateGrammar", &e))?;
            grammar.LoadDictation(PCWSTR::null(), SPLO_STATIC).map_err(|e| format!("识别器不支持听写 / this recognizer cannot take dictation ({})", code("LoadDictation", &e)))?;
            Ok(Ready { recognizer, context, grammar })
        }
    }

    pub fn check() -> Result<(), String> {
        on_own_thread(|| unsafe { ready(None).map(drop) })
    }

    pub fn recognize(sound: &[i16], rate: u32) -> Result<String, String> {
        // the last word is only finished with something after it
        let bytes: Vec<u8> = sound.iter().copied().chain(std::iter::repeat_n(0, rate as usize / 2)).flat_map(i16::to_le_bytes).collect();
        let longest = PATIENCE + Duration::from_secs(sound.len() as u64 / rate as u64);
        on_own_thread(move || unsafe { listen(&bytes, rate, longest) })
    }

    unsafe fn listen(bytes: &[u8], rate: u32, longest: Duration) -> Result<String, String> {
        unsafe {
            let memory = SHCreateMemStream(Some(bytes)).ok_or("内存不足 / out of memory")?;
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL).map_err(|e| code("SpStream", &e))?;
            // plain samples, one channel
            let format = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            stream.SetBaseStream(&memory, &WAVE_FORMAT, &format).map_err(|e| code("SetBaseStream", &e))?;
            let r = ready(Some(&stream))?;
            r.context.SetNotifyWin32Event().map_err(|e| code("SetNotifyWin32Event", &e))?;
            // SPFEI of sapi.h: two of the bits must always be set
            let wanted = |e: SPEVENTENUM| 1u64 << e.0;
            let events = wanted(SPEI_RECOGNITION) | wanted(SPEI_END_SR_STREAM) | wanted(SPEI_RESERVED1) | wanted(SPEI_RESERVED2);
            r.context.SetInterest(events, events).map_err(|e| code("SetInterest", &e))?;
            r.grammar.SetDictationState(SPRS_ACTIVE).map_err(|e| code("SetDictationState", &e))?;
            r.recognizer.SetRecoState(SPRST_ACTIVE_ALWAYS).map_err(|e| code("SetRecoState", &e))?;
            let words = gather(&r.context, Instant::now() + longest);
            let _ = r.recognizer.SetRecoState(SPRST_INACTIVE);
            words
        }
    }

    /// Everything that is recognized until the recording is at its end.
    unsafe fn gather(context: &ISpRecoContext, until: Instant) -> Result<String, String> {
        let mut words = String::new();
        while Instant::now() < until {
            unsafe {
                // coming back with nothing is no error
                context.WaitForNotifyEvent(100).map_err(|e| code("WaitForNotifyEvent", &e))?;
                loop {
                    let (mut event, mut got) = (SPEVENT::default(), 0);
                    context.GetEvents(1, &mut event, &mut got).map_err(|e| code("GetEvents", &e))?;
                    if got == 0 {
                        break;
                    }
                    // the lower half is which event it is
                    let what = SPEVENTENUM(event._bitfield & 0xffff);
                    if what == SPEI_END_SR_STREAM {
                        return Ok(words.trim().into());
                    }
                    if what == SPEI_RECOGNITION && event.lParam.0 != 0 {
                        // the event hands over its reference, which is let go of with this
                        let result = ISpRecoResult::from_raw(event.lParam.0 as *mut _);
                        add(&mut words, &result)?;
                    }
                }
            }
        }
        Err("识别没有结束 / recognition did not finish".into())
    }

    unsafe fn add(words: &mut String, result: &ISpRecoResult) -> Result<(), String> {
        unsafe {
            let mut text = PWSTR::null();
            // -1: the whole phrase
            result.GetText(u32::MAX, u32::MAX, true, &mut text, None).map_err(|e| code("GetText", &e))?;
            if text.is_null() {
                return Ok(());
            }
            let said = text.to_string();
            CoTaskMemFree(Some(text.0 as *const _));
            let said = said.map_err(|_| "无法读取结果 / unreadable result")?;
            // only between words of letters there has to be a space
            if words.chars().last().is_some_and(|c| c.is_ascii()) && said.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                words.push(' ');
            }
            words.push_str(&said);
            Ok(())
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn elsewhere_it_says_why_it_cannot_be_used() {
        for e in [check().unwrap_err(), recognize(&[0; 160], 16000).unwrap_err()] {
            assert!(e.starts_with(UNAVAILABLE) && e.contains("only on Windows"), "{e}");
        }
    }
}
