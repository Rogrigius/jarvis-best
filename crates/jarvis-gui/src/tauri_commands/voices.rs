use jarvis_core::voices::{self, VoiceConfig};
use jarvis_core::{SOUND_DIR, config, audio};
use std::fs;

#[tauri::command]
pub fn list_voices() -> Vec<VoiceConfig> {
    voices::list_voices().to_vec()
}

#[tauri::command]
pub fn get_voice(voice_id: String) -> Option<VoiceConfig> {
    voices::get_voice(&voice_id).cloned()
}

#[tauri::command]
pub fn preview_voice(voice_id: String) {
    voices::play_preview(&voice_id);
}

#[tauri::command]
pub fn get_available_sounds(voice_id: String, lang: String) -> Vec<String> {
    let voices_dir = SOUND_DIR.join(&config::VOICES_PATH);
    let voice_path = voices_dir.join(voice_id);
    let lang_path = voice_path.join(lang);

    let mut sounds = Vec::new();

    // try language subfolder
    if let Ok(entries) = fs::read_dir(&lang_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    if ["mp3", "wav", "ogg"].contains(&ext) {
                        sounds.push(name.to_string());
                    }
                }
            }
        }
    }

    // try root voice folder for fallbacks
    if let Ok(entries) = fs::read_dir(&voice_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    if ["mp3", "wav", "ogg"].contains(&ext) && !sounds.contains(&name.to_string()) {
                        sounds.push(name.to_string());
                    }
                }
            }
        }
    }

    sounds.sort();
    sounds
}

#[tauri::command]
pub fn play_voice_sound(voice_id: String, lang: String, sound_name: String) {
    let voices_dir = SOUND_DIR.join(&config::VOICES_PATH);
    let voice_path = voices_dir.join(voice_id);

    let extensions = ["mp3", "wav", "ogg"];

    // try lang folder
    for ext in extensions {
        let path = voice_path.join(&lang).join(format!("{}.{}", sound_name, ext));
        if path.exists() {
            audio::play_sound(&path);
            return;
        }
    }

    // try root folder
    for ext in extensions {
        let path = voice_path.join(format!("{}.{}", sound_name, ext));
        if path.exists() {
            audio::play_sound(&path);
            return;
        }
    }
}