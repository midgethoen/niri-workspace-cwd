//! niri-workspace-cwd - Bind working directories to Niri workspaces.
//!
//! Stateless CLI that reads/writes a JSON file in XDG_RUNTIME_DIR.

mod niri;
mod state;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

#[derive(Parser)]
#[command(name = "niri-workspace-cwd")]
#[command(about = "Bind working directories to Niri workspaces")]
#[command(version)]
struct Cli {
    /// Path to bind (when no subcommand given)
    path: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Bind the current workspace to a directory (defaults to $PWD)
    Bind {
        /// Path to bind (defaults to current directory)
        path: Option<PathBuf>,
    },
    /// Remove the binding for the current workspace
    Unbind,
    /// Get the bound directory for the current workspace (silent if unbound)
    Get,
    /// List all workspace bindings
    List,
    /// Clear all bindings
    Clear,
    /// Launch a command with the workspace's bound cwd
    Launch {
        /// Command to run
        cmd: String,
        /// Arguments to pass to the command
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Launch rofi with cwd-aware app launching
    Rofi {
        /// Additional arguments to pass to rofi
        args: Vec<String>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => cmd_bind(cli.path),
        Some(Commands::Bind { path }) => cmd_bind(path),
        Some(Commands::Unbind) => cmd_unbind(),
        Some(Commands::Get) => cmd_get(),
        Some(Commands::List) => cmd_list(),
        Some(Commands::Clear) => cmd_clear(),
        Some(Commands::Launch { cmd, args }) => cmd_launch(cmd, args),
        Some(Commands::Rofi { args }) => cmd_rofi(args),
    }
}

fn get_current_workspace() -> Result<u64> {
    niri::get_focused_workspace_id()?.context("No focused workspace found")
}

fn cmd_bind(path: Option<PathBuf>) -> Result<()> {
    let workspace_id = get_current_workspace()?;

    let path = match path {
        Some(p) => p,
        None => std::env::current_dir().context("Failed to get current directory")?,
    };

    let path = path
        .canonicalize()
        .with_context(|| format!("Path does not exist: {}", path.display()))?;

    let mut state = state::State::load()?;
    state.bindings.insert(workspace_id, path.clone());
    state.save()?;

    println!("Bound workspace {} to {}", workspace_id, path.display());
    Ok(())
}

fn cmd_unbind() -> Result<()> {
    let workspace_id = get_current_workspace()?;

    let mut state = state::State::load()?;
    if state.bindings.remove(&workspace_id).is_some() {
        state.save()?;
        println!("Removed binding for workspace {}", workspace_id);
    } else {
        println!("No binding found for workspace {}", workspace_id);
    }
    Ok(())
}

fn cmd_get() -> Result<()> {
    let workspace_id = get_current_workspace()?;
    let state = state::State::load()?;

    if let Some(path) = state.bindings.get(&workspace_id) {
        println!("{}", path.display());
    }
    // Silent exit if no binding
    Ok(())
}

fn cmd_list() -> Result<()> {
    let state = state::State::load()?;

    if state.bindings.is_empty() {
        println!("No workspace bindings");
        return Ok(());
    }

    // Optionally enrich with workspace info
    let workspaces = niri::get_workspaces().ok();

    for (ws_id, path) in &state.bindings {
        let ws_info = workspaces
            .as_ref()
            .and_then(|ws| ws.iter().find(|w| w.id == *ws_id))
            .map(|w| format!(" (idx:{})", w.idx))
            .unwrap_or_default();

        println!("{}{}: {}", ws_id, ws_info, path.display());
    }
    Ok(())
}

fn cmd_clear() -> Result<()> {
    let mut state = state::State::load()?;
    let count = state.bindings.len();
    state.bindings.clear();
    state.save()?;
    println!("Cleared {} workspace binding(s)", count);
    Ok(())
}

/// Apps that need the cwd passed as an argument (they ignore process cwd)
const APPS_NEEDING_PATH_ARG: &[&str] = &[
    "codium",
    "code",
    "nvim",
    "code-oss",
    "vscodium",
    "nautilus",
    "dolphin",
    "thunar",
    "pcmanfm",
    "nemo",
    "caja",
];

/// Apps that need --working-directory flag
const APPS_NEEDING_WORKDIR_FLAG: &[&str] = &["kitty", "alacritty", "wezterm"];

fn cmd_launch(cmd: String, args: Vec<String>) -> Result<()> {
    // Get workspace cwd if bound
    let cwd = get_current_workspace()
        .ok()
        .and_then(|ws_id| {
            state::State::load()
                .ok()
                .and_then(|state| state.bindings.get(&ws_id).cloned())
        })
        .filter(|p| p.is_dir());

    // Get the base command name for matching
    let cmd_name = std::path::Path::new(&cmd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&cmd);

    let mut command = Command::new(&cmd);

    if let Some(ref cwd) = cwd {
        // Set process cwd (works for some apps)
        command.current_dir(cwd);

        // For apps that need path as argument
        if APPS_NEEDING_PATH_ARG.iter().any(|&app| cmd_name == app) {
            command.arg(cwd);
        }

        // For terminals that need --working-directory
        if APPS_NEEDING_WORKDIR_FLAG.iter().any(|&app| cmd_name == app) {
            if cmd_name == "wezterm" {
                command.arg("start").arg("--cwd").arg(cwd);
            } else {
                command.arg("--working-directory").arg(cwd);
            }
        }
    }

    command.args(&args);

    // exec replaces this process with the command
    let err = command.exec();
    Err(err).with_context(|| format!("Failed to execute: {}", cmd))
}

fn cmd_rofi(extra_args: Vec<String>) -> Result<()> {
    let exe = std::env::current_exe().context("Failed to get current executable path")?;

    let mut command = Command::new("rofi");
    command
        .arg("-show")
        .arg("drun")
        .arg("-run-command")
        .arg(format!("{} launch {{cmd}}", exe.display()));

    command.args(&extra_args);

    // exec replaces this process with rofi
    let err = command.exec();
    Err(err).context("Failed to execute rofi")
}
