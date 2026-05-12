use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs;
use std::time::Duration;
use std::process::{Child, Command};

use seqdiff::ratio;

mod structs;
pub use structs::*;

use crate::{config, i18n, APP_DIR};

#[cfg(feature = "lua")]
use crate::lua::{self, SandboxLevel, CommandContext};

pub fn parse_commands() -> Result<Vec<JCommandsList>, String> {
    let mut commands: Vec<JCommandsList> = Vec::new();

    let commands_path = APP_DIR.join(config::COMMANDS_PATH);
    let cmd_dirs = fs::read_dir(&commands_path)
        .map_err(|e| format!("Error reading commands directory {:?}: {}", commands_path, e))?;

    for entry in cmd_dirs.flatten() {
        let cmd_path = entry.path();
        let toml_file = cmd_path.join("command.toml");
        
        if !toml_file.exists() {
            continue;
        }
        
        let content = match fs::read_to_string(&toml_file) {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to read {}: {}", toml_file.display(), e);
                continue;
            }
        };

        let file: JCommandsList = match toml::from_str(&content) {
            Ok(f) => f,
            Err(e) => {
                warn!("Failed to parse {}: {}", toml_file.display(), e);
                continue;
            }
        };

        commands.push(JCommandsList {
            path: cmd_path,
            commands: file.commands,
        });
    }

    if commands.is_empty() {
        Err("No commands found".into())
    } else {
        info!("Loaded {} command pack(s)", commands.len());
        Ok(commands)
    }
}


pub fn commands_hash(commands: &[JCommandsList]) -> String {
    use sha2::{Sha256, Digest};
    
    let mut hasher = Sha256::new();
    
    let lang = i18n::get_language();
    hasher.update(lang.as_bytes());
    hasher.update(b"|");

    // collect all command ids and phrases for current language, sorted
    let mut all_data: Vec<(&str, _)> = commands.iter()
        .flat_map(|ac| ac.commands.iter().map(|c| (c.id.as_str(), c.get_phrases(&lang))))
        .collect();
    all_data.sort_by_key(|(id, _)| *id);
    
    for (id, phrases) in all_data {
        hasher.update(id.as_bytes());
        for phrase in phrases.iter() {
            hasher.update(phrase.as_bytes());
        }
    }
    
    format!("{:x}", hasher.finalize())
}


/// Убирает `{slot}` из шаблона фразы, чтобы fuzzy-сопоставление не штрафовало за лишние символы.
/// Частые ошибки распознавания русской речи для игровых команд (дота ↔ дата).
fn fix_asr_game_phrase(phrase: &str) -> String {
    let mut p = phrase.to_string();
    let pairs = [
        ("закрой дату", "закрой доту"),
        ("закрыть дату", "закрыть доту"),
        ("запусти дату", "запусти доту"),
        ("запустить дату", "запустить доту"),
        ("перезапусти дату", "перезапусти доту"),
        ("перезапустить дату", "перезапустить доту"),
        ("ребут дату", "ребут доту"),
        ("выключи дату", "выключи доту"),
        ("убей дату", "убей доту"),
        ("открой дату", "открой доту"),
        ("открой дота", "открой доту"),
        ("включи дату", "включи доту"),
        ("выключи дота", "выключи доту"),
        ("закрой дота", "закрой доту"),
        ("закрыть дота", "закрыть доту"),
    ];
    for (from, to) in pairs {
        if p.contains(from) {
            p = p.replace(from, to);
        }
    }
    p
}

/// Лишние слова в начале фразы (часто «сервис» вместо «джарвис», междометия).
fn strip_leading_asr_noise_words(phrase: &str) -> String {
    const NOISE: &[&str] = &[
        "сервис",
        "сёрвис",
        "сервиса",
        "эй",
        "э",
        "ну",
        "слушай",
        "так",
        "блин",
    ];
    let mut words: Vec<&str> = phrase.split_whitespace().collect();
    while let Some(first) = words.first().copied() {
        let fl = first.to_lowercase();
        if NOISE.iter().any(|n| *n == fl.as_str()) {
            words.remove(0);
        } else {
            break;
        }
    }
    words.join(" ")
}

