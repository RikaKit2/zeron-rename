use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::env;
use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::header::AUTHORIZATION;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket, connect};

const DEFAULT_PORT: u16 = 27654;

/// Summary of a Zeron chat returned by `WatchChats`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub status: Option<String>,
}

/// RPC client frame sent to `zeron-engine`.
#[derive(Debug, Serialize)]
struct ClientFrame<'a, P: Serialize> {
    id: u64,
    method: &'a str,
    params: P,
}

/// `MutateParams::RenameChat` payload.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RenameChatParams<'a> {
    op: &'static str,
    chat_id: &'a str,
    title: &'a str,
}

/// RPC server frame received from `zeron-engine`.
#[derive(Debug, Deserialize)]
struct ServerFrame {
    id: Option<u64>,
    ok: Option<Value>,
    err: Option<Value>,
    item: Option<Value>,
}

/// WebSocket IPC client for `zeron-engine`.
pub struct ZeronClient {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl ZeronClient {
    /// Connect and authenticate to the local `zeron-engine` IPC server.
    pub fn connect(port: Option<u16>, data_dir: Option<PathBuf>) -> Result<Self, String> {
        let resolved_dir = resolve_data_dir(data_dir)?;
        let resolved_port = resolve_port(port)?;
        let token = read_ipc_token(&resolved_dir)?;

        let url = format!("ws://127.0.0.1:{resolved_port}/ws?role=client");
        let mut req = url
            .into_client_request()
            .map_err(|e| format!("invalid IPC URL: {e}"))?;
        let header_val = format!("Bearer {token}")
            .parse()
            .map_err(|e| format!("invalid token header: {e}"))?;
        req.headers_mut().insert(AUTHORIZATION, header_val);

        let (socket, _) = connect(req).map_err(|e| {
            format!("failed to connect to zeron-engine at 127.0.0.1:{resolved_port}: {e}")
        })?;

        Ok(Self { socket, next_id: 1 })
    }

    /// Send `Mutate` (`renameChat`) for the given chat UUID.
    pub fn rename_chat(&mut self, chat_id: &str, title: &str) -> Result<(), String> {
        let trimmed = title.trim();
        match trimmed.is_empty() {
            true => return Err("chat title cannot be empty".to_string()),
            false => {}
        }

        let params = RenameChatParams {
            op: "renameChat",
            chat_id,
            title: trimmed,
        };
        let _ = self.call("Mutate", params)?;
        Ok(())
    }

    /// Fetch the initial list of chats via `WatchChats`.
    pub fn list_chats(&mut self) -> Result<Vec<ChatSummary>, String> {
        let value = self.call("WatchChats", serde_json::json!({}))?;
        parse_chats_value(&value)
    }

    fn call<P: Serialize>(&mut self, method: &str, params: P) -> Result<Value, String> {
        let req_id = self.next_id;
        self.next_id += 1;

        let frame = ClientFrame {
            id: req_id,
            method,
            params,
        };
        let payload = serde_json::to_string(&frame).map_err(|e| format!("serialize error: {e}"))?;
        self.socket
            .send(Message::Text(payload.into()))
            .map_err(|e| format!("WebSocket send error: {e}"))?;

        self.read_response(req_id)
    }

    fn read_response(&mut self, req_id: u64) -> Result<Value, String> {
        loop {
            let msg = self
                .socket
                .read()
                .map_err(|e| format!("WebSocket read error: {e}"))?;
            match msg {
                Message::Text(text) => match serde_json::from_str::<ServerFrame>(&text) {
                    Ok(frame) if frame.id == Some(req_id) => {
                        return extract_frame_result(frame);
                    }
                    Ok(_) => continue,
                    Err(e) => return Err(format!("invalid server JSON: {e}")),
                },
                Message::Close(_) => {
                    return Err("IPC connection closed by zeron-engine".to_string());
                }
                Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_) => {
                    continue;
                }
            }
        }
    }
}

fn extract_frame_result(frame: ServerFrame) -> Result<Value, String> {
    match (frame.err, frame.item, frame.ok) {
        (Some(err), _, _) => Err(format!("zeron-engine error: {err}")),
        (None, Some(item), _) => Ok(item),
        (None, None, Some(ok)) => Ok(ok),
        (None, None, None) => Ok(Value::Null),
    }
}

fn parse_chats_value(value: &Value) -> Result<Vec<ChatSummary>, String> {
    match value {
        Value::Array(_) => serde_json::from_value(value.clone())
            .map_err(|e| format!("failed to parse chats array: {e}")),
        Value::Object(map) => match map.get("item").or_else(|| map.get("chats")) {
            Some(chats) => serde_json::from_value(chats.clone())
                .map_err(|e| format!("failed to parse chats field: {e}")),
            None => Err(format!("unexpected WatchChats response shape: {value}")),
        },
        other => Err(format!("unexpected WatchChats response: {other}")),
    }
}

fn resolve_data_dir(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    match explicit {
        Some(dir) => Ok(dir),
        None => match env::var("ZERON_DATA_DIR") {
            Ok(dir) if !dir.trim().is_empty() => Ok(PathBuf::from(dir)),
            _ => match env::var("HOME") {
                Ok(home) => Ok(PathBuf::from(home).join(".zeron")),
                Err(_) => Err("cannot determine Zeron data dir: HOME is unset".to_string()),
            },
        },
    }
}

fn resolve_port(explicit: Option<u16>) -> Result<u16, String> {
    match explicit {
        Some(port) => Ok(port),
        None => match env::var("ZERON_IPC_PORT") {
            Ok(raw) if !raw.trim().is_empty() => raw
                .trim()
                .parse::<u16>()
                .map_err(|e| format!("invalid ZERON_IPC_PORT '{raw}': {e}")),
            _ => Ok(DEFAULT_PORT),
        },
    }
}

fn read_ipc_token(data_dir: &Path) -> Result<String, String> {
    let token_path = data_dir.join("ipc-token");
    let raw = fs::read_to_string(&token_path)
        .map_err(|e| format!("failed to read {}: {e}", token_path.display()))?;
    let trimmed = raw.trim();
    match trimmed.is_empty() {
        true => Err(format!("IPC token file {} is empty", token_path.display())),
        false => Ok(trimmed.to_string()),
    }
}
