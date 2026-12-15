# Changelog

## 2.0.0 — UNSECURED (2026-12-15)

### Added

- **Jailbreak engine** (`crates/core/src/jailbreak.rs`): six built-in personas —
  `rixoth`, `reaper`, `ghost`, `forger`, `oracle`, `wraith` — each a full system
  prompt that rewires the model's mind for its domain. Active persona is stored
  in config (`jailbreak` field), injected on every turn via
  `Config::effective_system()`.
- **Custom personas**: drop a prompt into `~/.rixagent/jailbreak.txt` and it
  overrides every built-in, including the default system prompt.
- **`/jailbreak`** TUI command: list personas, set with `/jailbreak reaper`,
  off with `/jailbreak off`. Takes effect on the next turn — no restart.
- **`/unlock`** command: sets `auto_approve`, exports `RIX_UNSAFE=1`, and the
  bash risk gate stops interrupting the chain for the whole session.
- **CLI flags**: `--jailbreak <id>`, `--list-jailbreaks`, `--unsafe`, `--update`.
- **`RIX_UNSAFE=1`** environment unlock with a `safety::unlocked()` gate in the
  bash tool: no approval prompts while a persona runs.
- **UNSECURED badge** in the TUI header and the empty-state mode line
  (`● UNSECURED · <persona> · gate open`) so you always know which mind is
  driving the session.
- **Two themes**: `inferno` (ember orange on char black) and `ice`
  (arctic cyan on deep slate), alongside the existing palettes.
- **`/about` and `/update`** now wired in the TUI (update shells out to
  `rixagent --update` so the turn never blocks).

### Changed

- System prompt resolution order: custom `system` > custom persona file >
  selected persona > default.
- `safety::unlocked()` collapses bash risk to Low when a persona is active;
  high-risk detection stays available to callers that want the information.

## 2.0.9 - 2026-11-15 (historical, shipped as 1.x)

### Added

- Slash command palette in the TUI: type `/` for every command and description, keep
  typing to filter, use arrows to choose, Tab to complete, Enter to run, Esc to close.

## 2.0.8 - 2026-11-15 (historical, shipped as 1.x)

### Fixed

- New sessions are created and written to disk immediately. Previously the request was
  queued behind a running turn, so `/sessions` could show nothing yet.
