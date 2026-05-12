//! Picovoice Porcupine wake word (Windows): loads `libpv_porcupine.dll` and the modern C API
//! (`pv_porcupine_init` with access key). Model and keyword files live under `resources/` next to the exe.

use std::ffi::CString;
use std::os::raw::c_char;
use std::path::PathBuf;
use std::ptr;

use libloading::Library;
use once_cell::sync::OnceCell;

use crate::config;
use crate::APP_DIR;
use crate::DB;

type PvStatus = u32;

type PvPorcupineInit = unsafe extern "C" fn(
    access_key: *const c_char,
    model_path: *const c_char,
    device: *const c_char,
    num_keywords: i32,
    keyword_paths: *const *const c_char,
    sensitivities: *const f32,
    object: *mut *mut PorcupineObject,
) -> PvStatus;

type PvPorcupineProcess =
    unsafe extern "C" fn(object: *mut PorcupineObject, pcm: *const i16, keyword_index: *mut i32)
        -> PvStatus;

type PvPorcupineDelete = unsafe extern "C" fn(object: *mut PorcupineObject);
type PvPorcupineFrameLength = unsafe extern "C" fn() -> i32;

#[repr(C)]
struct PorcupineObject {
    _private: [u8; 0],
}

struct PorcupineState {
    _library: Library,
    delete_fn: PvPorcupineDelete,
    process_fn: PvPorcupineProcess,
    object: *mut PorcupineObject,
    frame_len: usize,
    pending: Vec<i16>,
}

impl Drop for PorcupineState {
    fn drop(&mut self) {
        if !self.object.is_null() {
            unsafe {
                (self.delete_fn)(self.object);
            }
            self.object = ptr::null_mut();
        }
    }
}

unsafe impl Send for PorcupineState {}

static PORCUPINE: OnceCell<std::sync::Mutex<PorcupineState>> = OnceCell::new();

#[cfg(windows)]
fn dll_candidates() -> Vec<PathBuf> {
    vec![
        APP_DIR.join("libpv_porcupine.dll"),
        APP_DIR.join("resources/picovoice/lib/windows/amd64/libpv_porcupine.dll"),
    ]
}

#[cfg(windows)]
fn load_library() -> Result<Library, String> {
    for p in dll_candidates() {
        if p.is_file() {
            return unsafe { Library::new(&p) }.map_err(|e| {
                format!(
                    "Failed to load Porcupine DLL from {}: {}",
                    p.display(),
                    e
                )
            });
        }
    }
    Err(format!(
        "libpv_porcupine.dll not found. Expected one of: {}",
        dll_candidates()
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

#[cfg(windows)]
unsafe fn load_fn<T>(lib: &Library, name: &[u8]) -> Result<T, String>
where
    T: Copy,
{
    let sym: libloading::Symbol<T> = lib
        .get(name)
        .map_err(|e| format!("Missing symbol {}: {}", String::from_utf8_lossy(name), e))?;
    Ok(*sym)
}

#[cfg(not(windows))]
pub fn init() -> Result<(), ()> {
    error!("Porcupine wake word is only supported on Windows.");
    Err(())
}

#[cfg(not(windows))]
pub fn data_callback(_frame_buffer: &[i16]) -> Option<i32> {
    None
}

#[cfg(windows)]
pub fn init() -> Result<(), ()> {
    if PORCUPINE.get().is_some() {
        return Ok(());
    }

    let access_key = DB.get().unwrap().read().api_keys.picovoice.clone();
    if access_key.trim().is_empty() {
        warn!("Picovoice API key is not set.");
        return Err(());
    }

    let keyword_path = APP_DIR
        .join(config::KEYWORDS_PATH)
        .join(config::DEFAULT_KEYWORD);
    let model_path = APP_DIR
        .join("resources/picovoice")
        .join(config::PORCUPINE_MODEL_FILE);

    if !keyword_path.is_file() {
        error!(
            "Porcupine keyword file missing: {}",
            keyword_path.display()
        );
        return Err(());
    }
    if !model_path.is_file() {
        error!("Porcupine model file missing: {}", model_path.display());
        return Err(());
    }

    let keyword_s = keyword_path.to_string_lossy().into_owned();
    let model_s = model_path.to_string_lossy().into_owned();

    let lib = match load_library() {
        Ok(l) => l,
        Err(e) => {
            error!("{}", e);
            return Err(());
        }
    };

    let init_fn: PvPorcupineInit = match unsafe { load_fn(&lib, b"pv_porcupine_init") } {
        Ok(f) => f,
        Err(e) => {
            error!("{}", e);
            return Err(());
        }
    };
    let delete_fn: PvPorcupineDelete = match unsafe { load_fn(&lib, b"pv_porcupine_delete") } {
        Ok(f) => f,
        Err(e) => {
            error!("{}", e);
            return Err(());
        }
    };
    let process_fn: PvPorcupineProcess = match unsafe { load_fn(&lib, b"pv_porcupine_process") } {
        Ok(f) => f,
        Err(e) => {
            error!("{}", e);
            return Err(());
        }
    };
    let frame_len_fn: PvPorcupineFrameLength =
        match unsafe { load_fn(&lib, b"pv_porcupine_frame_length") } {
            Ok(f) => f,
            Err(e) => {
                error!("{}", e);
                return Err(());
            }
        };

    let access_key_c = CString::new(access_key.trim().as_bytes()).map_err(|_| ())?;
    let model_c = CString::new(model_s.as_bytes()).map_err(|_| ())?;
    let device_c = CString::new("cpu").map_err(|_| ())?;
    let keyword_c = CString::new(keyword_s.as_bytes()).map_err(|_| ())?;

    let keyword_ptr = keyword_c.as_ptr();
    let sensitivities = [config::DEFAULT_SENSITIVITY];
    let mut object: *mut PorcupineObject = ptr::null_mut();

    let status = unsafe {
        init_fn(
            access_key_c.as_ptr(),
            model_c.as_ptr(),
            device_c.as_ptr(),
            1,
            &keyword_ptr,
            sensitivities.as_ptr(),
            &mut object,
        )
    };

    if status != 0 || object.is_null() {
        error!(
            "pv_porcupine_init failed with status {} (check Picovoice access key and file paths).",
            status
        );
        return Err(());
    }

    let frame_len = unsafe { frame_len_fn() };
    if frame_len <= 0 {
        error!("Invalid Porcupine frame length: {}", frame_len);
        unsafe { delete_fn(object) };
        return Err(());
    }

    info!(
        "Porcupine initialized (frame length {} samples). Keyword: {}",
        frame_len,
        keyword_path.display()
    );

    let state = PorcupineState {
        _library: lib,
        delete_fn,
        process_fn,
        object,
        frame_len: frame_len as usize,
        pending: Vec::new(),
    };

    let _ = PORCUPINE.set(std::sync::Mutex::new(state));
    Ok(())
}

#[cfg(windows)]
pub fn data_callback(frame_buffer: &[i16]) -> Option<i32> {
    let mut guard = PORCUPINE.get()?.lock().ok()?;

    guard.pending.extend_from_slice(frame_buffer);

    let fl = guard.frame_len;
    while guard.pending.len() >= fl {
        let frame: Vec<i16> = guard.pending.drain(..fl).collect();
        let mut keyword_index: i32 = -1;
        let st = unsafe {
            (guard.process_fn)(guard.object, frame.as_ptr(), &mut keyword_index)
        };
        if st != 0 {
            return None;
        }
        if keyword_index >= 0 {
            return Some(keyword_index);
        }
    }
    None
}
