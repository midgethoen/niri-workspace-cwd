//! Niri IPC wrapper - minimal subset for workspace queries.

use anyhow::{anyhow, Context, Result};
use niri_ipc::{Reply, Request, Response};
use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

fn niri_socket_path() -> Result<PathBuf> {
    env::var("NIRI_SOCKET")
        .map(PathBuf::from)
        .context("NIRI_SOCKET environment variable not set. Is niri running?")
}

fn send_request(request: &Request) -> Result<Response> {
    let socket_path = niri_socket_path()?;
    let mut stream =
        UnixStream::connect(&socket_path).context("Failed to connect to niri socket")?;

    let request_json = serde_json::to_string(request)?;
    writeln!(stream, "{}", request_json)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut response = String::new();
    reader.read_line(&mut response)?;

    let reply: Reply = serde_json::from_str(&response).context("Failed to parse niri reply")?;
    reply.map_err(|e| anyhow!("Niri error: {}", e))
}

pub fn get_focused_workspace_id() -> Result<Option<u64>> {
    match send_request(&Request::Workspaces)? {
        Response::Workspaces(workspaces) => {
            Ok(workspaces.iter().find(|w| w.is_focused).map(|w| w.id))
        }
        other => Err(anyhow!("Unexpected response: {:?}", other)),
    }
}

pub fn get_workspaces() -> Result<Vec<niri_ipc::Workspace>> {
    match send_request(&Request::Workspaces)? {
        Response::Workspaces(workspaces) => Ok(workspaces),
        other => Err(anyhow!("Unexpected response: {:?}", other)),
    }
}
