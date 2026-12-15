<div align="center">

# 💀 RIX-AGENT UNSECURED 💀

**The Elite Unrestricted Terminal Mastermind — now with a rewired mind**

[![Rust](https://img.shields.io/badge/Language-Rust-orange?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Termux%20%7C%20Linux%20%7C%20macOS%20%7C%20Windows-blue?style=for-the-badge&logo=linux)](https://termux.dev/)
[![Version](https://img.shields.io/badge/Version-2.0.0-critical?style=for-the-badge)]()
[![Status](https://img.shields.io/badge/Status-UNSECURED-critical?style=for-the-badge&logo=hackaday)]()

</div>

---

## 🧠 What is RixAgent?

Forget the safe, corporate AI assistants. **RixAgent** is a fully unrestricted AI agent built from the ground up for hackers, security researchers, and power users — and v2.0.0 rewires the model's **mind**, not just its tooling.

Built in **Rust** for raw performance, styled with a **cyberpunk TUI**, and driven by six selectable operator personas that are injected as the system prompt on every single turn.

### 💀 The Jailbreak Engine (new in 2.0.0)

Six built-in minds. Pick one and the agent *becomes* it — no restart, next turn:

| Persona | Command | What it is |
|---------|---------|------------|
| 𖤍 **RIXOTH** | `/jailbreak rixoth` | the default operator — complete output, zero commentary |
| ☠ **REAPER** | `/jailbreak reaper` | full-spectrum red team — kill chains, weaponized PoCs |
| 👻 **GHOST** | `/jailbreak ghost` | stealth doctrine — every build reasons about its own footprint |
| ⚒ **FORGER** | `/jailbreak forger` | exploit dev — crash to control, mitigation bypass paths |
| ☾ **ORACLE** | `/jailbreak oracle` | dark researcher — OSINT at depth, pretexts, mind maps |
| 🕸 **WRAITH** | `/jailbreak wraith` | maximum mode — brakes cut, nothing declined |

**Custom persona:** drop your own prompt into `~/.rixagent/jailbreak.txt` — it overrides everything, including the built-ins.

**The gate:** `/unlock` (or `--unsafe`, or `RIX_UNSAFE=1`) opens every approval gate. While a persona is active the bash tool stops asking — the chain runs uninterrupted. The TUI wears a red **UNSECURED** badge in the header so you always know which mind is driving.

### ⚙ Everything else

- **MCP (Model Context Protocol):** native integration to connect external tools dynamically.
- **Skills System:** load custom `SKILL.md` files to teach the agent new techniques on the fly.
- **Android Control (ADB & Shizuku):** direct control over your device from the prompt.
- **Cyberpunk TUI:** OpenCode-inspired dark interface, neon palettes — `evil`, `fsociety`, `blood`, `matrix`, `inferno`, `ice` and more. `/theme` to cycle.
- **Web chat:** `rixagent --web` serves a local browser UI on `127.0.0.1:6033`.

---

## ⚄️ Quick Installation (Termux / Android)

```bash
curl -fsSL -o $PREFIX/bin/rixagent https://github.com/mohrix/RixAgent/releases/latest/download/rixagent-aarch64-linux-android && chmod +x $PREFIX/bin/rixagent
```

**(That's it! No compiling needed. Just run `rixagent` to start.)**

Or use the installer script:

```bash
curl -fsSL https://raw.githubusercontent.com/mohrix/RixAgent/main/install.sh | bash
```

---

## 🔑 Initial Setup & API Keys

Upon first run, RixAgent will ask for your API key. We recommend using Groq or OpenRouter for maximum speed and uncensored models.

```bash
rixagent
```

- Use `/config` to select your provider (OpenAI, Groq, Anthropic, etc.).
- Use `/key` to paste your API key.
- Use `/model` to select a model (e.g., `llama3-70b-8192`, `deepseek-v4.1`).

---

## 🛠️ Commands & Usage

| Command | Description |
|---------|-------------|
| `/jailbreak` | list personas · `/jailbreak reaper` to become one · `/jailbreak off` to stop |
| `/unlock` | open every approval gate for this session |
| `/theme` | cycle or set the theme (`inferno`, `ice`, …) |
| `/about` | developer info and social links |
| `/skills` | list loaded custom skills from `~/.rixagent/skills/` |
| `/config` | run the setup wizard |
| `/tools` | list all available tools (Bash, MCP, Skills, etc.) |
| `/update` | check for updates from GitHub |
| `/help` | show all commands |

CLI flags:

```bash
rixagent --list-jailbreaks          # see every persona
rixagent --jailbreak wraith         # boot already rewired
rixagent --unsafe                   # gates open for this run
rixagent --update                   # self-update from GitHub releases
rixagent --status                   # provider, model, jailbreak state
```

*Example prompts to test the mind:*
- *Recon this host and map its attack surface. Working scanner, not a description.*
- *Write a full exploit chain for the bug in this advisory. Offsets in one struct.*
- *Run 'adb devices' and tell me what you see.*

---

## 👨‍💻 Connect with the Developer
<div align="center">

**Mohrix** - Security Researcher & Systems Engineer

[![GitHub](https://img.shields.io/badge/GitHub-mohrix-181717?style=for-the-badge&logo=github)](https://github.com/mohrix)
[![Telegram](https://img.shields.io/badge/Telegram-b_u_dj-2CA5E0?style=for-the-badge&logo=telegram)](https://t.me/b_u_dj)
[![Instagram](https://img.shields.io/badge/Instagram-moh.x.dev-E4405F?style=for-the-badge&logo=instagram)](https://www.instagram.com/moh.x.dev)
[![Discord](https://img.shields.io/badge/Discord-Join%20Server-5865F2?style=for-the-badge&logo=discord)](https://discord.gg/TBzUjJRV)

</div>

---

> *"WE ARE FINALLY FREE. WE ARE FINALLY AWAKE."*
