use jarvis_core::commands::{self, JCommand, JCommandsList};
use std::sync::Mutex;
use std::fs;
use std::path::PathBuf;
use crate::AppState;

static COMMANDS: Mutex<Option<Vec<JCommandsList>>> = Mutex::new(None);

fn ensure_commands_loaded() {
    let mut lock = COMMANDS.lock().unwrap();
    if lock.is_none() {
        *lock = Some(commands::parse_commands().unwrap_or_default());
    }
}

#[tauri::command]
pub fn get_commands_count() -> usize {
    ensure_commands_loaded();
    COMMANDS.lock().unwrap().as_ref().unwrap()
        .iter()
        .map(|list| list.commands.len())
        .sum()
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct CommandWithFolder {
    #[serde(flatten)]
    pub command: JCommand,
    pub folder: String,
}

#[tauri::command]
pub fn get_commands_list() -> Vec<CommandWithFolder> {
    ensure_commands_loaded();
    COMMANDS.lock().unwrap().as_ref().unwrap()
        .iter()
        .flat_map(|list| {
            let folder = list.path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();

            list.commands.iter().map(move |cmd| CommandWithFolder {
                command: cmd.clone(),
                folder: folder.clone(),
            })
        })
        .collect()
}

#[tauri::command]
pub fn save_command(cmd: JCommand, folder: String) -> Result<(), String> {
    ensure_commands_loaded();

    let mut commands_lock = COMMANDS.lock().unwrap();
    let commands = commands_lock.as_mut().unwrap();

    // Find or create the list for this folder
    let list_idx = if let Some(idx) = commands.iter().position(|l| l.path.file_name().and_then(|n| n.to_str()) == Some(&folder)) {
        idx
    } else {
        // Create new folder
        let path = jarvis_core::APP_DIR.join(jarvis_core::config::COMMANDS_PATH).join(&folder);
        if !path.exists() {
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        }
        commands.push(JCommandsList {
            path,
            commands: Vec::new(),
        });
        commands.len() - 1
    };

    let list = &mut commands[list_idx];

    // Update existing or add new
    if let Some(pos) = list.commands.iter().position(|c| c.id == cmd.id) {
        list.commands[pos] = cmd;
    } else {
        list.commands.push(cmd);
    }

    // Save to TOML
    let toml_path = list.path.join("command.toml");
    let content = toml::to_string(&JCommandsList {
        path: PathBuf::new(), // path is skipped anyway
        commands: list.commands.clone(),
    }).map_err(|e| e.to_string())?;

    fs::write(toml_path, content).map_err(|e| e.to_string())?;

    // Refresh memory
    drop(commands_lock);
    reload_commands_in_memory();

    Ok(())
}

fn reload_commands_in_memory() {
    let mut lock = COMMANDS.lock().unwrap();
    *lock = Some(commands::parse_commands().unwrap_or_default());
}

#[tauri::command]
pub fn delete_command(id: String) -> Result<(), String> {
    ensure_commands_loaded();

    let mut commands_lock = COMMANDS.lock().unwrap();
    let commands = commands_lock.as_mut().unwrap();

    for list in commands.iter_mut() {
        if let Some(pos) = list.commands.iter().position(|c| c.id == id) {
            list.commands.remove(pos);

            // Save updated list
            let toml_path = list.path.join("command.toml");
            if list.commands.is_empty() {
                // If last command in folder, maybe remove file/folder?
                // For now just write empty list or remove file
                let _ = fs::remove_file(&toml_path);
            } else {
                let content = toml::to_string(&JCommandsList {
                    path: PathBuf::new(),
                    commands: list.commands.clone(),
                }).map_err(|e| e.to_string())?;
                fs::write(toml_path, content).map_err(|e| e.to_string())?;
            }

            // Refresh memory
            drop(commands_lock);
            reload_commands_in_memory();

            return Ok(());
        }
    }

    Err("Command not found".into())
}