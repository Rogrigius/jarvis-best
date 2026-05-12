mod porcupine;
mod rustpotter;
mod vosk;

use once_cell::sync::OnceCell;

use crate::config::structs::WakeWordEngine;

use crate::DB;

static WAKE_WORD_ENGINE: OnceCell<WakeWordEngine> = OnceCell::new();

pub fn init() -> Result<(), String> {
    if WAKE_WORD_ENGINE.get().is_some() {
        return Ok(());
    }

    let engine = DB.get().unwrap().read().wake_word_engine;

    WAKE_WORD_ENGINE.set(engine)
        .map_err(|_| "Wake word engine already set".to_string())?;

    match engine {
        WakeWordEngine::Porcupine => {
            #[cfg(windows)]
            {
                info!("Initializing Porcupine wake-word engine.");
                porcupine::init().map_err(|_| {
                    "Failed to init Porcupine (Picovoice key, DLL, or keyword/model files)"
                        .to_string()
                })
            }
            #[cfg(not(windows))]
            {
                Err("Porcupine wake-word is only supported on Windows".to_string())
            }
        }
        WakeWordEngine::Rustpotter => {
            info!("Initializing Rustpotter wake-word engine.");
            rustpotter::init()
                .map_err(|_| "Failed to init Rustpotter".to_string())
        }
        WakeWordEngine::Vosk => {
            info!("Initializing Vosk as wake-word engine.");
            warn!("Using Vosk as wake-word engine is highly not recommended, because it's very slow for this task.");
            vosk::init()
                .map_err(|_| "Failed to init Vosk wake-word".to_string())
        }
    }
}

pub fn data_callback(frame_buffer: &[i16]) -> Option<i32> {
    match WAKE_WORD_ENGINE.get()? {
        WakeWordEngine::Porcupine => {
            #[cfg(windows)]
            {
                porcupine::data_callback(frame_buffer)
            }
            #[cfg(not(windows))]
            {
                None
            }
        }
        WakeWordEngine::Rustpotter => rustpotter::data_callback(frame_buffer),
        WakeWordEngine::Vosk => vosk::data_callback(frame_buffer),
    }
}
