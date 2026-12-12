use clap::Parser;
use std::path::PathBuf;

/// Rename Zeron chats from the command line or agent sessions.
#[derive(Debug, Parser)]
#[command(name = "zeron-rename", version, about)]
pub struct Cli {
    /// New chat title (when renaming current chat) or chat ID/prefix/title (when 2nd arg is given).
    #[arg(value_name = "CHAT_OR_TITLE")]
    pub first: Option<String>,

    /// New chat title when specifying a chat ID or prefix as the first argument.
    #[arg(value_name = "TITLE")]
    pub second: Option<String>,

    /// List chats instead of renaming.
    #[arg(short, long)]
    pub list: bool,

    /// Include archived chats when listing or matching by prefix.
    #[arg(short, long)]
    pub all: bool,

    /// Output result as JSON.
    #[arg(long)]
    pub json: bool,

    /// Zeron IPC port (defaults to ZERON_IPC_PORT or 27654).
    #[arg(long)]
    pub port: Option<u16>,

    /// Zeron data directory (defaults to ZERON_DATA_DIR or ~/.zeron).
    #[arg(long)]
    pub data_dir: Option<PathBuf>,
}

/// Resolved CLI action.
#[derive(Debug)]
pub enum Action {
    List { all: bool },
    Rename { target: ChatTarget, title: String },
}

/// Which chat to rename.
#[derive(Debug)]
pub enum ChatTarget {
    Current,
    Query(String),
}

impl Cli {
    /// Convert parsed CLI flags into a strongly-typed action.
    pub fn into_action(self) -> Result<Action, String> {
        match self.list {
            true => Ok(Action::List { all: self.all }),
            false => match (self.first, self.second) {
                (Some(chat_query), Some(title)) => Ok(Action::Rename {
                    target: ChatTarget::Query(chat_query),
                    title,
                }),
                (Some(title), None) => Ok(Action::Rename {
                    target: ChatTarget::Current,
                    title,
                }),
                (None, _) => Err(
                    "missing arguments: pass `<TITLE>` to rename current chat, `<CHAT> <TITLE>` to rename a specific chat, or `--list`"
                        .to_string(),
                ),
            },
        }
    }
}
