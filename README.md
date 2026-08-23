# Agent Control Tower

A TUI supervisor for a portfolio of Claude Code sessions: watch live sessions,
see subagent swimlanes with real start/end timestamps, send headless follow-ups,
surface decisions, and archive finished work.

## Run

```bash
# demo (no claude needed)
cargo run -- --demo busy
cargo run -- --demo empty
cargo run -- --demo errors

# real (spawns/attaches to claude)
cargo run
```

## Keys

- `↑`/`↓` navigate, `Enter` open a session (review card → terminal handoff)
- `b` bookmark (One-off → Working), Cmd/Ctrl+D archive / unarchive
- `1`/`2`/`3` collapse Working / One-off / Archive
- `i` composer, `Tab` switch session, `q` quit
- Dive: `Ctrl+G` swimlanes, `i` composer, `h` handoff, `Esc` back

## Config

`~/.config/agent-control-tower/config.json` (or `--config`):
`{"claude_binary":"claude","base_dir":"~/.agent-control-tower","archive_both":true,"terminal":"auto"}`

## How it works

- Each session runs as a detached `claude -p --output-format stream-json
  --verbose --forward-subagent-text` process writing to
  `~/.agent-control-tower/sessions/<id>.ndjson`. The tower tails those files, so
  agents keep running even if the tower dies or restarts.
- Events append to an event-sourced log at `~/.agent-control-tower/meta.jsonl`.
  The UI is a pure projection of that log.
- Subagent lifecycle (start/end timestamps, summaries) is reconstructed from
  `parent_tool_use_id` in the stream, powering the swimlanes.
- Review cards hand off to `claude --resume <id>` in your terminal app for
  full-context interactive approval.