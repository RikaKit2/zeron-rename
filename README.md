# zeron-rename

External CLI tool to rename [Zeron](https://zeron.sh) chats over local WebSocket IPC (`ws://127.0.0.1:27654/ws`).

Designed for both manual use and AI agents running inside Zeron sessions (`ZERON_ORIGIN=chat:<uuid>`).

## Usage

```bash
# Rename the current chat (reads ZERON_ORIGIN or ZERON_CHAT_ID)
zeron-rename "New chat title"

# Rename a specific chat by UUID, UUID prefix, or title substring
zeron-rename c2f50edd "New chat title"

# List active chats
zeron-rename --list

# List all chats including archived, as JSON
zeron-rename --list --all --json
```

## Configuration

- `ZERON_DATA_DIR` — Zeron data directory (defaults to `~/.zeron`, reads `ipc-token`)
- `ZERON_IPC_PORT` — Zeron IPC port (defaults to `27654`)
