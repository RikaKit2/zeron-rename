mod cli;
mod ipc;

use clap::Parser;
use cli::{Action, ChatTarget, Cli};
use ipc::{ChatSummary, ZeronClient};
use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = Cli::parse();
    let json_output = args.json;
    let port = args.port;
    let data_dir = args.data_dir.clone();
    let include_archived = args.all;
    let action = args.into_action()?;

    let mut client = ZeronClient::connect(port, data_dir)?;
    match action {
        Action::List { all } => handle_list(&mut client, all, json_output),
        Action::Rename { target, title } => {
            handle_rename(&mut client, target, &title, include_archived, json_output)
        }
    }
}

fn handle_list(client: &mut ZeronClient, all: bool, json_output: bool) -> Result<(), String> {
    let chats: Vec<ChatSummary> = client
        .list_chats()?
        .into_iter()
        .filter(|chat| all || !chat.archived)
        .collect();

    match json_output {
        true => {
            let text = serde_json::to_string_pretty(&chats)
                .map_err(|e| format!("JSON format error: {e}"))?;
            println!("{text}");
        }
        false => print_chat_table(&chats),
    }
    Ok(())
}

fn print_chat_table(chats: &[ChatSummary]) {
    for chat in chats {
        let status = chat.status.as_deref().unwrap_or("-");
        let archived_tag = match chat.archived {
            true => " [archived]",
            false => "",
        };
        println!("{}\t[{}]{}\t{}", chat.id, status, archived_tag, chat.title);
    }
}

fn handle_rename(
    client: &mut ZeronClient,
    target: ChatTarget,
    title: &str,
    include_archived: bool,
    json_output: bool,
) -> Result<(), String> {
    let chat_id = resolve_target_id(client, target, include_archived)?;
    client.rename_chat(&chat_id, title)?;

    match json_output {
        true => {
            let out = serde_json::json!({
                "ok": true,
                "chatId": chat_id,
                "title": title.trim(),
            });
            println!("{out}");
        }
        false => println!("Renamed {chat_id} -> \"{}\"", title.trim()),
    }
    Ok(())
}

fn resolve_target_id(
    client: &mut ZeronClient,
    target: ChatTarget,
    include_archived: bool,
) -> Result<String, String> {
    match target {
        ChatTarget::Current => current_chat_id_from_env(),
        ChatTarget::Query(query) => match is_uuid(&query) {
            true => Ok(query),
            false => resolve_by_query(client, &query, include_archived),
        },
    }
}

fn current_chat_id_from_env() -> Result<String, String> {
    match env::var("ZERON_ORIGIN") {
        Ok(origin) => match origin.strip_prefix("chat:") {
            Some(id) if !id.trim().is_empty() => return Ok(id.trim().to_string()),
            _ => {}
        },
        Err(_) => {}
    }

    match env::var("ZERON_CHAT_ID") {
        Ok(id) if !id.trim().is_empty() => Ok(id.trim().to_string()),
        _ => Err(
            "current chat unknown: ZERON_ORIGIN=chat:<id> and ZERON_CHAT_ID are not set; pass <CHAT_ID> explicitly"
                .to_string(),
        ),
    }
}

fn resolve_by_query(
    client: &mut ZeronClient,
    query: &str,
    include_archived: bool,
) -> Result<String, String> {
    let needle = query.to_lowercase();
    let matches: Vec<ChatSummary> = client
        .list_chats()?
        .into_iter()
        .filter(|c| include_archived || !c.archived)
        .filter(|c| {
            c.id.to_lowercase().starts_with(&needle) || c.title.to_lowercase().contains(&needle)
        })
        .collect();

    match matches.as_slice() {
        [] => Err(format!("no chat matching '{query}'")),
        [single] => Ok(single.id.clone()),
        many => {
            let candidates: Vec<String> = many
                .iter()
                .take(5)
                .map(|c| format!("{} ({})", c.id, c.title))
                .collect();
            Err(format!(
                "ambiguous chat '{query}', matches: {}",
                candidates.join(", ")
            ))
        }
    }
}

fn is_uuid(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && s.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}