/// Нормализация распознанной речи для fuzzy-мэтчинга и Lua (дота/дата, шум в начале).
pub fn normalize_voice_command(phrase: &str) -> String {
    let p = fix_asr_game_phrase(&phrase.trim().to_lowercase());
    strip_leading_asr_noise_words(&p)
}

fn strip_slot_placeholders(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            for c2 in chars.by_ref() {
                if c2 == '}' {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn fetch_command<'a>(
    phrase: &str,
    commands: &'a [JCommandsList],
) -> Option<(&'a PathBuf, &'a JCommand)> {
    let lang = i18n::get_language();

    let phrase = normalize_voice_command(phrase);
    if phrase.is_empty() {
        return None;
    }

    let phrase_chars: Vec<char> = phrase.chars().collect();
    let phrase_words: Vec<&str> = phrase.split_whitespace().collect();

    let mut result: Option<(&PathBuf, &JCommand)> = None;
    let mut best_score = 0.0_f64;

    for cmd_list in commands {
        for cmd in &cmd_list.commands {
            let cmd_phrases = cmd.get_phrases(&lang);
            
            for cmd_phrase in cmd_phrases.iter() {
                let raw = cmd_phrase.trim().to_lowercase();
                let cmd_phrase_lower = strip_slot_placeholders(&raw);
                if !cmd_phrase_lower.is_empty() && phrase == cmd_phrase_lower {
                    debug!("Exact phrase match: '{}' -> cmd '{}'", phrase, cmd.id);
                    return Some((&cmd_list.path, cmd));
                }
                if cmd_phrase_lower.is_empty() {
                    continue;
                }
                let cmd_phrase_chars: Vec<char> = cmd_phrase_lower.chars().collect();
                
                // character-level similarity
                let char_ratio = ratio(&phrase_chars, &cmd_phrase_chars);
                
                // word-level similarity
                let cmd_words: Vec<&str> = cmd_phrase_lower.split_whitespace().collect();
                let word_score = word_overlap_score(&phrase_words, &cmd_words);
                
                // combined score
                let score = (char_ratio * 0.6) + (word_score * 0.4);
                
                // early exit on perfect match
                if score >= 99.0 {
                    debug!("Perfect match: '{}' -> '{}'", phrase, cmd_phrase_lower);
                    return Some((&cmd_list.path, cmd));
                }
                
                if score > best_score {
                    best_score = score;
                    result = Some((&cmd_list.path, cmd));
                }
            }
        }
    }

    // Порог по «печатному» округлению до 0.1: иначе 74.94… может показаться как 75.0% в логе, но не пройти >= 75.
    let score_rounded = (best_score * 10.0).round() / 10.0;
    let score_ok = score_rounded >= config::CMD_RATIO_THRESHOLD;
    if !score_ok {
        debug!(
            "No match for '{}' (best raw: {:.3}%, rounded {:.1}%, need rounded >= {:.1}%)",
            phrase,
            best_score,
            score_rounded,
            config::CMD_RATIO_THRESHOLD
        );
        return None;
    }

    if let Some((_, cmd)) = result {
        info!("Fuzzy match: '{}' -> cmd '{}' (score: {:.1}%)", phrase, cmd.id, best_score);
    }

    result
}


fn word_overlap_score(input_words: &[&str], cmd_words: &[&str]) -> f64 {
    if input_words.is_empty() || cmd_words.is_empty() {
        return 0.0;
    }

    let mut matched = 0.0;
    
    // pre-compute cmd word chars to avoid repeated allocations
    let cmd_word_chars: Vec<Vec<char>> = cmd_words
        .iter()
        .map(|w| w.chars().collect())
        .collect();
    
    for input_word in input_words {
        let input_chars: Vec<char> = input_word.chars().collect();
        
        let best_word_match = cmd_word_chars
            .iter()
            .map(|cw| ratio(&input_chars, cw))
            .fold(0.0_f64, f64::max);
        
        if best_word_match > 70.0 {
            matched += best_word_match / 100.0;
        }
    }

    let max_words = input_words.len().max(cmd_words.len()) as f64;
    (matched / max_words) * 100.0
}




pub fn execute_exe(exe: &str, args: &[String]) -> std::io::Result<Child> {
    Command::new(exe).args(args).spawn()
}

pub fn execute_cli(cmd: &str, args: &[String]) -> std::io::Result<Child> {
    debug!("Spawning: cmd /C {} {:?}", cmd, args);

    if cfg!(target_os = "windows") {
        Command::new("cmd").arg("/C").arg(cmd).args(args).spawn()
    } else {
        Command::new("sh").arg("-c").arg(cmd).args(args).spawn()
    }
}

/// AutoHotkey v1 (bundled `.ahk` files use v1 syntax). Override path with env `AUTOHOTKEY_EXE`.
#[cfg(target_os = "windows")]
fn find_autohotkey_v1() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AUTOHOTKEY_EXE") {
        let pb = PathBuf::from(p.trim());
        if pb.is_file() {
            return Some(pb);
        }
    }
    for c in [
        r"C:\Program Files\AutoHotkey\AutoHotkey.exe",
        r"C:\Program Files (x86)\AutoHotkey\AutoHotkey.exe",
    ] {
        let pb = PathBuf::from(c);
        if pb.is_file() {
            return Some(pb);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let pb = PathBuf::from(local)
            .join("Programs")
            .join("AutoHotkey")
            .join("AutoHotkey.exe");
        if pb.is_file() {
            return Some(pb);
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let scoop = PathBuf::from(home)
            .join("scoop")
            .join("apps")
            .join("autohotkey")
            .join("current")
            .join("AutoHotkey.exe");
        if scoop.is_file() {
            return Some(scoop);
        }
    }
    // PATH / where.exe (often the only hint when AHK was installed “for current user”)
    if let Ok(out) = Command::new("where.exe")
        .arg("AutoHotkey.exe")
        .output()
    {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let pb = PathBuf::from(line.trim());
                if pb.is_file() {
                    return Some(pb);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn spawn_autohotkey_v1(script: &Path, args: &[String]) -> std::io::Result<Child> {
    fn spawn(ahk: &Path, script: &Path, args: &[String]) -> std::io::Result<Child> {
        let mut cmd = Command::new(ahk);
        cmd.arg(script);
        for a in args {
            cmd.arg(a);
        }
        cmd.spawn()
    }

    if let Some(ahk) = find_autohotkey_v1() {
        info!("AHK: {} {:?}", ahk.display(), script.display());
        return spawn(&ahk, script, args);
    }
    info!("AHK: AutoHotkey.exe (PATH) {:?}", script.display());
    spawn(Path::new("AutoHotkey.exe"), script, args).map_err(|e| {
        std::io::Error::new(
            e.kind(),
            format!(
                "{} — Install AutoHotkey v1 from https://www.autohotkey.com or set AUTOHOTKEY_EXE",
                e
            ),
        )
    })
}

pub fn execute_command(cmd_path: &PathBuf, cmd_config: &JCommand, phrase: Option<&str>, slots: Option<&HashMap<String, SlotValue>>) -> Result<bool, String> {
    // execute command by the type
    match cmd_config.cmd_type.as_str() {

        // BRUH
        "voice" => Ok(true),
        
        // LUA command
        #[cfg(feature = "lua")]
        "lua" => {
            let phrase_norm = phrase.map(|p| normalize_voice_command(p));
            execute_lua_command(cmd_path, cmd_config, phrase_norm.as_deref(), slots)
        }

        // AutoHotkey: prefer prebuilt .exe; otherwise run .ahk with AutoHotkey v1 (repo ships .ahk sources).
        "ahk" => {
            let rel = Path::new(&cmd_config.exe_path);
            let exe_path_local = cmd_path.join(rel);

            let direct = if rel.is_absolute() && rel.exists() {
                Some(rel.to_path_buf())
            } else if exe_path_local.exists() {
                Some(exe_path_local.clone())
            } else {
                None
            };

            if let Some(exe) = direct {
                return execute_exe(exe.to_str().unwrap(), &cmd_config.exe_args)
                    .map(|_| true)
                    .map_err(|e| format!("AHK process spawn error: {}", e));
            }

            #[cfg(target_os = "windows")]
            {
                let script_path = if rel.extension().and_then(|e| e.to_str()) == Some("exe") {
                    cmd_path.join(rel.with_extension("ahk"))
                } else {
                    cmd_path.join(rel)
                };

                if script_path.is_file() {
                    return spawn_autohotkey_v1(&script_path, &cmd_config.exe_args)
                        .map(|_| true)
                        .map_err(|e| format!("AHK process spawn error: {}", e));
                }

                return Err(format!(
                    "AHK executable not found at {} and no script at {}",
                    exe_path_local.display(),
                    script_path.display()
                ));
            }
            #[cfg(not(target_os = "windows"))]
            {
                Err("AHK commands are only supported on Windows".into())
            }
        }
        
        // CLI command type
        // @TODO: Consider security restrictions
        "cli" => {
            execute_cli(&cmd_config.cli_cmd, &cmd_config.cli_args)
                .map(|_| true)
                .map_err(|e| format!("CLI command error: {}", e))
        }
        
        // TERMINATOR command (T1000)
        "terminate" => {
            std::thread::sleep(Duration::from_secs(2));
            std::process::exit(0);
        }
        
        // STOP CHANING
        "stop_chaining" => Ok(false),

        // other
        _ => {
            error!("Command type unknown: {}", cmd_config.cmd_type);
            Err(format!("Command type unknown: {}", cmd_config.cmd_type).into())
        }
    }
}

// look up a command by its ID
pub fn get_command_by_id<'a>(
    commands: &'a [JCommandsList],
    id: &str,
) -> Option<(&'a PathBuf, &'a JCommand)> {
    for cmd_list in commands {
        for cmd in &cmd_list.commands {
            if cmd.id == id {
                return Some((&cmd_list.path, cmd));
            }
        }
    }
    None
}

pub fn list_paths(commands: &[JCommandsList]) -> Vec<&Path> {
    commands.iter().map(|x| x.path.as_path()).collect()
}

#[cfg(feature = "lua")]
fn execute_lua_command(
    cmd_path: &PathBuf,
    cmd_config: &JCommand,
    phrase: Option<&str>,
    slots: Option<&HashMap<String, SlotValue>>
) -> Result<bool, String> {
    // get script path

    let script_name = if cmd_config.script.is_empty() {
        "script.lua"
    } else {
        &cmd_config.script
    };
    
    let script_path = cmd_path.join(script_name);
    
    if !script_path.exists() {
        return Err(format!("Lua script not found: {}", script_path.display()));
    }
    
    // parse sandbox level
    let sandbox = SandboxLevel::from_str(&cmd_config.sandbox);

    // create context
    let context = CommandContext {
        phrase: phrase.unwrap_or("").to_string(),
        command_id: cmd_config.id.clone(),
        command_path: cmd_path.clone(),
        language: i18n::get_language(),
        slots: slots.map(|s| s.clone()),
    };
    
    // get timeout
    let timeout = Duration::from_millis(cmd_config.timeout);
    
    info!("Executing Lua command: {} (sandbox: {:?}, timeout: {:?})", 
          cmd_config.id, sandbox, timeout);
    
    // execute
    match lua::execute(&script_path, context, sandbox, timeout) {
        Ok(result) => {
            info!("Lua command {} completed (chain: {})", cmd_config.id, result.chain);
            Ok(result.chain)
        }
        Err(e) => {
            error!("Lua command {} failed: {}", cmd_config.id, e);
            Err(e.to_string())
        }
    }
}