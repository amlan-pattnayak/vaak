//! Windows playback for vaak's synthesized audio cues.
//!
//! Uses in-memory 44.1 kHz 16-bit mono PCM WAV buffers from `vaak_core::sound` played
//! asynchronously via Windows `winmm::PlaySoundW(SND_MEMORY | SND_ASYNC | SND_NODEFAULT)`.

pub use vaak_core::sound::{wav_for, SoundCue};

/// Plays a soft non-blocking cue on Windows. No-op on non-Windows targets.
pub fn play(cue: SoundCue) {
    let wav = wav_for(cue);
    #[cfg(windows)]
    {
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_MEMORY: u32 = 0x0004;

        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(
                psz_sound: *const u8,
                hmod: *mut core::ffi::c_void,
                fdw_sound: u32,
            ) -> i32;
        }

        // SAFETY: `wav` is `'static` (stored in a process-lifetime OnceLock), so its address
        // remains valid and immutable for the entire duration of asynchronous PlaySoundW playback.
        unsafe {
            let _ = PlaySoundW(
                wav.as_ptr(),
                core::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = wav;
    }
}
