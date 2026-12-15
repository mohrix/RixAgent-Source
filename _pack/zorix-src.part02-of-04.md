# zorixagent source — part 02/04
_files in this part are listed top to bottom in priority order_

=== FILE: crates/tui/src/app.rs ===
```rust
use std::sync::mpsc::Receiver;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use rixagent_core::session::{self, Session, SessionMeta, Stored};
use rixagent_core::types::{AgentEvent, ApprovalRequest, Effort, Risk, Usage};
use rixagent_core::{Config, Registry};
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::input::TextInput;
use crate::onboarding::{effort_index, Action, Onboarding};
use crate::theme::{self, Palette};
use crate::worker::{Approvals, Command, TuiEvent};

pub enum Screen {
    Onboarding,
    Chat,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Streaming,
    Waiting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Live {
    None,
    Assistant,
    Reasoning,
}

pub struct ToolCard {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub risk: Risk,
    pub running: bool,
    pub ok: bool,
    pub output: String,
    pub elapsed_ms: u64,
}

pub enum Item {
    User(String),
    Assistant(String),
    Reasoning(String),
    Tool(ToolCard),
    Error(String),
    Info(String),
}

pub struct ChatState {
    pub items: Vec<Item>,
    pub live: Live,
    pub pending: Option<ApprovalRequest>,
    pub status: Status,
    pub usage: Usage,
    pub effort: Effort,
    pub resolved: Option<Effort>,
    pub session: Option<SessionMeta>,
    pub scroll_back: u16,
    pub notice: Option<(String, Instant)>,
}

impl ChatState {
    pub fn new(effort: Effort) -> Self {
        ChatState {
            items: Vec::new(),
            live: Live::None,
            pending: None,
            status: Status::Idle,
            usage: Usage::default(),
            effort,
            resolved: None,
            session: None,
            scroll_back: 0,
            notice: None,
        }
    }

    pub fn notice(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    pub fn message(&mut self, item: Item) {
        self.items.push(item);
        self.scroll_back = 0;
    }
}

pub enum Pane {
    Providers,
    Models,
}

pub struct ModelPicker {
    pub pane: Pane,
    pub provider_sel: usize,
    pub model_sel: usize,
    pub provider_query: TextInput,
    pub model_query: TextInput,
    pub provider_offset: usize,
    pub model_offset: usize,
}

pub struct SessionPicker {
    pub items: Vec<SessionMeta>,
    pub sel: usize,
    pub offset: usize,
    pub confirm: Option<String>,
}

pub enum Overlay {
    None,
    Models(ModelPicker),
    Sessions(SessionPicker),
    Help,
}

pub const SLASH_COMMANDS: &[(&str, &str)] = &[
    ("/model", "pick a model from any configured provider"),
    ("/models", "same as /model"),
    ("/effort", "cycle or set effort: auto low medium high max"),
    ("/key", "replace the API key for this provider"),
    ("/sessions", "list, load, or delete sessions"),
    ("/new", "start a new session"),
    ("/theme", "cycle or set the TUI theme"),
    ("/config", "provider, key, model, effort wizard"),
    ("/tools", "list available tools"),
    ("/cwd", "show the workspace path"),
    ("/compact", "context and session notes"),
    ("/help", "keys and commands"),
    ("/clear", "start a clean session"),
    ("/about", "Developer info and contacts"),
    ("/skills", "list available custom skills"),
    ("/update", "check for updates from GitHub"),
    ("/exit", "quit 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍"),
];

pub struct App {
    pub cfg: Config,
    pub registry: Registry,
    pub screen: Screen,
    pub onboarding: Option<Onboarding>,
    pub onboarding_back: bool,
    pub chat: ChatState,
    pub input: TextInput,
    pub overlay: Overlay,
    pub palette: Palette,
    pub should_quit: bool,
    pub tick: usize,
    pub commands: UnboundedSender<Command>,
    pub approvals: Approvals,
    pub events: Receiver<TuiEvent>,
    pub cancel: Option<CancellationToken>,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    pub theme_names: Vec<&'static str>,
    pub slash_open: bool,
    pub slash_idx: usize,
    initial_session: Option<String>,
}

impl App {
    pub fn new(
        cfg: Config,
        registry: Registry,
        commands: UnboundedSender<Command>,
        approvals: Approvals,
        events: Receiver<TuiEvent>,
        force_onboarding: bool,
        initial_session: Option<String>,
    ) -> App {
        let palette = theme::get(&cfg.theme);
        let chat = ChatState::new(cfg.effort);
        let configured = cfg.is_configured(&registry) && !force_onboarding;
        let onboarding = if configured {
            None
        } else if force_onboarding {
            Some(Onboarding::fresh(&cfg, &registry))
        } else {
            Some(Onboarding::resume(&cfg, &registry))
        };
        let mut app = App {
            screen: if configured {
                Screen::Chat
            } else {
                Screen::Onboarding
            },
            onboarding,
            onboarding_back: false,
            chat,
            input: TextInput::default(),
            overlay: Overlay::None,
            palette,
            should_quit: false,
            tick: 0,
            cfg,
            registry,
            commands,
            approvals,
            events,
            cancel: None,
            history: Vec::new(),
            history_idx: None,
            theme_names: theme::names(),
            slash_open: false,
            slash_idx: 0,
            initial_session,
        };
        if configured {
            app.start_chat();
        }
        app
    }

    pub fn slash_query(&self) -> Option<String> {
        let value = self.input.value();
        let rest = value.strip_prefix('/')?;
        if rest.contains(char::is_whitespace) {
            return None;
        }
        Some(rest.to_ascii_lowercase())
    }

    pub fn slash_matches(&self) -> Vec<(&'static str, &'static str)> {
        let Some(query) = self.slash_query() else {
            return Vec::new();
        };
        SLASH_COMMANDS
            .iter()
            .filter(|(command, _)| command[1..].starts_with(&query))
            .copied()
            .collect()
    }

    fn suggest_slash(&mut self, reset: bool) {
        if reset {
            self.slash_idx = 0;
        }
        self.slash_open = self.slash_query().is_some() && !self.slash_matches().is_empty();
        if !self.slash_open {
            self.slash_idx = 0;
        }
    }

    fn new_session(&mut self) {
        let cwd = self
            .chat
            .session
            .as_ref()
            .map(|meta| std::path::PathBuf::from(&meta.cwd))
            .or_else(|| std::env::current_dir().ok());
        let Some(cwd) = cwd else {
            self.chat
                .message(Item::Error("cannot determine the workspace".into()));
            return;
        };
        match Session::new(&cwd, &self.cfg.provider, &self.cfg.model, self.cfg.effort) {
            Ok(session) => {
                let meta = session.meta;
                self.chat = ChatState::new(self.cfg.effort);
                self.chat.session = Some(meta.clone());
                self.chat.notice("new session");
                let _ = self.commands.send(Command::LoadSession(meta.id));
            }
            Err(error) => {
                self.chat
                    .message(Item::Error(format!("could not create session: {error}")));
            }
        }
    }

    fn start_chat(&mut self) {
        self.chat = ChatState::new(self.cfg.effort);
        self.screen = Screen::Chat;
        let session = self.initial_session.take();
        let _ = self
            .commands
            .send(Command::Start(self.cfg.clone(), session));
    }

    pub fn poll_events(&mut self) {
        while let Ok(ev) = self.events.try_recv() {
            self.handle_tui_event(ev);
        }
    }

    fn handle_tui_event(&mut self, ev: TuiEvent) {
        match ev {
            TuiEvent::Agent(agent) => self.handle_agent_event(agent),
            TuiEvent::Opened(meta) => {
                self.chat.session = Some(meta.clone());
                self.chat.status = Status::Idle;
                self.hydrate(&meta);
            }
            TuiEvent::Session(meta) => {
                // A background turn finishing in another session must not pull
                // the screen back to it.
                if self
                    .chat
                    .session
                    .as_ref()
                    .map(|current| current.id == meta.id)
                    .unwrap_or(false)
                {
                    self.chat.session = Some(meta);
                }
            }
        }
    }

    fn push_error(&mut self, message: String) {
        if let Some(Item::Error(last)) = self.chat.items.last_mut() {
            if last == &message
                || last.starts_with(message.as_str())
                || message.starts_with(last.as_str())
            {
                if message.len() > last.len() {
                    *last = message;
                }
                return;
            }
        }
        self.chat.message(Item::Error(message));
    }

    fn hydrate(&mut self, meta: &SessionMeta) {
        let Ok(session) = Session::open(&meta.id) else {
            return;
        };
        let events = session.events;
        if events.is_empty() {
            return;
        }
        self.chat.items.clear();
        self.chat.live = Live::None;
        self.chat.usage = rixagent_core::types::Usage::default();
        for event in events {
            match event {
                Stored::User { text } => self.chat.items.push(Item::User(text)),
                Stored::Assistant {
                    text,
                    reasoning,
                    tool_calls,
                } => {
                    if let Some(reasoning) = reasoning {
                        if !reasoning.trim().is_empty() {
                            self.chat.items.push(Item::Reasoning(reasoning));
                        }
                    }
                    if !text.trim().is_empty() {
                        self.chat.items.push(Item::Assistant(text));
                    }
                    let _ = tool_calls;
                }
                Stored::Tool {
                    id,
                    name,
                    args,
                    output,
                    ok,
                    risk,
                } => self.chat.items.push(Item::Tool(ToolCard {
                    id,
                    name,
                    summary: rixagent_core::safety::summarize_args(&args),
                    risk,
                    running: false,
                    ok,
                    output,
                    elapsed_ms: 0,
                })),
                Stored::Usage { input, output } => {
                    self.chat.usage.input += input;
                    self.chat.usage.output += output;
                }
                Stored::Meta(_) | Stored::Title { .. } => {}
            }
        }
        self.chat.scroll_back = 0;
    }

    fn handle_agent_event(&mut self, ev: AgentEvent) {
        match ev {
            AgentEvent::Text(text) => {
                self.chat.status = Status::Streaming;
                match self.chat.items.last_mut() {
                    Some(Item::Assistant(buf)) if self.chat.live == Live::Assistant => {
                        buf.push_str(&text)
                    }
                    _ => {
                        self.chat.message(Item::Assistant(text));
                        self.chat.live = Live::Assistant;
                    }
                }
            }
            AgentEvent::Reasoning(text) => match self.chat.items.last_mut() {
                Some(Item::Reasoning(buf)) if self.chat.live == Live::Reasoning => {
                    buf.push_str(&text)
                }
                _ => {
                    self.chat.message(Item::Reasoning(text));
                    self.chat.live = Live::Reasoning;
                }
            },
            AgentEvent::Effort(effort) => {
                self.chat.resolved = Some(effort);
            }
            AgentEvent::ToolStart {
                id,
                name,
                args,
                risk,
            } => {
                self.chat.live = Live::None;
                self.chat.message(Item::Tool(ToolCard {
                    id,
                    name,
                    summary: rixagent_core::safety::summarize_args(&args),
                    risk,
                    running: true,
                    ok: true,
                    output: String::new(),
                    elapsed_ms: 0,
                }));
            }
            AgentEvent::ToolResult {
                id,
                ok,
                output,
                duration_ms,
            } => {
                if let Some(Item::Tool(card)) = self
                    .chat
                    .items
                    .iter_mut()
                    .rev()
                    .find(|i| matches!(i, Item::Tool(c) if c.id == id))
                {
                    card.running = false;
                    card.ok = ok;
                    card.elapsed_ms = duration_ms;
                    card.output = output;
                }
            }
            AgentEvent::Approval(req) => {
                self.chat.pending = Some(req);
                self.chat.status = Status::Waiting;
            }
            AgentEvent::Usage(usage) => self.chat.usage = usage,
            AgentEvent::Done => {
                self.chat.status = Status::Idle;
                self.chat.live = Live::None;
                if self.chat.pending.is_some() {
                    self.chat.pending = None;
                }
                self.cancel = None;
            }
            AgentEvent::Error(msg) => {
                self.chat.status = Status::Idle;
                self.chat.live = Live::None;
                self.chat.pending = None;
                self.push_error(msg);
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        if self.chat.pending.is_some() {
            self.handle_approval_key(key);
            return;
        }
        if ctrl && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }
        if ctrl && key.code == KeyCode::Char('t') {
            self.cycle_theme();
            return;
        }
        if ctrl && key.code == KeyCode::Char('e') {
            self.cycle_effort();
            return;
        }
        if ctrl && key.code == KeyCode::Char('k') {
            self.open_models();
            return;
        }
        if ctrl && key.code == KeyCode::Char('s') {
            self.open_sessions();
            return;
        }
        if ctrl && key.code == KeyCode::F(1) {
            self.overlay = Overlay::Help;
            return;
        }

        match std::mem::replace(&mut self.overlay, Overlay::None) {
            Overlay::Models(mut picker) => {
                if self.handle_model_picker(&mut picker, key) {
                    self.overlay = Overlay::Models(picker);
                } else {
                    self.overlay = Overlay::None;
                }
                return;
            }
            Overlay::Sessions(mut picker) => {
                if self.handle_session_picker(&mut picker, key) {
                    self.overlay = Overlay::Sessions(picker);
                } else {
                    self.overlay = Overlay::None;
                }
                return;
            }
            Overlay::Help => {
                if key.code == KeyCode::Esc || key.code == KeyCode::Char('?') {
                    self.overlay = Overlay::None;
                } else {
                    self.overlay = Overlay::Help;
                }
                return;
            }
            Overlay::None => {}
        }

        if matches!(self.screen, Screen::Onboarding) {
            self.handle_onboarding_key(key);
            return;
        }

        if self.slash_open && !self.slash_matches().is_empty() {
            let matches = self.slash_matches();
            match key.code {
                KeyCode::Up => {
                    self.slash_idx = self.slash_idx.saturating_sub(1);
                    return;
                }
                KeyCode::Down => {
                    self.slash_idx = (self.slash_idx + 1) % matches.len();
                    return;
                }
                KeyCode::Tab => {
                    if let Some((command, _)) = matches.get(self.slash_idx) {
                        self.input.set(command);
                        self.slash_open = false;
                    }
                    return;
                }
                KeyCode::Esc => {
                    self.slash_open = false;
                    return;
                }
                KeyCode::Enter => {
                    if let Some((command, _)) = matches.get(self.slash_idx).copied() {
                        self.input.clear();
                        self.slash_open = false;
                        self.history.push(command.to_string());
                        self.handle_slash(command);
                    }
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Esc => {
                if self.chat.status == Status::Streaming {
                    if let Some(token) = &self.cancel {
                        token.cancel();
                        self.chat.notice("stopping…");
                    }
                } else {
                    self.input.clear();
                }
            }
            KeyCode::Enter => {
                if self.chat.status != Status::Idle {
                    return;
                }
                let text = self.input.value();
                if text.trim().is_empty() {
                    return;
                }
                self.input.clear();
                self.slash_open = false;
                self.history_idx = None;
                self.history.push(text.clone());
                if self.handle_slash(text.trim()) {
                    return;
                }
                self.send_turn(text.trim().to_string());
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                self.input.insert(c);
                self.suggest_slash(true);
            }
            KeyCode::Backspace => {
                self.input.backspace();
                self.suggest_slash(true);
            }
            KeyCode::Delete => {
                self.input.delete();
                self.suggest_slash(true);
            }
            KeyCode::Left => self.input.left(),
            KeyCode::Right => self.input.right(),
            KeyCode::Home => self.input.home(),
            KeyCode::End => self.input.end(),
            KeyCode::Up => {
                if self.chat.scroll_back < 5000 {
                    self.chat.scroll_back += 3;
                }
            }
            KeyCode::Down => {
                self.chat.scroll_back = self.chat.scroll_back.saturating_sub(3);
            }
            KeyCode::PageUp => self.chat.scroll_back = self.chat.scroll_back.saturating_add(12),
            KeyCode::PageDown => self.chat.scroll_back = self.chat.scroll_back.saturating_sub(12),
            KeyCode::Tab => self.chat.scroll_back = 0,
            KeyCode::F(1) => self.overlay = Overlay::Help,
            _ => {}
        }
    }

    fn handle_approval_key(&mut self, key: KeyEvent) {
        let Some(req) = self.chat.pending.clone() else {
            return;
        };
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.approvals.answer(&req.id, true);
                self.chat.pending = None;
                self.chat.status = Status::Streaming;
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                self.cfg.auto_approve = true;
                let _ = self.cfg.save();
                self.approvals.answer(&req.id, true);
                self.chat.pending = None;
                self.chat.status = Status::Streaming;
                self.chat.notice("auto-approve on for medium risks");
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.approvals.answer(&req.id, false);
                self.chat.pending = None;
                self.chat.status = Status::Streaming;
            }
            _ => {}
        }
    }

    fn send_turn(&mut self, text: String) {
        self.chat.message(Item::User(text.clone()));
        self.chat.status = Status::Streaming;
        self.chat.live = Live::None;
        let token = CancellationToken::new();
        self.cancel = Some(token.clone());
        let _ = self.commands.send(Command::Turn(text, token));
    }

    fn handle_onboarding_key(&mut self, key: KeyEvent) {
        let Some(onboarding) = self.onboarding.as_mut() else {
            return;
        };
        let action = onboarding.handle_key(key, &self.cfg, &self.registry);
        match action {
            Some(Action::Saved(cfg)) => {
                self.cfg = cfg;
                self.palette = theme::get(&self.cfg.theme);
                self.onboarding = None;
                self.onboarding_back = false;
                self.start_chat();
            }
            Some(Action::Cancel) => {
                if self.onboarding_back {
                    self.onboarding = None;
                    self.onboarding_back = false;
                    self.screen = Screen::Chat;
                } else {
                    self.should_quit = true;
                }
            }
            None => {}
        }
    }

    fn open_models(&mut self) {
        if !matches!(self.screen, Screen::Chat) {
            return;
        }
        let providers = self.registry.for_config(&self.cfg);
        let provider_sel = providers
            .iter()
            .position(|p| p.id == self.cfg.provider)
            .unwrap_or(0);
        let mut picker = ModelPicker {
            pane: if providers.is_empty() {
                Pane::Providers
            } else {
                Pane::Models
            },
            provider_sel,
            model_sel: 0,
            provider_query: TextInput::default(),
            model_query: TextInput::default(),
            provider_offset: 0,
            model_offset: 0,
        };
        if let Some(provider) = providers.get(picker.provider_sel) {
            picker.model_sel = provider
                .models
                .iter()
                .position(|m| m.id == self.cfg.model)
                .unwrap_or(0);
        }
        self.overlay = Overlay::Models(picker);
    }

    fn open_sessions(&mut self) {
        if !matches!(self.screen, Screen::Chat) {
            return;
        }
        let items = session::list();
        self.overlay = Overlay::Sessions(SessionPicker {
            items,
            sel: 0,
            offset: 0,
            confirm: None,
        });
    }

    fn handle_model_picker(&mut self, picker: &mut ModelPicker, key: KeyEvent) -> bool {
        let providers = self.registry.for_config(&self.cfg);
        match key.code {
            KeyCode::Esc => false,
            KeyCode::Tab => {
                picker.pane = match picker.pane {
                    Pane::Providers => Pane::Models,
                    Pane::Models => Pane::Providers,
                };
                true
            }
            KeyCode::Up => {
                if matches!(picker.pane, Pane::Providers) {
                    picker.provider_sel = picker.provider_sel.saturating_sub(1);
                } else {
                    picker.model_sel = picker.model_sel.saturating_sub(1);
                }
                true
            }
            KeyCode::Down => {
                if matches!(picker.pane, Pane::Providers) {
                    picker.provider_sel =
                        (picker.provider_sel + 1).min(providers.len().saturating_sub(1));
                } else {
                    let len = self.picker_model_list(picker).len();
                    picker.model_sel = (picker.model_sel + 1).min(len.saturating_sub(1));
                }
                true
            }
            KeyCode::PageUp | KeyCode::PageDown => true,
            KeyCode::Enter => {
                if matches!(picker.pane, Pane::Providers) {
                    picker.model_sel = 0;
                    picker.model_query.clear();
                    picker.pane = Pane::Models;
                    true
                } else {
                    let models = self.picker_model_list(picker);
                    let model = models.get(picker.model_sel).cloned();
                    let provider = providers.get(picker.provider_sel).map(|p| p.id.clone());
                    if let (Some(model), Some(provider)) = (model, provider) {
                        if self.cfg.provider != provider {
                            if provider != "custom" {
                                self.cfg.base_url = None;
                            }
                            self.cfg.api_key.clear();
                            self.cfg.project = None;
                        }
                        self.cfg.provider = provider;
                        self.cfg.model = model.id.clone();
                        if !model.reasoning || model.efforts.is_empty() {
                            self.cfg.effort = Effort::Auto;
                        }
                        let _ = self.cfg.save();
                        let _ = self.commands.send(Command::Reconfigure);
                        self.chat.notice(format!("model: {}", model.name));
                    }
                    false
                }
            }
            KeyCode::Backspace => {
                if matches!(picker.pane, Pane::Providers) {
                    picker.provider_query.backspace();
                    picker.provider_sel = 0;
                } else {
                    picker.model_query.backspace();
                    picker.model_sel = 0;
                }
                true
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                if matches!(picker.pane, Pane::Providers) {
                    picker.provider_query.insert(c);
                    picker.provider_sel = 0;
                } else {
                    picker.model_query.insert(c);
                    picker.model_sel = 0;
                }
                true
            }
            _ => true,
        }
    }

    pub fn picker_model_list(&self, picker: &ModelPicker) -> Vec<rixagent_core::Model> {
        let providers = self.registry.for_config(&self.cfg);
        let Some(provider) = providers.get(picker.provider_sel) else {
            return Vec::new();
        };
        let query = picker.model_query.value().to_lowercase();
        provider
            .models
            .iter()
            .filter(|m| {
                query.is_empty()
                    || m.name.to_lowercase().contains(&query)
                    || m.id.to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }

    pub fn picker_provider_list(&self, picker: &ModelPicker) -> Vec<rixagent_core::Provider> {
        let query = picker.provider_query.value().to_lowercase();
        self.registry
            .for_config(&self.cfg)
            .into_iter()
            .filter(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.id.to_lowercase().contains(&query)
                    || p.models
                        .iter()
                        .any(|m| m.id.to_lowercase().contains(&query))
            })
            .collect()
    }

    fn handle_session_picker(&mut self, picker: &mut SessionPicker, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc => false,
            KeyCode::Up => {
                picker.sel = picker.sel.saturating_sub(1);
                true
            }
            KeyCode::Down => {
                picker.sel = (picker.sel + 1).min(picker.items.len().saturating_sub(1));
                true
            }
            KeyCode::Enter => {
                if let Some(meta) = picker.items.get(picker.sel) {
                    let id = meta.id.clone();
                    let _ = self.commands.send(Command::LoadSession(id));
                    self.chat = ChatState::new(self.cfg.effort);
                    self.chat.notice(format!("loading {}", meta.title));
                }
                false
            }
            KeyCode::Char('n') => {
                self.new_session();
                false
            }
            KeyCode::Char('d') => {
                if let Some(meta) = picker.items.get(picker.sel) {
                    if picker.confirm.as_deref() == Some(meta.id.as_str()) {
                        let _ = session::delete(&meta.id);
                        picker.items = session::list();
                        picker.sel = picker.sel.saturating_sub(1);
                        picker.confirm = None;
                    } else {
                        picker.confirm = Some(meta.id.clone());
                    }
                }
                true
            }
            _ => true,
        }
    }

    fn cycle_theme(&mut self) {
        let next = theme::next(self.palette.name);
        self.palette = next;
        self.cfg.theme = next.name.to_string();
        let _ = self.cfg.save();
        self.chat.notice(format!("theme: {}", next.name));
    }

    fn cycle_effort(&mut self) {
        self.cfg.effort = self.cfg.effort.cycle();
        self.chat.effort = self.cfg.effort;
        let _ = self.cfg.save();
        let _ = self.commands.send(Command::Reconfigure);
        self.chat
            .notice(format!("effort: {}", self.cfg.effort.label()));
    }

    fn handle_slash(&mut self, line: &str) -> bool {
        if !line.starts_with('/') {
            return false;
        }
        let mut parts = line.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("").trim();
        match cmd {
            "/help" | "/?" => self.overlay = Overlay::Help,
            "/model" | "/models" => self.open_models(),
            "/sessions" => self.open_sessions(),
            "/new" | "/clear" => self.new_session(),
            "/effort" if arg.is_empty() => self.cycle_effort(),
            "/effort" => match arg.parse::<Effort>() {
                Ok(effort) => {
                    self.cfg.effort = effort;
                    let _ = self.cfg.save();
                    self.chat.effort = effort;
                    let _ = self.commands.send(Command::Reconfigure);
                    self.chat.notice(format!("effort: {}", effort.label()));
                }
                Err(e) => self.chat.notice(e.to_string()),
            },
            "/theme" if arg.is_empty() => self.cycle_theme(),
            "/theme" => {
                if self.theme_names.contains(&arg) {
                    self.palette = theme::get(arg);
                    self.cfg.theme = arg.to_string();
                    let _ = self.cfg.save();
                    self.chat.notice(format!("theme: {arg}"));
                } else {
                    self.chat.notice(format!("unknown theme `{arg}`"));
                }
            }
            "/config" | "/onboard" => {
                self.onboarding = Some(Onboarding::fresh(&self.cfg, &self.registry));
                self.onboarding_back = true;
                self.screen = Screen::Onboarding;
            }
            "/key" => {
                self.onboarding = Some(Onboarding::key_only(&self.cfg, &self.registry));
                self.onboarding_back = true;
                self.screen = Screen::Onboarding;
            }
            "/tools" => {
                let names: Vec<&str> = rixagent_core::tools::all()
                    .iter()
                    .map(|t| t.name())
                    .collect();
                self.chat
                    .message(Item::Info(format!("tools: {}", names.join(", "))));
            }
            "/cwd" => {
                if let Some(meta) = &self.chat.session {
                    self.chat
                        .message(Item::Info(format!("workspace: {}", meta.cwd)));
                }
            }
            "/compact" => {
                self.chat.message(Item::Info(
                    "context lives in the session file; start /new for a clean window".into(),
                ));
            }
            "/exit" | "/quit" => self.should_quit = true,
            other => {
                let hint = "commands: /model /effort /key /sessions /new /theme /config /tools /cwd /help /exit";
                self.chat
                    .message(Item::Info(format!("unknown command {other}. {hint}")));
            }
        }
        true
    }

    pub fn selected_effort_index(&self) -> usize {
        effort_index(self.cfg.effort)
    }
}

impl App {
    pub fn paste(&mut self, text: &str) {
        if matches!(self.screen, Screen::Onboarding) {
            if let Some(ob) = self.onboarding.as_mut() {
                match ob.step {
                    crate::onboarding::Step::Provider | crate::onboarding::Step::Model => {
                        ob.query.insert_str(text);
                        ob.sel = 0;
                    }
                    crate::onboarding::Step::Key => ob.key.insert_str(text.trim()),
                    crate::onboarding::Step::Effort => {}
                }
            }
            return;
        }
        match &mut self.overlay {
            Overlay::Models(picker) => {
                match picker.pane {
                    Pane::Providers => {
                        picker.provider_query.insert_str(text);
                        picker.provider_sel = 0;
                    }
                    Pane::Models => {
                        picker.model_query.insert_str(text);
                        picker.model_sel = 0;
                    }
                }
                return;
            }
            Overlay::Sessions(_) | Overlay::Help => return,
            Overlay::None => {}
        }
        if self.chat.pending.is_none() {
            self.input.insert_str(text);
            self.suggest_slash(true);
        }
    }

    pub fn theme_names_slice(&self) -> &[&'static str] {
        &self.theme_names
    }
}
```

=== FILE: crates/tui/src/input.rs ===
```rust
#[derive(Default, Clone, Debug)]
pub struct TextInput {
    chars: Vec<char>,
    cursor: usize,
}

impl TextInput {
    pub fn value(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn set(&mut self, text: &str) {
        self.chars = text.chars().collect();
        self.cursor = self.chars.len();
    }

    pub fn clear(&mut self) {
        self.chars.clear();
        self.cursor = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn insert(&mut self, c: char) {
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
    }

    pub fn insert_str(&mut self, s: &str) {
        for c in s.chars() {
            self.insert(c);
        }
    }

    pub fn newline(&mut self) {
        self.insert('\n');
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        if self.cursor < self.chars.len() {
            self.cursor += 1;
        }
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.chars.len();
    }

    pub fn kill_to_start(&mut self) {
        self.chars.drain(..self.cursor);
        self.cursor = 0;
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn display_before_cursor(&self) -> String {
        self.chars[..self.cursor].iter().collect()
    }

    pub fn masked(&self) -> String {
        let mut out: String = self.chars.iter().map(|_| '•').collect();
        if out.is_empty() {
            out.push(' ');
        }
        out
    }
}
```

=== FILE: crates/tui/src/lib.rs ===
```rust
pub mod app;
pub mod input;
pub mod onboarding;
pub mod theme;
pub mod ui;
pub mod util;
pub mod worker;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::Duration;

use crossterm::cursor::Show;
use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use rixagent_core::types::AgentEvent;
use rixagent_core::{Config, Registry};
use tokio::sync::mpsc::unbounded_channel;

use crate::app::App;
use crate::worker::{Approvals, Command, TuiEvent, Worker};

pub fn run(
    cfg: Config,
    registry: Registry,
    cwd: PathBuf,
    session_id: Option<String>,
) -> rixagent_core::Result<()> {
    run_inner(cfg, registry, cwd, false, session_id)
}

/// Always show the provider/key/model flow, even when a config exists.
pub fn run_onboarding(cfg: Config, registry: Registry, cwd: PathBuf) -> rixagent_core::Result<()> {
    run_inner(cfg, registry, cwd, true, None)
}

fn run_inner(
    cfg: Config,
    registry: Registry,
    cwd: PathBuf,
    force_onboarding: bool,
    initial_session: Option<String>,
) -> rixagent_core::Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(rixagent_core::Error::Terminal(
            "the terminal UI needs an interactive terminal. Run `rixagent --web` and configure in the browser, or start rixagent from a real terminal.".into(),
        ));
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()?;

    let (agent_tx, mut agent_rx) = unbounded_channel::<AgentEvent>();
    let (ui_tx, ui_rx) = std::sync::mpsc::channel::<TuiEvent>();
    let bridge = ui_tx.clone();
    runtime.spawn(async move {
        while let Some(ev) = agent_rx.recv().await {
            if bridge.send(TuiEvent::Agent(ev)).is_err() {
                break;
            }
        }
    });

    let (cmd_tx, cmd_rx) = unbounded_channel::<Command>();
    let approvals = Approvals::default();
    let worker = Worker {
        cfg: cfg.clone(),
        registry: registry.clone(),
        cwd,
        agent: None,
        events: agent_tx,
        ui: ui_tx,
        approvals: approvals.clone(),
    };
    runtime.spawn(worker.run(cmd_rx));

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        default_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableBracketedPaste)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = match Terminal::new(backend) {
        Ok(terminal) => terminal,
        Err(error) => {
            restore_terminal();
            return Err(error.into());
        }
    };

    // Termux and some ptys briefly report 0x0. Wait for a real size instead of
    // showing an empty alternate screen.
    let mut size = match terminal.size() {
        Ok(size) => size,
        Err(error) => {
            restore_terminal();
            return Err(error.into());
        }
    };
    for _ in 0..20 {
        if size.width >= 40 && size.height >= 12 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        size = match terminal.size() {
            Ok(size) => size,
            Err(error) => {
                restore_terminal();
                return Err(error.into());
            }
        };
    }
    if size.width < 40 || size.height < 12 {
        restore_terminal();
        return Err(rixagent_core::Error::Terminal(format!(
            "terminal reported {}x{}; resize it to at least 40x12 and retry. In Termux, reopen the terminal or run `stty rows 24 cols 80`.",
            size.width, size.height
        )));
    }

    let mut app = App::new(
        cfg,
        registry,
        cmd_tx,
        approvals,
        ui_rx,
        force_onboarding,
        initial_session,
    );
    let result = event_loop(&mut terminal, &mut app);

    restore_terminal();
    result
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut stdout = std::io::stdout();
    let _ = execute!(stdout, DisableBracketedPaste, LeaveAlternateScreen, Show);
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
) -> rixagent_core::Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;
        app.tick = app.tick.wrapping_add(1);
        if event::poll(Duration::from_millis(60))? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => app.handle_key(key),
                Event::Paste(text) => app.paste(&text),
                _ => {}
            }
        }
        app.poll_events();
        if app.should_quit {
            break;
        }
    }
    Ok(())
}
```

=== FILE: crates/tui/src/onboarding.rs ===
```rust
use rixagent_core::config::Config;
use rixagent_core::registry::{Model, Provider, Registry};
use rixagent_core::types::Effort;

use crate::input::TextInput;

pub const POPULAR: &[&str] = &[
    "anthropic",
    "openai",
    "google",
    "openrouter",
    "opencode",
    "deepseek",
    "groq",
    "mistral",
    "xai",
    "alibaba",
    "moonshotai",
    "zhipuai",
    "cerebras",
    "lmstudio",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Provider,
    Key,
    Model,
    Effort,
}

pub enum Action {
    Saved(Config),
    Cancel,
}

pub struct Onboarding {
    pub step: Step,
    pub query: TextInput,
    pub key: TextInput,
    pub sel: usize,
    pub offset: usize,
    pub provider: Option<Provider>,
    pub model: Option<Model>,
    pub effort_sel: usize,
    pub env_found: Option<String>,
    pub notice: Option<String>,
    pub key_value: String,
    pub reconfigure: bool,
}

impl Onboarding {
    pub fn new(_cfg: &Config) -> Self {
        Onboarding {
            step: Step::Provider,
            query: TextInput::default(),
            key: TextInput::default(),
            sel: 0,
            offset: 0,
            provider: None,
            model: None,
            effort_sel: 0,
            env_found: None,
            notice: None,
            key_value: String::new(),
            reconfigure: false,
        }
    }

    pub fn resume(cfg: &Config, registry: &Registry) -> Self {
        let mut ob = Self::new(cfg);
        ob.reconfigure = !cfg.provider.is_empty();
        let Some(provider) = registry.provider(&cfg.provider) else {
            return ob;
        };
        ob.provider = Some(provider.clone());
        ob.env_found = detected_env(provider);
        if cfg.key_for(provider).is_none() {
            ob.step = Step::Key;
            return ob;
        }
        if let Some(model) = provider.models.iter().find(|m| m.id == cfg.model) {
            ob.model = Some(model.clone());
            ob.effort_sel = effort_index(cfg.effort);
            ob.step = Step::Effort;
        } else {
            ob.step = Step::Model;
        }
        ob
    }

    /// Jump straight to the key field for the current provider.
    pub fn key_only(cfg: &Config, registry: &Registry) -> Self {
        let mut ob = Self::resume(cfg, registry);
        ob.reconfigure = true;
        let Some(provider) = registry.provider(&cfg.provider) else {
            return Self::fresh(cfg, registry);
        };
        ob.provider = Some(provider.clone());
        ob.env_found = detected_env(provider);
        ob.key.clear();
        ob.key_value.clear();
        ob.notice = Some(format!("paste a new key for {}", provider.name));
        ob.step = Step::Key;
        ob
    }

    /// Start at the provider list for an explicit `--onboard`, even when a
    /// half-configured file exists, with the current provider preselected.
    pub fn fresh(cfg: &Config, registry: &Registry) -> Self {
        let mut ob = Self::new(cfg);
        ob.reconfigure = true;
        if let Some(provider) = registry.provider(&cfg.provider) {
            ob.provider = Some(provider.clone());
            let list = ob.providers(registry);
            ob.sel = list
                .iter()
                .position(|entry| entry.id == provider.id)
                .unwrap_or(0);
        }
        ob
    }

    pub fn providers<'a>(&self, registry: &'a Registry) -> Vec<&'a Provider> {
        let query = self.query.value().to_lowercase();
        let mut list: Vec<&Provider> = registry
            .providers
            .iter()
            .filter(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.id.to_lowercase().contains(&query)
                    || p.models
                        .iter()
                        .any(|m| m.id.to_lowercase().contains(&query))
            })
            .collect();
        list.sort_by_key(|p| {
            POPULAR
                .iter()
                .position(|id| *id == p.id)
                .unwrap_or(usize::MAX)
        });
        list
    }

    pub fn models(&self) -> Vec<&Model> {
        let Some(provider) = &self.provider else {
            return Vec::new();
        };
        let query = self.query.value().to_lowercase();
        provider
            .models
            .iter()
            .filter(|m| {
                query.is_empty()
                    || m.name.to_lowercase().contains(&query)
                    || m.id.to_lowercase().contains(&query)
            })
            .collect()
    }

    pub fn move_sel(&mut self, delta: i32, len: usize) {
        if len == 0 {
            self.sel = 0;
            return;
        }
        let len_i = len as i32;
        let next = (self.sel as i32 + delta).rem_euclid(len_i);
        self.sel = next as usize;
    }

    pub fn handle_key(
        &mut self,
        key: crossterm::event::KeyEvent,
        cfg: &Config,
        registry: &Registry,
    ) -> Option<Action> {
        use crossterm::event::{KeyCode, KeyModifiers};
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match self.step {
            Step::Provider => {
                let list_len = self.providers(registry).len();
                match key.code {
                    KeyCode::Esc => return Some(Action::Cancel),
                    KeyCode::Up => self.move_sel(-1, list_len),
                    KeyCode::Down => self.move_sel(1, list_len),
                    KeyCode::PageUp => self.move_sel(-10, list_len),
                    KeyCode::PageDown => self.move_sel(10, list_len),
                    KeyCode::Enter => {
                        let list = self.providers(registry);
                        if let Some(p) = list.get(self.sel).cloned() {
                            self.provider = Some(p.clone());
                            self.env_found = p
                                .env
                                .iter()
                                .find(|v| std::env::var(v).map(|s| !s.is_empty()).unwrap_or(false))
                                .cloned();
                            self.query.clear();
                            self.sel = 0;
                            self.step = Step::Key;
                        }
                    }
                    KeyCode::Backspace => {
                        self.query.backspace();
                        self.sel = 0;
                    }
                    KeyCode::Char(c) if !ctrl => {
                        self.query.insert(c);
                        self.sel = 0;
                    }
                    _ => {}
                }
                None
            }
            Step::Key => {
                match key.code {
                    KeyCode::Esc => {
                        self.step = Step::Provider;
                        self.key.clear();
                        self.key_value.clear();
                    }
                    KeyCode::Enter => {
                        let typed = self.key.value();
                        let has_env = self.env_found.is_some();
                        let local = self
                            .provider
                            .as_ref()
                            .map(|p| p.api.contains("127.0.0.1") || p.api.contains("localhost"))
                            .unwrap_or(false);
                        if typed.trim().is_empty() && !has_env && !local {
                            self.notice = Some(format!(
                                "paste a key{}",
                                self.provider
                                    .as_ref()
                                    .and_then(|p| p.env.first())
                                    .map(|v| format!(" (or set {v})"))
                                    .unwrap_or_default()
                            ));
                            return None;
                        }
                        self.key_value = typed.trim().to_string();
                        self.key.clear();
                        self.query.clear();
                        self.sel = 0;
                        self.notice = None;
                        self.step = Step::Model;
                    }
                    KeyCode::Backspace => self.key.backspace(),
                    KeyCode::Delete => self.key.delete(),
                    KeyCode::Left => self.key.left(),
                    KeyCode::Right => self.key.right(),
                    KeyCode::Home => self.key.home(),
                    KeyCode::End => self.key.end(),
                    KeyCode::Char('v') if ctrl => {}
                    KeyCode::Char(c) if !ctrl => self.key.insert(c),
                    _ => {}
                }
                None
            }
            Step::Model => {
                let list_len = self.models().len();
                match key.code {
                    KeyCode::Esc => {
                        self.step = Step::Key;
                        self.query.clear();
                        self.sel = 0;
                    }
                    KeyCode::Up => self.move_sel(-1, list_len),
                    KeyCode::Down => self.move_sel(1, list_len),
                    KeyCode::PageUp => self.move_sel(-10, list_len),
                    KeyCode::PageDown => self.move_sel(10, list_len),
                    KeyCode::Enter => {
                        let models = self.models();
                        if let Some(m) = models.get(self.sel).copied().cloned() {
                            self.model = Some(m);
                            self.effort_sel = 0;
                            self.query.clear();
                            self.sel = 0;
                            self.step = Step::Effort;
                        }
                    }
                    KeyCode::Backspace => {
                        self.query.backspace();
                        self.sel = 0;
                    }
                    KeyCode::Char(c) if !ctrl => {
                        self.query.insert(c);
                        self.sel = 0;
                    }
                    _ => {}
                }
                None
            }
            Step::Effort => {
                let options = self.effort_options();
                match key.code {
                    KeyCode::Esc => {
                        self.step = Step::Model;
                        self.sel = 0;
                    }
                    KeyCode::Up => {
                        self.effort_sel = self.effort_sel.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        self.effort_sel =
                            (self.effort_sel + 1).min(options.len().saturating_sub(1));
                    }
                    KeyCode::Enter => {
                        return self.finish(cfg);
                    }
                    _ => {}
                }
                None
            }
        }
    }

    pub fn effort_options(&self) -> Vec<Effort> {
        match &self.model {
            Some(model) if model.reasoning && !model.efforts.is_empty() => Effort::ALL.to_vec(),
            _ => vec![Effort::Auto],
        }
    }

    pub fn chosen_effort(&self) -> Effort {
        self.effort_options()
            .get(self.effort_sel)
            .copied()
            .unwrap_or(Effort::Auto)
    }

    fn finish(&self, base: &Config) -> Option<Action> {
        let provider = self.provider.as_ref()?;
        let model = self.model.as_ref()?;
        let mut cfg = base.clone();
        cfg.provider = provider.id.clone();
        cfg.model = model.id.clone();
        cfg.effort = self.chosen_effort();
        cfg.base_url = None;
        cfg.api_key.clear();
        cfg.project = if provider.id == "wandb" {
            base.project.clone()
        } else {
            None
        };
        if !self.key_value.is_empty() {
            cfg.keys.insert(provider.id.clone(), self.key_value.clone());
        }
        if cfg.save().is_err() {
            return None;
        }
        Some(Action::Saved(cfg))
    }
}

fn detected_env(provider: &Provider) -> Option<String> {
    provider
        .env
        .iter()
        .find(|var| std::env::var(var).map(|v| !v.is_empty()).unwrap_or(false))
        .cloned()
}

pub fn effort_index(effort: Effort) -> usize {
    Effort::ALL.iter().position(|e| *e == effort).unwrap_or(0)
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    fn saved(ob: Onboarding, cfg: &Config) -> Config {
        match ob.finish(cfg) {
            Some(Action::Saved(saved)) => saved,
            _ => panic!("onboarding did not finish"),
        }
    }

    #[test]
    fn coreweave_finish_stores_project_and_clears_the_old_endpoint() {
        let registry = Registry::snapshot().unwrap();
        let provider = registry.provider("wandb").unwrap().clone();
        let model = provider.models[0].clone();
        let mut cfg = Config::default();
        cfg.base_url = Some("http://127.0.0.1:9/old".into());
        cfg.api_key = "legacy".into();
        cfg.project = Some("acme/agent".into());
        let mut ob = Onboarding::new(&cfg);
        ob.provider = Some(provider);
        ob.model = Some(model);
        ob.key_value = "sk-new".into();
        let saved = saved(ob, &cfg);
        assert_eq!(saved.project.as_deref(), Some("acme/agent"));
        assert!(saved.base_url.is_none());
        assert!(saved.api_key.is_empty());
        assert_eq!(saved.keys.get("wandb").map(String::as_str), Some("sk-new"));
    }

    #[test]
    fn other_providers_clear_the_project() {
        let registry = Registry::snapshot().unwrap();
        let provider = registry.provider("anthropic").unwrap().clone();
        let model = provider.models[0].clone();
        let mut cfg = Config::default();
        cfg.project = Some("acme/agent".into());
        let mut ob = Onboarding::new(&cfg);
        ob.provider = Some(provider);
        ob.model = Some(model);
        ob.key_value = "sk-ant".into();
        let saved = saved(ob, &cfg);
        assert!(saved.project.is_none());
    }
}
```

=== FILE: crates/tui/src/theme.rs ===
```rust
use ratatui::style::Color;

/// Colour roles used by the whole UI.
///
/// * `bg`     – painted behind every cell (`Color::Reset` keeps the terminal's own).
/// * `fg`     – body text.
/// * `dim`    – secondary text, hints, metadata.
/// * `accent` – the signature colour (prompts, selection, brand).
/// * `glow`   – the hot highlight (cursor, active pulse, banner top).
/// * `edge`   – borders, rules and gutters.
/// * `panel`  – raised surfaces (code blocks, modals).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub name: &'static str,
    pub bg: Color,
    pub fg: Color,
    pub dim: Color,
    pub accent: Color,
    pub glow: Color,
    pub edge: Color,
    pub ok: Color,
    pub warn: Color,
    pub err: Color,
    pub panel: Color,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

/// Compact constructor for the stock (non-hacker) themes: they keep the
/// terminal background and reuse `accent`/`dim` for glow/edge.
#[allow(clippy::too_many_arguments)]
const fn stock(
    name: &'static str,
    fg: Color,
    dim: Color,
    accent: Color,
    ok: Color,
    warn: Color,
    err: Color,
    panel: Color,
) -> Palette {
    Palette {
        name,
        bg: Color::Reset,
        fg,
        dim,
        accent,
        glow: accent,
        edge: dim,
        ok,
        warn,
        err,
        panel,
    }
}

pub const THEMES: &[Palette] = &[
    // ── RIX signature: FSociety red on near-black ────────────────────────
    Palette {
        name: "fsociety",
        bg: rgb(0x07, 0x05, 0x05),
        fg: rgb(0xec, 0xe6, 0xe6),
        dim: rgb(0x93, 0x78, 0x78),
        accent: rgb(0xff, 0x2a, 0x2a),
        glow: rgb(0xff, 0x6b, 0x6b),
        edge: rgb(0x8a, 0x14, 0x18),
        ok: rgb(0x4d, 0xff, 0x88),
        warn: rgb(0xff, 0xb4, 0x2e),
        err: rgb(0xff, 0x2e, 0x7e),
        panel: rgb(0x16, 0x07, 0x08),
    },
    // Deeper, darker crimson. Easier on the eyes in a dark room.
    Palette {
        name: "blood",
        bg: rgb(0x00, 0x00, 0x00),
        fg: rgb(0xd9, 0xcf, 0xcf),
        dim: rgb(0x7a, 0x60, 0x60),
        accent: rgb(0xd1, 0x10, 0x1c),
        glow: rgb(0xff, 0x3b, 0x3b),
        edge: rgb(0x5e, 0x0b, 0x10),
        ok: rgb(0x3c, 0xd0, 0x70),
        warn: rgb(0xe8, 0xa1, 0x30),
        err: rgb(0xff, 0x44, 0x88),
        panel: rgb(0x10, 0x04, 0x05),
    },
    // Classic green phosphor terminal.
    Palette {
        name: "matrix",
        bg: rgb(0x00, 0x05, 0x02),
        fg: rgb(0xc8, 0xf5, 0xd6),
        dim: rgb(0x4f, 0x8a, 0x66),
        accent: rgb(0x00, 0xff, 0x6a),
        glow: rgb(0x9a, 0xff, 0xc0),
        edge: rgb(0x0b, 0x6b, 0x38),
        ok: rgb(0x00, 0xff, 0x6a),
        warn: rgb(0xf6, 0xd3, 0x2d),
        err: rgb(0xff, 0x3b, 0x4e),
        panel: rgb(0x03, 0x14, 0x0b),
    },
    stock(
        "tokyo-night",
        rgb(0xc0, 0xca, 0xf5),
        rgb(0x56, 0x5f, 0x89),
        rgb(0x7a, 0xa2, 0xf7),
        rgb(0x9e, 0xce, 0x6a),
        rgb(0xe0, 0xaf, 0x68),
        rgb(0xf7, 0x76, 0x8e),
        rgb(0x1a, 0x1b, 0x26),
    ),
    stock(
        "catppuccin",
        rgb(0xcd, 0xd6, 0xf4),
        rgb(0x7f, 0x84, 0x9c),
        rgb(0x89, 0xb4, 0xfa),
        rgb(0xa6, 0xe3, 0xa1),
        rgb(0xf9, 0xe2, 0xaf),
        rgb(0xf3, 0x8b, 0xa8),
        rgb(0x1e, 0x1e, 0x2e),
    ),
    stock(
        "gruvbox",
        rgb(0xeb, 0xdb, 0xb2),
        rgb(0x92, 0x83, 0x74),
        rgb(0x83, 0xa5, 0x98),
        rgb(0xb8, 0xbb, 0x26),
        rgb(0xfa, 0xbd, 0x2f),
        rgb(0xfb, 0x49, 0x34),
        rgb(0x28, 0x28, 0x28),
    ),
    stock(
        "nord",
        rgb(0xd8, 0xde, 0xe9),
        rgb(0x61, 0x6e, 0x88),
        rgb(0x88, 0xc0, 0xd0),
        rgb(0xa3, 0xbe, 0x8c),
        rgb(0xeb, 0xcb, 0x8b),
        rgb(0xbf, 0x61, 0x6a),
        rgb(0x2e, 0x34, 0x40),
    ),
    stock(
        "vercel",
        rgb(0xed, 0xed, 0xed),
        rgb(0x8f, 0x8f, 0x8f),
        rgb(0x52, 0xae, 0xff),
        rgb(0x45, 0xa2, 0x9f),
        rgb(0xf7, 0x5e, 0x00),
        rgb(0xff, 0x00, 0x89),
        rgb(0x16, 0x16, 0x16),
    ),
    stock(
        "rosepine",
        rgb(0xe0, 0xde, 0xf4),
        rgb(0x6e, 0x6a, 0x86),
        rgb(0xc4, 0xa7, 0xf5),
        rgb(0x9c, 0xcf, 0xd8),
        rgb(0xf6, 0xc1, 0x77),
        rgb(0xeb, 0x6f, 0x92),
        rgb(0x1f, 0x1d, 0x2e),
    ),
    stock(
        "amoled",
        rgb(0xf2, 0xf2, 0xf2),
        rgb(0x7a, 0x7a, 0x7a),
        rgb(0x4c, 0x9a, 0xff),
        rgb(0x2f, 0xd0, 0x6f),
        rgb(0xff, 0xc4, 0x2e),
        rgb(0xff, 0x3b, 0x30),
        Color::Black,
    ),
];

/// Look a theme up by name. The old default (`opencode`) and any unknown
/// name resolve to the signature `fsociety` theme, so existing configs pick
/// up the new look without editing anything.
pub fn get(name: &str) -> Palette {
    THEMES
        .iter()
        .find(|t| t.name == name)
        .copied()
        .unwrap_or(THEMES[0])
}

pub fn next(name: &str) -> Palette {
    let idx = THEMES.iter().position(|t| t.name == name).unwrap_or(0);
    THEMES[(idx + 1) % THEMES.len()]
}

pub fn names() -> Vec<&'static str> {
    THEMES.iter().map(|t| t.name).collect()
}

/// Linear blend between two RGB colours (`t` in 0.0..=1.0). Non-RGB colours
/// are returned unchanged so stock/ANSI themes degrade gracefully.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) => {
            let t = t.clamp(0.0, 1.0);
            let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
            Color::Rgb(lerp(ar, br), lerp(ag, bg), lerp(ab, bb))
        }
        _ => a,
    }
}
```

=== FILE: crates/tui/src/ui.rs ===
````rust
//! 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍 terminal UI: red-on-black, FSociety-flavoured.
//!
//! Design language
//! * one signature colour (`accent`) with a hot `glow` for things that are
//!   alive (cursor, active pulse, banner top) and a dark `edge` for structure;
//! * structure is drawn with thin box characters: gutters, tool cards, rules;
//! * the only animation is purposeful: a scanner pulse on the rule while the
//!   agent works, a breathing composer border, a blinking stream cursor and a
//!   short glitch + scan sweep on the idle banner;
//! * every glyph has an ASCII fallback through `util::sym` (`TERMAGENT_ASCII`).

use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

use rixagent_core::types::{ApprovalRequest, Effort, Risk};

use crate::app::{
    App, ChatState, Item, Live, ModelPicker, Overlay, Pane, Screen, SessionPicker, Status,
};
use crate::onboarding::{Onboarding, Step};
use crate::theme::{self, Palette};
use crate::util::{self, ellipsize, sym, word_width, wrap};

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let p = &app.palette;
    // Paint the whole screen once so every themed cell shares the background.
    f.render_widget(
        Block::default().style(Style::default().bg(p.bg).fg(p.fg)),
        area,
    );
    match app.screen {
        Screen::Onboarding => draw_onboarding(f, app, area),
        Screen::Chat => draw_chat(f, app, area),
    }
    match &app.overlay {
        Overlay::None => {}
        Overlay::Models(picker) => draw_models(f, app, picker, area),
        Overlay::Sessions(picker) => draw_sessions(f, app, picker, area),
        Overlay::Help => draw_help(f, app, area),
    }
    if let Some(req) = &app.chat.pending {
        draw_approval(f, app, req, area);
    }
}

// ───────────────────────────── styles ─────────────────────────────────────

fn base(p: &Palette) -> Style {
    Style::default().fg(p.fg)
}

fn dim(p: &Palette) -> Style {
    Style::default().fg(p.dim)
}

fn accent(p: &Palette) -> Style {
    Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
}

fn glow(p: &Palette) -> Style {
    Style::default().fg(p.glow).add_modifier(Modifier::BOLD)
}

fn edge(p: &Palette) -> Style {
    Style::default().fg(p.edge)
}

/// Inverse tag: dark text on a solid colour. Used for the brand mark, modal
/// title bars and the ERR badge.
fn tag(color: Color) -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(color)
        .add_modifier(Modifier::BOLD)
}

/// Background of the highlighted row in any list.
fn sel_bg(p: &Palette) -> Color {
    theme::mix(p.panel, p.accent, 0.24)
}

/// Smooth 0..1..0 oscillation between two colours.
fn pulse(a: Color, b: Color, tick: usize, period: usize) -> Color {
    let period = period.max(2);
    let phase = (tick % period) as f32 / period as f32;
    let t = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    theme::mix(a, b, t)
}

fn risk_style(p: &Palette, risk: Risk) -> (&'static str, Style) {
    match risk {
        Risk::Low => ("low", dim(p)),
        Risk::Medium => ("medium", Style::default().fg(p.warn)),
        Risk::High => (
            "high",
            Style::default().fg(p.err).add_modifier(Modifier::BOLD),
        ),
    }
}

// ───────────────────────────── line helpers ───────────────────────────────

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|s| word_width(&s.content)).sum()
}

fn hline(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let gap = width.saturating_sub(spans_width(&left) + spans_width(&right));
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right);
    Line::from(spans)
}

/// Pad a line with `bg` up to `width` so it reads as a solid block.
fn fill(mut spans: Vec<Span<'static>>, width: usize, bg: Color) -> Line<'static> {
    let gap = width.saturating_sub(spans_width(&spans));
    if gap > 0 {
        spans.push(Span::styled(" ".repeat(gap), Style::default().bg(bg)));
    }
    Line::from(spans)
}

fn centered_line(mut spans: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let pad = width.saturating_sub(spans_width(&spans)) / 2;
    spans.insert(0, Span::raw(" ".repeat(pad)));
    Line::from(spans)
}

/// `key action · key action` footer, keys in glow, actions dim.
fn hints(p: &Palette, pairs: &[(&str, &str)]) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, (key, desc)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push(Span::styled(" · ", edge(p)));
        }
        out.push(Span::styled(
            (*key).to_string(),
            Style::default().fg(p.glow),
        ));
        if !desc.is_empty() {
            out.push(Span::styled(format!(" {desc}"), dim(p)));
        }
    }
    out
}

fn draw_row(f: &mut Frame, p: &Palette, line: Line<'static>, rect: Rect, selected: bool) {
    let style = if selected {
        Style::default().bg(sel_bg(p))
    } else {
        Style::default()
    };
    f.render_widget(Paragraph::new(line).style(style), rect);
}

fn marker(p: &Palette, selected: bool) -> Span<'static> {
    if selected {
        Span::styled(format!("{} ", sym("▸", ">")), glow(p))
    } else {
        Span::raw("  ")
    }
}

/// The signature rule under the header. Idle: a short bright cap. Working: a
/// scanner pulse sweeping across the full width.
fn rule_line(p: &Palette, width: usize, tick: usize, active: bool) -> Line<'static> {
    let heavy = sym("━", "=");
    let light = sym("─", "-");
    let mut spans = Vec::with_capacity(width);
    if active {
        let reach = 12isize;
        let head = ((tick * 2) % (width + 24)) as isize - reach;
        for i in 0..width {
            let d = (i as isize - head).abs();
            let t = 1.0 - d as f32 / reach as f32;
            if t > 0.0 {
                spans.push(Span::styled(
                    heavy,
                    Style::default().fg(theme::mix(p.edge, p.glow, t)),
                ));
            } else {
                spans.push(Span::styled(light, edge(p)));
            }
        }
    } else {
        for i in 0..width {
            if i < 4 {
                spans.push(Span::styled(heavy, Style::default().fg(p.accent)));
            } else {
                spans.push(Span::styled(light, edge(p)));
            }
        }
    }
    Line::from(spans)
}

fn brand(p: &Palette) -> Vec<Span<'static>> {
    vec![
        Span::raw(" "),
        Span::styled(" 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍 ", tag(p.accent)),
        Span::styled(" 𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍", accent(p)),
        Span::styled(format!(" {} ", rixagent_core::VERSION), dim(p)),
    ]
}

fn status_spans(app: &App) -> Vec<Span<'static>> {
    let p = &app.palette;
    match app.chat.status {
        Status::Idle => vec![
            Span::styled(format!("{} ", sym("●", "*")), Style::default().fg(p.ok)),
            Span::styled("ready", dim(p)),
        ],
        Status::Waiting => vec![
            Span::styled(
                format!("{} ", sym("◆", "!")),
                Style::default().fg(p.warn).add_modifier(Modifier::BOLD),
            ),
            Span::styled("waiting for you", Style::default().fg(p.warn)),
        ],
        Status::Streaming => vec![
            Span::styled(
                format!("{} ", util::spinner(app.tick)),
                Style::default().fg(p.glow),
            ),
            Span::styled("working", Style::default().fg(p.accent)),
        ],
    }
}

// ───────────────────────────── chat screen ────────────────────────────────

struct Boot {
    model: String,
    effort: String,
}

fn draw_chat(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.palette;
    let rows = Layout::vertical([
        Constraint::Length(1), // header
        Constraint::Length(1), // rule
        Constraint::Min(3),    // feed
        Constraint::Length(1), // notice
        Constraint::Length(3), // composer
        Constraint::Length(1), // footer
    ])
    .split(area);
    let (header, ruler, feed, notice, composer, footer) =
        (rows[0], rows[1], rows[2], rows[3], rows[4], rows[5]);

    let title = app
        .chat
        .session
        .as_ref()
        .map(|m| m.title.clone())
        .unwrap_or_else(|| "new session".into());
    let model = app
        .registry
        .model(&app.cfg.provider, &app.cfg.model)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| app.cfg.model.clone());
    let effort = match (app.cfg.effort, app.chat.resolved) {
        (Effort::Auto, Some(r)) if r != Effort::Auto => {
            format!("auto→{}", r.label().to_lowercase())
        }
        (e, _) => e.label().to_lowercase(),
    };

    // header ----------------------------------------------------------------
    let mut left = brand(p);
    left.push(Span::styled(format!("{} ", sym("│", "|")), edge(p)));
    left.push(Span::styled(
        ellipsize(&title, (header.width as usize / 4).clamp(8, 40)),
        base(p),
    ));
    left.push(Span::raw("  "));
    let mut right = vec![
        Span::styled(model.clone(), glow(p)),
        Span::styled(format!(" · {effort} · "), dim(p)),
    ];
    right.extend(status_spans(app));
    right.push(Span::raw(" "));
    f.render_widget(
        Paragraph::new(hline(left, right, header.width as usize)),
        header,
    );
    f.render_widget(
        Paragraph::new(rule_line(
            p,
            ruler.width as usize,
            app.tick,
            app.chat.status == Status::Streaming,
        )),
        ruler,
    );

    // feed ------------------------------------------------------------------
    let boot = Boot {
        model: model.clone(),
        effort: effort.clone(),
    };
    let view = feed.height as usize;
    let lines = feed_lines(&app.chat, p, feed.width as usize, view, app.tick, &boot);
    let total = lines.len();
    let max_scroll = total.saturating_sub(view);
    let back = (app.chat.scroll_back as usize).min(max_scroll);
    let offset = max_scroll.saturating_sub(back);
    let mut paragraph = Paragraph::new(Text::from(lines));
    if offset > 0 {
        paragraph = paragraph.scroll((offset as u16, 0));
    }
    f.render_widget(paragraph, feed);
    if total > view && feed.width > 2 && view > 0 {
        draw_scrollbar(f, p, feed, total, view, offset, max_scroll);
    }

    // notice ----------------------------------------------------------------
    let notice_line = match &app.chat.notice {
        Some((text, at)) if at.elapsed().as_secs() < 4 => Line::from(vec![
            Span::styled(format!(" {} ", sym("▌", "|")), Style::default().fg(p.warn)),
            Span::styled(text.clone(), Style::default().fg(p.warn)),
        ]),
        _ if back > 0 => Line::from(vec![
            Span::styled(format!(" {} ", sym("▲", "^")), dim(p)),
            Span::styled(format!("{back} lines above the latest"), dim(p)),
        ]),
        _ => Line::from(""),
    };
    f.render_widget(Paragraph::new(notice_line), notice);

    // composer --------------------------------------------------------------
    let border = match app.chat.status {
        Status::Streaming => pulse(p.edge, p.glow, app.tick, 16),
        Status::Waiting => p.warn,
        Status::Idle if app.input.is_empty() => p.edge,
        Status::Idle => p.accent,
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled("root@rix", accent(p)),
            Span::styled(":", dim(p)),
            Span::styled("~", glow(p)),
            Span::raw(" "),
        ]));
    let inner = block.inner(composer);
    f.render_widget(block, composer);
    if composer.width >= 40 {
        let mode = match app.chat.status {
            Status::Idle => " ARMED ",
            Status::Streaming => " EXECUTING ",
            Status::Waiting => " AWAITING INPUT ",
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                mode,
                Style::default().fg(border).add_modifier(Modifier::BOLD),
            )))
            .alignment(Alignment::Right),
            Rect {
                x: composer.x + 1,
                y: composer.y,
                width: composer.width.saturating_sub(2),
                height: 1,
            },
        );
    }
    if inner.width > 4 && inner.height > 0 {
        let avail = inner.width.saturating_sub(4) as usize;
        let value = app.input.value().replace('\n', "↵");
        let before = app.input.display_before_cursor().replace('\n', "↵");
        let before_w = word_width(&before);
        let shift = before_w.saturating_sub(avail.saturating_sub(1));
        let visible = util::slice_width(&value, shift, avail);
        let mut spans = vec![
            Span::raw(" "),
            Span::styled(sym("❯", ">"), glow(p)),
            Span::raw(" "),
        ];
        if value.is_empty() {
            spans.push(Span::styled(
                ellipsize("type a prompt, or / for commands", avail),
                dim(p).add_modifier(Modifier::ITALIC),
            ));
        } else {
            spans.push(Span::styled(visible, base(p)));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect { height: 1, ..inner },
        );
        if app.chat.pending.is_none()
            && matches!(app.overlay, Overlay::None)
            && app.chat.status == Status::Idle
        {
            let col = 3 + before_w.saturating_sub(shift);
            let x = inner.x + col.min(inner.width.saturating_sub(1) as usize) as u16;
            f.set_cursor_position((x, inner.y));
        }
    }

    // footer ----------------------------------------------------------------
    let pairs: &[(&str, &str)] = if app.slash_open {
        &[
            ("↑↓", "choose"),
            ("tab", "complete"),
            ("enter", "run"),
            ("esc", "close"),
        ]
    } else if app.chat.status == Status::Streaming {
        &[
            ("esc", "stop"),
            ("↑", "scroll"),
            ("^k", "models"),
            ("^s", "sessions"),
            ("^e", "effort"),
            ("^c", "quit"),
        ]
    } else {
        &[
            ("enter", "send"),
            ("/", "commands"),
            ("^k", "models"),
            ("^s", "sessions"),
            ("^t", "theme"),
            ("/help", ""),
        ]
    };
    let model_ref = app.registry.model(&app.cfg.provider, &app.cfg.model);
    let cost = model_ref.map(|m| app.chat.usage.cost(m));
    let mut right = Vec::new();
    if app.chat.usage.input + app.chat.usage.output > 0 {
        right.push(Span::styled(compact_tokens(app.chat.usage.input), base(p)));
        right.push(Span::styled(" in / ", dim(p)));
        right.push(Span::styled(compact_tokens(app.chat.usage.output), base(p)));
        right.push(Span::styled(" out", dim(p)));
        if let Some(c) = cost {
            right.push(Span::styled(
                format!(" · ${c:.4}"),
                Style::default().fg(p.warn),
            ));
        }
        right.push(Span::raw(" "));
    }
    let mut left = vec![Span::raw(" ")];
    left.extend(hints(p, pairs));
    f.render_widget(
        Paragraph::new(hline(left, right, footer.width as usize)),
        footer,
    );
    draw_slash_menu(f, app, composer, feed);
}

fn draw_scrollbar(
    f: &mut Frame,
    p: &Palette,
    feed: Rect,
    total: usize,
    view: usize,
    offset: usize,
    max_scroll: usize,
) {
    let thumb = (view * view / total).clamp(1, view);
    let top = if max_scroll == 0 {
        0
    } else {
        offset * (view - thumb) / max_scroll
    };
    let x = feed.x + feed.width - 1;
    let buf = f.buffer_mut();
    for row in 0..view {
        let y = feed.y + row as u16;
        let on = row >= top && row < top + thumb;
        let cell = &mut buf[(x, y)];
        if on {
            cell.set_symbol(sym("┃", "#")).set_fg(p.accent);
        } else {
            cell.set_symbol(sym("│", "|"))
                .set_fg(theme::mix(p.bg, p.edge, 0.5));
        }
    }
}

fn draw_slash_menu(f: &mut Frame, app: &App, anchor: Rect, area: Rect) {
    if !app.slash_open {
        return;
    }
    let matches = app.slash_matches();
    if matches.is_empty() {
        return;
    }
    let p = &app.palette;
    let visible = matches.len().min(8);
    let height = (visible as u16 + 2)
        .min(anchor.y.saturating_sub(area.y))
        .max(3);
    let width = anchor.width.saturating_sub(2).clamp(24, 72);
    let rect = Rect {
        x: anchor.x + 1,
        y: anchor.y.saturating_sub(height),
        width,
        height,
    };
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(p.accent))
        .style(Style::default().bg(p.panel).fg(p.fg))
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled(" commands ", tag(p.accent)),
            Span::styled(format!(" {} ", matches.len()), dim(p)),
        ]));
    f.render_widget(block, rect);
    let inner = rect.inner(Margin::new(1, 1));
    let offset = util::window(matches.len(), app.slash_idx, visible);
    for (row, (command, description)) in matches.iter().skip(offset).take(visible).enumerate() {
        let idx = offset + row;
        let selected = idx == app.slash_idx;
        let y = inner.y + row as u16;
        let left = vec![
            marker(p, selected),
            Span::styled(
                format!("{command:<12}"),
                if selected { accent(p) } else { base(p) },
            ),
        ];
        let right = vec![
            Span::styled(
                ellipsize(description, inner.width.saturating_sub(16) as usize),
                dim(p),
            ),
            Span::raw(" "),
        ];
        draw_row(
            f,
            p,
            hline(left, right, inner.width as usize),
            Rect {
                y,
                height: 1,
                ..inner
            },
            selected,
        );
    }
}

fn compact_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1000 {
        format!("{:.1}K", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

// ───────────────────────────── feed ───────────────────────────────────────

fn feed_lines(
    chat: &ChatState,
    p: &Palette,
    width: usize,
    view: usize,
    tick: usize,
    boot: &Boot,
) -> Vec<Line<'static>> {
    let width = width.max(20);
    let inner = width.saturating_sub(2);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let gutter = || Span::styled(format!("  {} ", sym("│", "|")), edge(p));
    let code_fg = theme::mix(p.fg, p.glow, 0.35);

    for (idx, item) in chat.items.iter().enumerate() {
        let live = idx + 1 == chat.items.len();
        match item {
            Item::User(text) => {
                let bg = p.panel;
                for (i, l) in wrap(text, inner.saturating_sub(2)).iter().enumerate() {
                    let prefix = if i == 0 {
                        format!(" {} ", sym("❯", ">"))
                    } else {
                        "   ".into()
                    };
                    lines.push(fill(
                        vec![
                            Span::styled(
                                prefix,
                                Style::default()
                                    .fg(p.glow)
                                    .bg(bg)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                l.clone(),
                                Style::default()
                                    .fg(p.fg)
                                    .bg(bg)
                                    .add_modifier(Modifier::BOLD),
                            ),
                        ],
                        width,
                        bg,
                    ));
                }
                lines.push(Line::from(""));
            }
            Item::Assistant(text) => {
                let streaming = live && chat.live == Live::Assistant;
                if !text.is_empty() || streaming {
                    lines.push(Line::from(vec![
                        Span::raw(" "),
                        Span::styled(sym("◆", "*"), Style::default().fg(p.glow)),
                        Span::styled(" rix", accent(p)),
                    ]));
                }
                let start = lines.len();
                let mut in_code = false;
                for l in text.lines() {
                    let trimmed = l.trim_start();
                    if trimmed.starts_with("```") {
                        in_code = !in_code;
                        if in_code {
                            let lang = trimmed.trim_start_matches('`').trim();
                            if !lang.is_empty() {
                                lines.push(Line::from(vec![
                                    gutter(),
                                    Span::styled(
                                        format!("{} {lang}", sym("▸", ">")),
                                        dim(p).add_modifier(Modifier::ITALIC),
                                    ),
                                ]));
                            }
                        }
                        continue;
                    }
                    if in_code {
                        for w in wrap(l, inner.saturating_sub(2)) {
                            lines.push(fill(
                                vec![
                                    gutter(),
                                    Span::styled(w, Style::default().fg(code_fg).bg(p.panel)),
                                ],
                                width,
                                p.panel,
                            ));
                        }
                        continue;
                    }
                    let (cleaned, bold) = clean_markdown(l);
                    if cleaned.trim().is_empty() {
                        lines.push(Line::from(vec![gutter()]));
                        continue;
                    }
                    let style = if bold { glow(p) } else { base(p) };
                    for (n, w) in wrap(&cleaned, inner.saturating_sub(2))
                        .into_iter()
                        .enumerate()
                    {
                        let mut spans = vec![gutter()];
                        let rest = if n == 0 {
                            w.strip_prefix("• ").map(str::to_string)
                        } else {
                            None
                        };
                        if let Some(rest) = rest {
                            spans.push(Span::styled(format!("{} ", sym("•", "*")), accent(p)));
                            spans.push(Span::styled(rest, style));
                        } else {
                            spans.push(Span::styled(w, style));
                        }
                        lines.push(Line::from(spans));
                    }
                }
                if streaming {
                    if lines.len() == start {
                        lines.push(Line::from(vec![gutter()]));
                    }
                    let on = (tick / 8) % 2 == 0;
                    if let Some(last) = lines.last_mut() {
                        last.spans.push(Span::styled(
                            if on { sym("█", "_") } else { " " },
                            Style::default().fg(p.glow),
                        ));
                    }
                }
                lines.push(Line::from(""));
            }
            Item::Reasoning(text) => {
                let wrapped = wrap(text, inner.saturating_sub(2));
                let mut shown: Vec<String> = wrapped.iter().take(6).cloned().collect();
                if wrapped.len() > 6 {
                    shown.push(format!("… {} more lines of reasoning", wrapped.len() - 6));
                }
                let beat = if live && chat.live == Live::Reasoning {
                    pulse(p.edge, p.glow, tick, 14)
                } else {
                    p.accent
                };
                for (i, l) in shown.iter().enumerate() {
                    let mut spans = Vec::new();
                    if i == 0 {
                        spans.push(Span::styled(
                            format!(" {} ", sym("✻", "*")),
                            Style::default().fg(beat),
                        ));
                        spans.push(Span::styled("thinking ", dim(p)));
                    } else {
                        spans.push(Span::raw("   "));
                    }
                    spans.push(Span::styled(
                        l.clone(),
                        Style::default().fg(p.dim).add_modifier(Modifier::ITALIC),
                    ));
                    lines.push(Line::from(spans));
                }
                lines.push(Line::from(""));
            }
            Item::Tool(card) => {
                let (risk_label, risk_style) = risk_style(p, card.risk);
                let status = if card.running {
                    Span::styled(util::spinner(tick).to_string(), Style::default().fg(p.glow))
                } else if card.ok {
                    Span::styled(
                        if card.elapsed_ms > 0 {
                            format!("{} {}ms", sym("✓", "ok"), card.elapsed_ms)
                        } else {
                            sym("✓", "ok").to_string()
                        },
                        Style::default().fg(p.ok),
                    )
                } else {
                    Span::styled(
                        sym("✖", "x"),
                        Style::default().fg(p.err).add_modifier(Modifier::BOLD),
                    )
                };
                let dot = if card.running {
                    pulse(p.edge, p.glow, tick, 12)
                } else if card.ok {
                    p.ok
                } else {
                    p.err
                };
                let has_output = !card.output.is_empty();
                let top = if has_output {
                    sym("┌─", "+-")
                } else {
                    sym("╶─", "--")
                };
                lines.push(Line::from(vec![
                    Span::raw(" "),
                    Span::styled(top, edge(p)),
                    Span::raw(" "),
                    Span::styled(sym("⏺", "*"), Style::default().fg(dot)),
                    Span::raw(" "),
                    Span::styled(card.name.clone(), base(p).add_modifier(Modifier::BOLD)),
                    Span::raw(" "),
                    Span::styled(ellipsize(&card.summary, (inner / 2).max(20)), dim(p)),
                    Span::raw(" "),
                    Span::styled(format!("[{risk_label}]"), risk_style),
                    Span::raw(" "),
                    status,
                ]));
                if has_output {
                    let mut out_lines: Vec<String> = Vec::new();
                    for l in card.output.lines().take(8) {
                        out_lines.extend(wrap(l, inner.saturating_sub(5)));
                    }
                    if card.output.lines().count() > 8 {
                        out_lines.push("…".into());
                    }
                    let style = if card.ok {
                        dim(p)
                    } else {
                        Style::default().fg(p.err)
                    };
                    let bar = format!(" {}  ", sym("│", "|"));
                    for l in out_lines {
                        lines.push(Line::from(vec![
                            Span::styled(bar.clone(), edge(p)),
                            Span::styled(l, style),
                        ]));
                    }
                    lines.push(Line::from(Span::styled(
                        format!(" {}", sym("└─", "+-")),
                        edge(p),
                    )));
                }
                lines.push(Line::from(""));
            }
            Item::Error(text) => {
                for (i, l) in wrap(text, inner.saturating_sub(6)).iter().enumerate() {
                    let lead = if i == 0 {
                        Span::styled(" ERR ", tag(p.err))
                    } else {
                        Span::raw("     ")
                    };
                    lines.push(Line::from(vec![
                        Span::raw(" "),
                        lead,
                        Span::raw(" "),
                        Span::styled(l.clone(), Style::default().fg(p.err)),
                    ]));
                }
                lines.push(Line::from(""));
            }
            Item::Info(text) => {
                for (i, l) in wrap(text, inner.saturating_sub(5)).into_iter().enumerate() {
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(if i == 0 { "// " } else { "   " }, edge(p)),
                        Span::styled(l, dim(p)),
                    ]));
                }
                lines.push(Line::from(""));
            }
        }
    }

    if chat.items.is_empty() {
        lines.extend(empty_state(p, width, view, tick, boot));
    }
    if chat.status == Status::Streaming && matches!(chat.items.last(), Some(Item::User(_))) {
        const VERBS: [&str; 4] = ["thinking", "tracing", "probing", "decoding"];
        let verb = VERBS[(tick / 30) % VERBS.len()];
        let dots = ".".repeat((tick / 5) % 4);
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                format!("{} ", util::spinner(tick)),
                Style::default().fg(p.glow),
            ),
            Span::styled(
                format!("{verb}{dots}"),
                Style::default().fg(p.dim).add_modifier(Modifier::ITALIC),
            ),
        ]));
    }
    lines
}

// ───────────────────────────── banner / empty state ───────────────────────

const BANNER: [&str; 6] = [
    "██████╗ ██╗██╗  ██╗",
    "██╔══██╗██║╚██╗██╔╝",
    "██████╔╝██║ ╚███╔╝ ",
    "██╔══██╗██║ ██╔██╗ ",
    "██║  ██║██║██╔╝ ██╗",
    "╚═╝  ╚═╝╚═╝╚═╝  ╚═╝",
];

const BANNER_ASCII: [&str; 3] = ["+-+ +-+ +-+", "|R| |I| |X|", "+-+ +-+ +-+"];

/// Split one banner row into runs so the solid glyphs get the gradient colour
/// and the box-drawing "shadow" glyphs get the dark edge colour.
fn banner_spans(row: &str, fill_color: Color, shadow: Color) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut run = String::new();
    let mut run_solid = true;
    for ch in row.chars() {
        let solid = if ch == ' ' {
            run_solid
        } else {
            !matches!(ch, '╗' | '╔' | '║' | '═' | '╝' | '╚')
        };
        if !run.is_empty() && solid != run_solid {
            let color = if run_solid { fill_color } else { shadow };
            out.push(Span::styled(
                std::mem::take(&mut run),
                Style::default().fg(color),
            ));
        }
        run_solid = solid;
        run.push(ch);
    }
    if !run.is_empty() {
        let color = if run_solid { fill_color } else { shadow };
        out.push(Span::styled(run, Style::default().fg(color)));
    }
    out
}

fn banner_lines(p: &Palette, width: usize, tick: usize) -> Vec<Line<'static>> {
    let rows: &[&str] = if util::ascii() {
        &BANNER_ASCII
    } else {
        &BANNER
    };
    let n = rows.len();
    let banner_w = rows.iter().map(|r| word_width(r)).max().unwrap_or(0);
    let base_pad = width.saturating_sub(banner_w) / 2;
    // A bright row sweeps top to bottom, then rests for a few beats.
    let scan = (tick / 3) % (n + 8);
    // Every ~6s one row glitches sideways for four frames.
    let g = tick % 110;
    let glitch_row = if g < 4 {
        Some((tick / 110 * 5 + 1) % n)
    } else {
        None
    };
    let mut out = Vec::with_capacity(n);
    for (i, row) in rows.iter().enumerate() {
        let t = if n > 1 {
            i as f32 / (n - 1) as f32
        } else {
            0.0
        };
        let mut fill_color = theme::mix(p.glow, p.accent, t);
        let mut pad = base_pad as isize;
        if i == scan {
            fill_color = p.fg;
        }
        if glitch_row == Some(i) {
            fill_color = p.err;
            pad += if g % 2 == 0 { 1 } else { -1 };
        }
        let mut spans = vec![Span::raw(" ".repeat(pad.max(0) as usize))];
        spans.extend(banner_spans(row, fill_color, p.edge));
        out.push(Line::from(spans));
    }
    out
}

fn empty_state(
    p: &Palette,
    width: usize,
    view: usize,
    tick: usize,
    boot: &Boot,
) -> Vec<Line<'static>> {
    let tagline = centered_line(
        vec![
            Span::styled("𖤍 𝙍𝙄𝙓Ø𝙏𝙃 𖤍", accent(p)),
            Span::styled(" · your terminal agent", dim(p)),
        ],
        width,
    );
    let greeting = centered_line(
        vec![Span::styled(
            "hello, friend. the workspace is yours.",
            base(p).add_modifier(Modifier::ITALIC),
        )],
        width,
    );

    // Too small for the banner: a compact welcome.
    if view < 12 || width < 24 {
        return vec![
            Line::from(""),
            tagline,
            greeting,
            Line::from(""),
            centered_line(
                vec![Span::styled(
                    ellipsize("ctrl+k picks any model", width.saturating_sub(2)),
                    dim(p),
                )],
                width,
            ),
        ];
    }

    let mut out: Vec<Line<'static>> = Vec::new();
    out.extend(banner_lines(p, width, tick));
    out.push(Line::from(""));
    out.push(tagline);
    out.push(greeting);

    if view >= 21 {
        out.push(Line::from(""));
        // Boot lines type themselves in over the first couple of seconds.
        let tools = "read write edit ls glob grep bash todo webfetch";
        let entries: [(&str, String); 3] = [
            ("model", boot.model.clone()),
            ("effort", boot.effort.clone()),
            ("tools", tools.to_string()),
        ];
        let block_w = entries
            .iter()
            .map(|(_, v)| 6 + 9 + word_width(v).min(width.saturating_sub(24)))
            .max()
            .unwrap_or(0);
        let pad = " ".repeat(width.saturating_sub(block_w) / 2);
        let shown = tick / 5;
        for (i, (key, value)) in entries.iter().enumerate() {
            if i >= shown {
                out.push(Line::from(""));
                continue;
            }
            out.push(Line::from(vec![
                Span::raw(pad.clone()),
                Span::styled("[ ", edge(p)),
                Span::styled(
                    " ok",
                    Style::default().fg(p.ok).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" ] ", edge(p)),
                Span::styled(format!("{key:<7}"), dim(p)),
                Span::styled(ellipsize(value, width.saturating_sub(24)), base(p)),
            ]));
        }
        out.push(Line::from(""));
        let tips = [
            "read src and explain how the config loads",
            "fix the failing test in tests/",
            "add a --quiet flag to the cli",
        ];
        let tip_w = tips.iter().map(|t| word_width(t) + 2).max().unwrap_or(0);
        let tip_pad = " ".repeat(width.saturating_sub(tip_w.min(width)) / 2);
        for tip in tips {
            out.push(Line::from(vec![
                Span::raw(tip_pad.clone()),
                Span::styled(sym("❯", ">"), glow(p)),
                Span::raw(" "),
                Span::styled(ellipsize(tip, width.saturating_sub(4)), dim(p)),
            ]));
        }
        out.push(Line::from(""));
        out.push(centered_line(
            vec![Span::styled(
                ellipsize(
                    "ctrl+k picks any model from any configured provider",
                    width.saturating_sub(2),
                ),
                edge(p),
            )],
            width,
        ));
    }

    // Float the block a little above the vertical centre.
    let top = view.saturating_sub(out.len()) / 3;
    let mut padded = vec![Line::from(""); top];
    padded.extend(out);
    padded
}

// ───────────────────────────── onboarding ─────────────────────────────────

fn draw_onboarding(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.palette;
    let Some(ob) = &app.onboarding else {
        return;
    };
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(1),
    ])
    .split(area);
    let (header, ruler, steps, body, footer) = (rows[0], rows[1], rows[2], rows[3], rows[4]);

    let mut left = brand(p);
    left.push(Span::styled(
        if ob.reconfigure {
            "· configure"
        } else {
            "· first run"
        },
        dim(p),
    ));
    let flow: Vec<String> = step_entries(ob)
        .into_iter()
        .map(|(_, label)| label)
        .collect();
    let right = vec![Span::styled(format!("{} ", flow.join(" → ")), dim(p))];
    f.render_widget(
        Paragraph::new(hline(left, right, header.width as usize)),
        header,
    );
    f.render_widget(
        Paragraph::new(rule_line(p, ruler.width as usize, app.tick, false)),
        ruler,
    );
    f.render_widget(Paragraph::new(step_line(ob, p)), steps);

    match ob.step {
        Step::Provider => draw_provider_step(f, app, ob, body),
        Step::Key => draw_key_step(f, app, ob, body),
        Step::Model => draw_model_step(f, app, ob, body),
        Step::Effort => draw_effort_step(f, app, ob, body),
    }

    let pairs: &[(&str, &str)] = match ob.step {
        Step::Provider => &[
            ("type", "to search a provider"),
            ("↑↓", "choose"),
            ("enter", "select"),
            ("esc", "quit"),
        ],
        Step::Key => &[
            ("paste", "or type the key"),
            ("enter", "continue"),
            ("esc", "back"),
        ],
        Step::Model => &[
            ("type", "to filter models"),
            ("↑↓", "choose"),
            ("enter", "select"),
            ("esc", "back"),
        ],
        Step::Effort => &[
            ("↑↓", "choose reasoning effort"),
            ("enter", "start"),
            ("esc", "back"),
        ],
    };
    let mut spans = vec![Span::raw(" ")];
    spans.extend(hints(p, pairs));
    f.render_widget(Paragraph::new(Line::from(spans)), footer);
}

fn step_entries(_ob: &Onboarding) -> Vec<(Step, String)> {
    vec![
        (Step::Provider, "provider".to_string()),
        (Step::Key, "key".to_string()),
        (Step::Model, "model".to_string()),
        (Step::Effort, "effort".to_string()),
    ]
}

fn step_line(ob: &Onboarding, p: &Palette) -> Line<'static> {
    let entries = step_entries(ob);
    let current = entries
        .iter()
        .position(|(step, _)| *step == ob.step)
        .unwrap_or(0);
    let mut spans = vec![Span::raw(" ")];
    for (idx, (_, label)) in entries.iter().enumerate() {
        if idx > 0 {
            let done = idx <= current;
            spans.push(Span::styled(
                format!(" {} ", sym("───", "---")),
                Style::default().fg(if done { p.ok } else { p.edge }),
            ));
        }
        let (glyph, style) = if idx == current {
            (sym("◉", "@"), glow(p))
        } else if idx < current {
            (sym("✓", "+"), Style::default().fg(p.ok))
        } else {
            (sym("○", "o"), dim(p))
        };
        spans.push(Span::styled(format!("{glyph} "), style));
        spans.push(Span::styled(format!("{} {label}", idx + 1), style));
    }
    Line::from(spans)
}

fn body_area(area: Rect) -> Rect {
    Rect {
        x: area.x + 2,
        y: area.y,
        width: area.width.saturating_sub(4),
        height: area.height,
    }
}

fn draw_provider_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(2),
    ])
    .split(area);
    let (title, search, list) = (rows[0], rows[1], rows[2]);
    let providers = ob.providers(&app.registry);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Pick a provider", glow(p)),
            Span::styled(
                format!("  {} with tool calling · models.dev", providers.len()),
                dim(p),
            ),
        ])),
        title,
    );
    f.render_widget(search_line(&ob.query, p, "filter providers"), search);
    let height = list.height as usize;
    let offset = util::window(providers.len(), ob.sel, height);
    for (row, provider) in providers.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let y = list.y + row as u16;
        let selected = idx == ob.sel;
        let name_style = if selected {
            accent(p)
        } else {
            base(p).add_modifier(Modifier::BOLD)
        };
        let key_badge = if app.cfg.direct_key(provider).is_some() {
            Span::styled(
                format!(" {} key ", sym("●", "*")),
                Style::default().fg(p.ok),
            )
        } else if provider.api.contains("127.0.0.1") || provider.api.contains("localhost") {
            Span::styled(" local ", dim(p))
        } else {
            Span::styled("", dim(p))
        };
        let right = vec![
            Span::styled(format!("{} models ", provider.models.len()), dim(p)),
            Span::styled(format!("{} ", provider.protocol.label()), dim(p)),
            key_badge,
        ];
        let left = vec![
            marker(p, selected),
            Span::styled(ellipsize(&provider.name, 32), name_style),
            Span::styled(format!("  {}", ellipsize(&provider.id, 26)), dim(p)),
        ];
        draw_row(
            f,
            p,
            hline(left, right, list.width as usize),
            Rect {
                y,
                height: 1,
                ..list
            },
            selected,
        );
    }
    if providers.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  no provider matches that search",
                dim(p),
            ))),
            Rect {
                y: list.y,
                height: 1,
                ..list
            },
        );
    }
}

fn draw_key_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let provider = ob.provider.as_ref();
    let name = provider.map(|pr| pr.name.clone()).unwrap_or_default();
    lines.push(Line::from(vec![
        Span::styled("Connect ", glow(p)),
        Span::styled(name, accent(p)),
    ]));
    lines.push(Line::from(""));
    if let Some(pr) = provider {
        if let Some(var) = pr.env.first() {
            let found = ob.env_found.as_deref() == Some(var.as_str());
            lines.push(Line::from(vec![
                Span::styled("  env ", dim(p)),
                Span::styled(var.clone(), Style::default().fg(p.fg)),
                Span::styled(
                    if found {
                        "  found in your environment"
                    } else {
                        "  not set"
                    },
                    Style::default().fg(if found { p.ok } else { p.dim }),
                ),
            ]));
        }
        lines.push(Line::from(vec![
            Span::styled("  endpoint ", dim(p)),
            Span::styled(pr.api.clone(), Style::default().fg(p.fg)),
        ]));
    }
    lines.push(Line::from(""));
    let saved = ob
        .provider
        .as_ref()
        .map(|provider| app.cfg.keys.contains_key(&provider.id))
        .unwrap_or(false);
    if saved {
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                "A key is saved. Paste a new key to replace it, or press Enter to keep it.",
                dim(p),
            ),
        ]));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(vec![
        Span::styled("  Paste a key", base(p)),
        Span::styled(" (stored 0600 in ", dim(p)),
        Span::styled(
            rixagent_core::Config::path().display().to_string(),
            Style::default().fg(p.fg),
        ),
        Span::styled(")", dim(p)),
    ]));
    lines.push(Line::from(""));
    let key_row = lines.len() as u16;
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(sym("❯", ">"), glow(p)),
        Span::raw(" "),
        Span::styled(ob.key.masked(), Style::default().fg(p.accent)),
    ]));
    if let Some(notice) = &ob.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(notice.clone(), Style::default().fg(p.warn)),
        ]));
    }
    f.render_widget(
        Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false }),
        area,
    );
    let x = area.x + 4 + word_width(&ob.key.masked()).min(area.width as usize) as u16;
    f.set_cursor_position((x.min(area.x + area.width - 1), area.y + key_row));
}

fn draw_model_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(2),
    ])
    .split(area);
    let (title, search, list) = (rows[0], rows[1], rows[2]);
    let provider = ob
        .provider
        .as_ref()
        .map(|pr| pr.name.clone())
        .unwrap_or_default();
    let models = ob.models();
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Pick a model", glow(p)),
            Span::styled(
                format!("  {provider} · {} tool models", models.len()),
                dim(p),
            ),
        ])),
        title,
    );
    f.render_widget(search_line(&ob.query, p, "filter models"), search);
    let height = list.height as usize;
    let offset = util::window(models.len(), ob.sel, height);
    for (row, model) in models.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == ob.sel;
        let left = vec![
            marker(p, selected),
            Span::styled(
                ellipsize(&model.name, 40),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(format!("  {}", ellipsize(&model.id, 34)), dim(p)),
        ];
        let right = model_meta(
            p,
            model.reasoning,
            model.context,
            model.cost_in,
            model.cost_out,
        );
        draw_row(
            f,
            p,
            hline(left, right, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            selected,
        );
    }
    if models.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  no model matches that search",
                dim(p),
            ))),
            Rect {
                y: list.y,
                height: 1,
                ..list
            },
        );
    }
}

/// `reasoning 200K ctx $3.00/$15.00` badges shared by the model lists.
fn model_meta(
    p: &Palette,
    reasoning: bool,
    context: u64,
    cost_in: impl Into<f64>,
    cost_out: impl Into<f64>,
) -> Vec<Span<'static>> {
    let (cost_in, cost_out): (f64, f64) = (cost_in.into(), cost_out.into());
    let mut out = Vec::new();
    if reasoning {
        out.push(Span::styled("reasoning ", Style::default().fg(p.glow)));
    }
    if context > 0 {
        out.push(Span::styled(
            format!("{} ctx ", compact_tokens(context)),
            dim(p),
        ));
    }
    if cost_in > 0.0 || cost_out > 0.0 {
        out.push(Span::styled(
            format!("${cost_in:.2}/${cost_out:.2} "),
            dim(p),
        ));
    }
    out
}

fn draw_effort_step(f: &mut Frame, app: &App, ob: &Onboarding, area: Rect) {
    let p = &app.palette;
    let area = body_area(area);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("Reasoning effort", glow(p)),
            Span::styled(
                format!(
                    "  {} · {}",
                    ob.provider.as_ref().map(|x| x.name.as_str()).unwrap_or(""),
                    ob.model.as_ref().map(|m| m.name.as_str()).unwrap_or("")
                ),
                dim(p),
            ),
        ]),
        Line::from(""),
    ];
    let options = ob.effort_options();
    for (idx, effort) in options.iter().enumerate() {
        let selected = idx == ob.effort_sel;
        let desc = match effort {
            Effort::Auto => "picks low, medium or high per message",
            Effort::Low => "fast answers, short edits",
            Effort::Medium => "default balance",
            Effort::High => "multi-step tasks, debugging, design",
            Effort::Max => "deepest pass, slowest, highest cost",
        };
        // A small power meter: more bars for more effort.
        let bars = match effort {
            Effort::Auto => "◇◇◇◇",
            Effort::Low => "◆◇◇◇",
            Effort::Medium => "◆◆◇◇",
            Effort::High => "◆◆◆◇",
            Effort::Max => "◆◆◆◆",
        };
        let bars = if util::ascii() {
            bars.replace('◆', "#").replace('◇', ".")
        } else {
            bars.to_string()
        };
        lines.push(Line::from(vec![
            marker(p, selected),
            Span::styled(
                format!("{:<7}", effort.label()),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!("{bars}  "),
                Style::default().fg(if selected { p.glow } else { p.edge }),
            ),
            Span::styled(desc, dim(p)),
        ]));
    }
    if options.len() == 1 {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("this model does not expose reasoning levels", dim(p)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("enter starts the session", dim(p)),
    ]));
    f.render_widget(Paragraph::new(Text::from(lines)), area);
}

fn search_line(
    input: &crate::input::TextInput,
    p: &Palette,
    placeholder: &str,
) -> Paragraph<'static> {
    let text = if input.is_empty() {
        Span::styled(placeholder.to_string(), dim(p))
    } else {
        Span::styled(input.value(), base(p))
    };
    Paragraph::new(Line::from(vec![
        Span::raw("  "),
        Span::styled(sym("⌕", "/"), glow(p)),
        Span::raw(" "),
        text,
    ]))
}

// ───────────────────────────── overlays ───────────────────────────────────

fn centered(area: Rect, pct_x: u16, pct_y: u16) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Percentage((100 - pct_y) / 2),
        Constraint::Percentage(pct_y),
        Constraint::Percentage((100 - pct_y) / 2),
    ])
    .split(area);
    let horizontal = Layout::horizontal([
        Constraint::Percentage((100 - pct_x) / 2),
        Constraint::Percentage(pct_x),
        Constraint::Percentage((100 - pct_x) / 2),
    ])
    .split(vertical[1]);
    horizontal[1]
}

fn center_rect(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

/// A modal frame: raised background, coloured border, inverse title tab.
fn panel_with(p: &Palette, title: Vec<Span<'static>>, border: Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .style(Style::default().bg(p.panel).fg(p.fg))
        .title(Line::from(title))
}

fn panel(p: &Palette, title: &str) -> Block<'static> {
    panel_with(
        p,
        vec![
            Span::raw(" "),
            Span::styled(format!(" {title} "), tag(p.accent)),
        ],
        p.accent,
    )
}

fn draw_models(f: &mut Frame, app: &App, picker: &ModelPicker, area: Rect) {
    let p = &app.palette;
    let providers_len = app.picker_provider_list(picker).len();
    let models_len = app.picker_model_list(picker).len();
    let rows = providers_len.max(models_len) + 6;
    let height = (rows as u16).clamp(12, (area.height as u32 * 86 / 100) as u16);
    let width = ((area.width as u32 * 92 / 100) as u16).max(56);
    let rect = center_rect(area, width, height);
    f.render_widget(Clear, rect);
    f.render_widget(panel(p, "models"), rect);
    let inner = rect.inner(Margin::new(1, 1));
    let rows = Layout::vertical([Constraint::Min(4), Constraint::Length(1)]).split(inner);
    let cols = Layout::horizontal([Constraint::Length(34), Constraint::Min(20)]).split(rows[0]);
    let (left, right) = (cols[0], cols[1]);

    let providers = app.picker_provider_list(picker);
    let models = app.picker_model_list(picker);
    let provider_rows = Layout::vertical([Constraint::Length(1), Constraint::Min(2)]).split(left);
    f.render_widget(
        search_line(&picker.provider_query, p, "filter providers"),
        provider_rows[0],
    );
    let list = provider_rows[1];
    let height = list.height as usize;
    let offset = util::window(providers.len(), picker.provider_sel, height);
    for (row, provider) in providers.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == picker.provider_sel;
        let active = provider.id == app.cfg.provider;
        let cursor = selected && matches!(picker.pane, Pane::Providers);
        let left_spans = vec![
            marker(p, cursor),
            Span::styled(
                ellipsize(&provider.name, 18),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!(" {}", if active { sym("●", "*") } else { " " }),
                Style::default().fg(p.ok),
            ),
        ];
        let right_spans = vec![Span::styled(format!("{} ", provider.models.len()), dim(p))];
        draw_row(
            f,
            p,
            hline(left_spans, right_spans, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            cursor,
        );
    }

    let model_rows = Layout::vertical([Constraint::Length(1), Constraint::Min(2)]).split(right);
    let provider_name = providers
        .get(picker.provider_sel)
        .map(|pr| format!("{} · {} models", pr.name, pr.models.len()))
        .unwrap_or_else(|| "no provider".into());
    let search = if picker.model_query.is_empty() {
        Span::styled("  filter models", dim(p))
    } else {
        Span::styled(format!("  {}", picker.model_query.value()), base(p))
    };
    let hint = if matches!(picker.pane, Pane::Models) {
        Span::styled(" typing filters ", dim(p))
    } else {
        Span::styled("", dim(p))
    };
    let mut left = vec![search];
    left.push(Span::raw("  "));
    left.push(Span::styled(ellipsize(&provider_name, 40), glow(p)));
    f.render_widget(
        Paragraph::new(hline(left, vec![hint], model_rows[0].width as usize)),
        model_rows[0],
    );
    let list = model_rows[1];
    let height = list.height as usize;
    let offset = util::window(models.len(), picker.model_sel, height);
    for (row, model) in models.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == picker.model_sel;
        let current = model.id == app.cfg.model
            && providers.get(picker.provider_sel).map(|pr| pr.id.as_str())
                == Some(app.cfg.provider.as_str());
        let cursor = selected && matches!(picker.pane, Pane::Models);
        let left_spans = vec![
            marker(p, cursor),
            Span::styled(
                ellipsize(&model.name, 34),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!(" {}", if current { sym("●", "*") } else { " " }),
                Style::default().fg(p.ok),
            ),
        ];
        let right_spans = model_meta(
            p,
            model.reasoning,
            model.context,
            model.cost_in,
            model.cost_out,
        );
        draw_row(
            f,
            p,
            hline(left_spans, right_spans, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            cursor,
        );
    }

    let effort = match (app.cfg.effort, app.chat.resolved) {
        (Effort::Auto, Some(r)) => format!("auto → {}", r.label()),
        (e, _) => e.label().to_string(),
    };
    let mut footer = vec![Span::raw(" ")];
    footer.extend(hints(
        p,
        &[
            ("tab", "switch pane"),
            ("↑↓", "move"),
            ("type", "to filter"),
            ("enter", "pick"),
        ],
    ));
    footer.push(Span::styled("  effort: ", dim(p)));
    footer.push(Span::styled(effort, accent(p)));
    footer.push(Span::styled(" · ctrl+e · esc close", dim(p)));
    f.render_widget(Paragraph::new(Line::from(footer)), rows[1]);
}

fn draw_sessions(f: &mut Frame, app: &App, picker: &SessionPicker, area: Rect) {
    let p = &app.palette;
    let height = (picker.items.len() as u16 + 5).clamp(8, (area.height as u32 * 74 / 100) as u16);
    let width = ((area.width as u32 * 76 / 100) as u16).max(50);
    let rect = center_rect(area, width, height);
    f.render_widget(Clear, rect);
    f.render_widget(panel(p, "sessions"), rect);
    let inner = rect.inner(Margin::new(1, 1));
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(inner);
    let list = rows[0];
    if picker.items.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    "no saved sessions yet · enter a prompt to start one",
                    dim(p),
                ),
            ])),
            list,
        );
    }
    let height = list.height as usize;
    let offset = util::window(picker.items.len(), picker.sel, height);
    for (row, meta) in picker.items.iter().skip(offset).take(height).enumerate() {
        let idx = offset + row;
        let selected = idx == picker.sel;
        let active = app
            .chat
            .session
            .as_ref()
            .map(|s| s.id == meta.id)
            .unwrap_or(false);
        let when = chrono::DateTime::from_timestamp(meta.created, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let left = vec![
            marker(p, selected),
            Span::styled(
                ellipsize(&meta.title, 40),
                if selected { accent(p) } else { base(p) },
            ),
            Span::styled(
                format!(" {}", if active { sym("●", "*") } else { " " }),
                Style::default().fg(p.ok),
            ),
        ];
        let right = vec![
            Span::styled(format!("{} ", meta.model), dim(p)),
            Span::styled(format!("{when} "), dim(p)),
        ];
        draw_row(
            f,
            p,
            hline(left, right, list.width as usize),
            Rect {
                y: list.y + row as u16,
                height: 1,
                ..list
            },
            selected,
        );
    }
    let mut footer = vec![Span::raw(" ")];
    footer.extend(hints(
        p,
        &[("enter", "load"), ("n", "new"), ("d", "delete")],
    ));
    if picker.confirm.is_some() {
        footer.push(Span::styled(
            "  press d again to delete",
            Style::default().fg(p.err).add_modifier(Modifier::BOLD),
        ));
    }
    footer.push(Span::styled(" · ", edge(p)));
    footer.push(Span::styled("esc", Style::default().fg(p.glow)));
    footer.push(Span::styled(" close", dim(p)));
    f.render_widget(Paragraph::new(Line::from(footer)), rows[1]);
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.palette;
    let rect = centered(area, 70, 70);
    f.render_widget(Clear, rect);
    f.render_widget(panel(p, "keys and commands"), rect);
    let inner = rect.inner(Margin::new(2, 1));
    let keys = [
        ("enter", "send the prompt"),
        ("esc", "stop the current turn / clear input"),
        ("ctrl+k", "model picker (all providers)"),
        ("ctrl+s", "sessions"),
        ("ctrl+e", "cycle effort: auto low medium high max"),
        ("ctrl+t", "cycle theme"),
        ("↑ ↓ / page", "scroll the conversation"),
        ("ctrl+c", "quit"),
        ("", ""),
        ("/model", "model picker"),
        ("/effort <level>", "set effort"),
        ("/sessions", "sessions"),
        ("/new", "fresh session"),
        ("/config", "re-run onboarding"),
        ("/key", "replace the API key"),
        ("/tools", "list tools"),
        ("/theme <name>", "switch theme"),
    ];
    let mut lines = Vec::new();
    for (key, desc) in keys {
        if key.is_empty() {
            lines.push(Line::from(Span::styled(
                sym("─", "-").repeat(inner.width as usize),
                edge(p),
            )));
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{key:<16}"), accent(p)),
            Span::styled(desc, base(p)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("themes ", dim(p)),
        Span::styled(app.theme_names.join(" "), base(p)),
    ]));
    lines.push(Line::from(vec![
        Span::styled("tools  ", dim(p)),
        Span::styled("read write edit ls glob grep bash todo webfetch", base(p)),
    ]));
    f.render_widget(
        Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false }),
        inner,
    );
}

fn draw_approval(f: &mut Frame, app: &App, req: &ApprovalRequest, area: Rect) {
    let p = &app.palette;
    let args_lines = serde_json::to_string_pretty(&req.args)
        .map(|raw| raw.lines().count())
        .unwrap_or(1)
        .min(8);
    let height = (args_lines as u16 + 10).clamp(12, area.height.saturating_sub(2));
    let width = ((area.width as u32 * 74 / 100) as u16).max(54);
    let rect = center_rect(area, width, height);
    f.render_widget(Clear, rect);
    let (risk_label, risk_style) = risk_style(p, req.risk);
    let (tag_color, border) = match req.risk {
        Risk::Low => (p.accent, p.accent),
        Risk::Medium => (p.warn, p.warn),
        // High risk: the frame throbs.
        Risk::High => (p.err, pulse(p.err, p.glow, app.tick, 10)),
    };
    let block = panel_with(
        p,
        vec![
            Span::raw(" "),
            Span::styled(format!(" {} approval ", sym("▲", "!")), tag(tag_color)),
            Span::styled(format!(" {risk_label} risk "), risk_style),
        ],
        border,
    );
    f.render_widget(block, rect);
    let inner = rect.inner(Margin::new(2, 1));
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(inner);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("tool  ", dim(p)),
            Span::styled(req.tool.clone(), accent(p)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("command  ", dim(p)),
            Span::styled(
                ellipsize(
                    req.summary
                        .strip_prefix(&format!("{}: ", req.tool))
                        .unwrap_or(&req.summary),
                    inner.width.saturating_sub(12) as usize,
                ),
                glow(p),
            ),
        ]),
        Line::from(""),
    ];
    let pretty = serde_json::to_string_pretty(&req.args).unwrap_or_default();
    for l in wrap(&pretty, (inner.width as usize).saturating_sub(2))
        .iter()
        .take(8)
    {
        lines.push(Line::from(Span::styled(format!("  {l}"), dim(p))));
    }
    lines.push(Line::from(""));
    f.render_widget(Paragraph::new(Text::from(lines)), rows[0]);
    let footer = Line::from(vec![
        Span::styled(
            "[y]",
            Style::default().fg(p.ok).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" approve   ", dim(p)),
        Span::styled(
            "[a]",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" always allow this session   ", dim(p)),
        Span::styled(
            "[n]",
            Style::default().fg(p.err).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" deny", dim(p)),
    ]);
    f.render_widget(Paragraph::new(footer), rows[1]);
}

/// Terminal markdown: drop emphasis markers, keep headings bold, bullets round.
fn clean_markdown(line: &str) -> (String, bool) {
    let trimmed = line.trim_end();
    let mut text = trimmed.to_string();
    let mut bold = false;
    if text.trim_start().starts_with('#') {
        text = text
            .trim_start()
            .trim_start_matches('#')
            .trim_start()
            .to_string();
        bold = true;
    }
    if text.starts_with("**") && text.ends_with("**") && text.matches("**").count() == 2 {
        text = text
            .trim_start_matches("**")
            .trim_end_matches("**")
            .to_string();
        bold = true;
    }
    text = text.replace("**", "").replace('`', "");
    for (from, to) in [("- ", "• "), ("* ", "• ")] {
        if text.starts_with(from) {
            text = format!("{to}{}", &text[from.len()..]);
            break;
        }
    }
    (text, bold)
}
````

=== FILE: crates/tui/src/util.rs ===
```rust
pub const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
pub const SPINNER_ASCII: &[&str] = &["|", "/", "-", "\\"];

pub fn spinner(tick: usize) -> &'static str {
    let frames = if std::env::var("TERMAGENT_ASCII").is_ok() {
        SPINNER_ASCII
    } else {
        SPINNER
    };
    frames[tick % frames.len()]
}

/// Wrap a string to `width` columns, keeping explicit newlines.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut used = 0usize;
        for word in line.split(' ') {
            let w = word_width(word);
            if used == 0 {
                current.push_str(word);
                used = w;
            } else if used + 1 + w <= width {
                current.push(' ');
                current.push_str(word);
                used += 1 + w;
            } else {
                out.push(current);
                current = word.to_string();
                used = w;
            }
            while used > width && current.len() > 1 {
                // Hard-break unbroken tokens (paths, urls, code).
                let (head, tail) = split_at_width(&current, width);
                out.push(head);
                current = tail;
                used = word_width(&current);
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn split_at_width(s: &str, width: usize) -> (String, String) {
    let mut used = 0;
    let mut idx = 0;
    for (i, ch) in s.char_indices() {
        let w = ch.width().unwrap_or(1);
        if used + w > width {
            idx = i;
            break;
        }
        used += w;
        idx = i + ch.len_utf8();
    }
    (s[..idx].to_string(), s[idx..].to_string())
}

use unicode_width::UnicodeWidthChar;

pub fn word_width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(1)).sum()
}

pub fn ellipsize(s: &str, width: usize) -> String {
    if word_width(s) <= width {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(1);
        if used + w + 1 > width {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

/// Slice `s` by column width, skipping `skip` columns and taking `max` columns.
pub fn slice_width(s: &str, skip: usize, max: usize) -> String {
    let mut out = String::new();
    let mut col = 0usize;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(1);
        if col < skip {
            col += w;
            continue;
        }
        if col + w > skip + max {
            break;
        }
        out.push(ch);
        col += w;
    }
    out
}

pub fn ascii() -> bool {
    std::env::var("TERMAGENT_ASCII").is_ok()
}

pub fn sym(unicode: &'static str, fallback: &'static str) -> &'static str {
    if ascii() {
        fallback
    } else {
        unicode
    }
}

pub fn window(len: usize, sel: usize, height: usize) -> usize {
    if len <= height || height == 0 {
        return 0;
    }
    sel.saturating_sub(height / 2).min(len - height)
}
```

=== FILE: crates/tui/src/worker.rs ===
```rust
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use rixagent_core::session::SessionMeta;
use rixagent_core::tools::ApproveFn;
use rixagent_core::types::{AgentEvent, ApprovalRequest};
use rixagent_core::{Agent, Config, Error, Registry, Session};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Default)]
pub struct Approvals {
    pub pending: Arc<Mutex<HashMap<String, std::sync::mpsc::Sender<bool>>>>,
    pub answered: Arc<Mutex<HashMap<String, bool>>>,
}

impl Approvals {
    pub fn answer(&self, id: &str, allow: bool) {
        let tx = self.pending.lock().ok().and_then(|mut map| map.remove(id));
        if let Some(tx) = tx {
            let _ = tx.send(allow);
        } else if let Ok(mut map) = self.answered.lock() {
            map.insert(id.to_string(), allow);
        }
    }
}

pub fn gate(approvals: Approvals) -> ApproveFn {
    Arc::new(move |req: ApprovalRequest| -> BoxFuture<'static, bool> {
        let approvals = approvals.clone();
        Box::pin(async move {
            let pre = approvals
                .answered
                .lock()
                .ok()
                .and_then(|mut map| map.remove(&req.id));
            if let Some(v) = pre {
                return v;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            if let Ok(mut map) = approvals.pending.lock() {
                map.insert(req.id.clone(), tx);
            }
            let id = req.id.clone();
            let waited = tokio::task::spawn_blocking(move || {
                rx.recv_timeout(Duration::from_secs(64)).unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            if let Ok(mut map) = approvals.pending.lock() {
                map.remove(&id);
            }
            waited
        })
    })
}

#[derive(Debug)]
pub enum TuiEvent {
    Agent(AgentEvent),
    /// The session that is now on screen (start, new, or explicit load).
    Opened(SessionMeta),
    /// Title or metadata update for the session already on screen.
    Session(SessionMeta),
}

pub enum Command {
    Start(Config, Option<String>),
    Turn(String, CancellationToken),
    Reconfigure,
    LoadSession(String),
}

pub struct Worker {
    pub cfg: Config,
    pub registry: Registry,
    pub cwd: PathBuf,
    pub agent: Option<Agent>,
    pub events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    pub ui: std::sync::mpsc::Sender<TuiEvent>,
    pub approvals: Approvals,
}

impl Worker {
    fn agent_for(&self, session: Session) -> Result<Agent, Error> {
        Agent::new(
            self.cfg.clone(),
            self.registry.clone(),
            session,
            self.events.clone(),
            gate(self.approvals.clone()),
        )
    }

    fn opened(&self, agent: &Agent) {
        let _ = self.ui.send(TuiEvent::Opened(agent.session.meta.clone()));
    }

    fn start(&mut self, session_id: Option<String>) -> Result<(), Error> {
        let session = match session_id {
            Some(id) => Session::open(&id)?,
            None => Session::new(
                &self.cwd,
                &self.cfg.provider,
                &self.cfg.model,
                self.cfg.effort,
            )?,
        };
        let agent = self.agent_for(session)?;
        self.opened(&agent);
        self.agent = Some(agent);
        Ok(())
    }

    pub async fn run(mut self, mut rx: UnboundedReceiver<Command>) {
        // The UI sends the first Start once a usable config exists.
        while let Some(cmd) = rx.recv().await {
            if let Err(e) = self.handle(cmd).await {
                let _ = self.events.send(AgentEvent::Error(e.to_string()));
            }
        }
    }

    async fn handle(&mut self, cmd: Command) -> Result<(), Error> {
        match cmd {
            Command::Start(cfg, session_id) => {
                self.cfg = cfg;
                self.start(session_id)
            }
            Command::Turn(text, cancel) => {
                let Some(agent) = self.agent.as_mut() else {
                    return Err(Error::Config("session is not ready".into()));
                };
                let result = agent.run_turn(&text, cancel).await;
                let meta = agent.session.meta.clone();
                let _ = self.ui.send(TuiEvent::Session(meta));
                // The agent emits its own error event for stream and tool failures.
                match result {
                    Ok(()) | Err(Error::Cancelled) => Ok(()),
                    Err(_) => Ok(()),
                }
            }
            Command::Reconfigure => {
                if let Some(agent) = self.agent.as_mut() {
                    agent.reconfigure(&self.cfg, &self.registry)?;
                    let meta = agent.session.meta.clone();
                    let _ = self.ui.send(TuiEvent::Session(meta));
                }
                Ok(())
            }
            Command::LoadSession(id) => {
                let session = Session::open(&id)?;
                let agent = self.agent_for(session)?;
                self.opened(&agent);
                self.agent = Some(agent);
                Ok(())
            }
        }
    }
}
```

=== FILE: crates/tui/tests/render.rs ===
```rust
#![allow(clippy::field_reassign_with_default)]

use std::sync::mpsc::channel;

use ratatui::backend::TestBackend;
use ratatui::Terminal;
use rixagent_core::types::{ApprovalRequest, Effort, Risk};
use rixagent_core::{Config, Registry};
use rixagent_tui::app::{App, Item, ModelPicker, Overlay, Pane, ToolCard};
use rixagent_tui::onboarding::Step;
use rixagent_tui::ui;
use rixagent_tui::worker::{Approvals, Command, TuiEvent};

fn app(cfg: Config) -> App {
    let registry = Registry::snapshot().unwrap();
    let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::unbounded_channel::<Command>();
    let (_ui_tx, ui_rx) = channel::<TuiEvent>();
    App::new(
        cfg,
        registry,
        cmd_tx,
        Approvals::default(),
        ui_rx,
        false,
        None,
    )
}

fn render(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            out.push_str(buffer[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn configured() -> Config {
    let mut cfg = Config::default();
    cfg.provider = "anthropic".into();
    cfg.model = "claude-fable-5-2".into();
    cfg.api_key = "sk-test".into();
    cfg.effort = Effort::Auto;
    cfg
}

#[test]
fn first_run_shows_provider_picker() {
    let app = app(Config::default());
    let screen = render(&app, 120, 36);
    assert!(screen.contains("rixagent"), "{screen}");
    assert!(screen.contains("first run"));
    assert!(screen.contains("Pick a provider"));
    assert!(screen.contains("Anthropic"));
    assert!(screen.contains("provider → key → model → effort"));
}

#[test]
fn onboarding_key_step_masks_the_key() {
    let mut app = app(Config::default());
    {
        let ob = app.onboarding.as_mut().unwrap();
        ob.provider = Some(app.registry.provider("anthropic").unwrap().clone());
        ob.step = Step::Key;
        ob.key.insert_str("sk-secret-123");
    }
    let screen = render(&app, 120, 36);
    assert!(screen.contains("•••"), "{screen}");
    assert!(!screen.contains("sk-secret-123"));
    assert!(screen.contains("ANTHROPIC_API_KEY"));
}

#[test]
fn chat_renders_questions_tools_and_usage() {
    let mut app = app(configured());
    app.chat.message(Item::User("read src/main.rs".into()));
    app.chat.message(Item::Assistant(
        "It is a small binary. Two things stand out.".into(),
    ));
    app.chat.message(Item::Tool(ToolCard {
        id: "t1".into(),
        name: "read".into(),
        summary: "src/main.rs".into(),
        risk: Risk::Low,
        running: false,
        ok: true,
        output: "     1\tfn main() {}".into(),
        elapsed_ms: 12,
    }));
    app.chat.usage.input = 8400;
    app.chat.usage.output = 512;
    app.chat.resolved = Some(Effort::High);
    let screen = render(&app, 120, 36);
    assert!(screen.contains("It is a small binary"));
    assert!(screen.contains("read"));
    assert!(screen.contains("[low]"));
    assert!(screen.contains("8.4K in / 512 out"), "{screen}");
    assert!(screen.contains("auto→high"), "{screen}");
    assert!(screen.contains("enter send"));
}

#[test]
fn approval_modal_takes_over() {
    let mut app = app(configured());
    app.chat.pending = Some(ApprovalRequest {
        id: "a1".into(),
        tool: "bash".into(),
        summary: "bash: rm -rf build".into(),
        args: serde_json::json!({"command": "rm -rf build"}),
        risk: Risk::High,
    });
    let screen = render(&app, 120, 36);
    assert!(screen.contains("approval"));
    assert!(screen.contains("high risk"));
    assert!(screen.contains("rm -rf build"));
    assert!(screen.contains("deny"));
}

#[test]
fn model_picker_scrolls_more_than_twenty_rows() {
    let mut app = app(configured());
    app.overlay = Overlay::Models(ModelPicker {
        pane: Pane::Models,
        provider_sel: 0,
        model_sel: 0,
        provider_query: Default::default(),
        model_query: Default::default(),
        provider_offset: 0,
        model_offset: 0,
    });
    // Put a provider with many models first.
    let openrouter = app
        .registry
        .provider("openrouter")
        .cloned()
        .expect("openrouter");
    app.registry.providers.retain(|p| p.id != "openrouter");
    app.registry.providers.insert(0, openrouter);
    let first = render(&app, 120, 40);
    assert!(first.contains("models"), "{first}");
    for _ in 0..25 {
        app.handle_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Down,
            crossterm::event::KeyModifiers::NONE,
        ));
    }
    let later = render(&app, 120, 40);
    assert_ne!(first, later, "picker did not scroll");
}

#[test]
fn narrow_terminal_does_not_overflow() {
    let mut app = app(configured());
    app.chat
        .message(Item::User("averylongwordwithoutspaces".repeat(12)));
    let screen = render(&app, 40, 24);
    for line in screen.lines() {
        assert!(line.chars().count() <= 40, "overflow: {line}");
    }
}

#[test]
fn pasted_text_reaches_onboarding_fields() {
    let mut app = app(Config::default());
    app.paste("coreweave");
    assert_eq!(app.onboarding.as_ref().unwrap().query.value(), "coreweave");
    {
        let ob = app.onboarding.as_mut().unwrap();
        ob.provider = Some(app.registry.provider("wandb").unwrap().clone());
        ob.step = rixagent_tui::onboarding::Step::Key;
    }
    app.paste("sk-new-key");
    assert_eq!(app.onboarding.as_ref().unwrap().key.value(), "sk-new-key");
}

#[test]
fn forced_onboarding_starts_at_the_provider_list() {
    let registry = Registry::snapshot().unwrap();
    let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::unbounded_channel::<Command>();
    let (_ui_tx, ui_rx) = channel::<TuiEvent>();
    let app = App::new(
        configured(),
        registry,
        cmd_tx,
        Approvals::default(),
        ui_rx,
        true,
        None,
    );
    let screen = render(&app, 120, 36);
    assert!(screen.contains("Pick a provider"), "{screen}");
}

#[test]
fn resume_asks_for_a_missing_key_before_effort() {
    let registry = Registry::snapshot().unwrap();
    let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::unbounded_channel::<Command>();
    let (_ui_tx, ui_rx) = channel::<TuiEvent>();
    let mut cfg = configured();
    cfg.api_key.clear();
    let app = App::new(
        cfg,
        registry,
        cmd_tx,
        Approvals::default(),
        ui_rx,
        false,
        None,
    );
    let screen = render(&app, 120, 36);
    assert!(screen.contains("Connect Anthropic"), "{screen}");
    assert!(screen.contains("Paste a key"), "{screen}");
}

#[test]
fn key_command_jumps_to_the_key_field() {
    let registry = Registry::snapshot().unwrap();
    let cfg = configured();
    let ob = rixagent_tui::onboarding::Onboarding::key_only(&cfg, &registry);
    assert_eq!(ob.step, rixagent_tui::onboarding::Step::Key);
    assert!(ob.provider.is_some());
    assert!(ob.notice.as_deref().unwrap_or("").contains("new key"));
}

#[test]
fn slash_palette_filters_and_completes() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = app(configured());
    app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
    let all = render(&app, 120, 36);
    assert!(all.contains("/sessions"), "{all}");
    assert!(all.contains("list, load, or delete sessions"), "{all}");
    assert!(all.contains("enter run"), "{all}");

    app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
    let filtered = render(&app, 120, 36);
    assert!(filtered.contains("/model"), "{filtered}");
    assert!(filtered.contains("/models"), "{filtered}");
    assert!(!filtered.contains("/sessions"), "{filtered}");

    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(app.input.value(), "/model");
    assert!(!app.slash_open);
}

#[test]
fn slash_palette_enter_runs_the_selected_command() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = app(configured());
    for key in [
        KeyCode::Char('/'),
        KeyCode::Char('h'),
        KeyCode::Char('e'),
        KeyCode::Enter,
    ] {
        app.handle_key(KeyEvent::new(key, KeyModifiers::NONE));
    }
    let screen = render(&app, 120, 36);
    assert!(screen.contains("keys and commands"), "{screen}");
}
```

=== FILE: crates/web/build.rs ===
```rust
fn main() {
    // Re-embed the SPA whenever the Vite build output changes.
    println!("cargo:rerun-if-changed=../../web/dist");
}
```

=== FILE: crates/web/src/api.rs ===
```rust
use std::collections::HashMap;

use axum::extract::{Path, Query, Request, State as AxumState};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use rixagent_core::session::{self, Session};
use rixagent_core::{Effort, Registry};

use crate::state::State;

pub fn router(state: State) -> Router<State> {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/models", get(get_models))
        .route("/api/onboard", post(onboard))
        .route("/api/model", post(set_model))
        .route("/api/registry/refresh", post(refresh_registry))
        .route("/api/sessions", get(list_sessions).post(new_session))
        .route(
            "/api/sessions/{id}",
            patch(rename_session).delete(delete_session),
        )
        .route("/api/sessions/{id}/events", get(session_events))
        .route_layer(middleware::from_fn_with_state(state, auth))
}

async fn auth(AxumState(state): AxumState<State>, req: Request, next: Next) -> Response {
    let token = req
        .headers()
        .get("x-rixagent-token")
        .and_then(|v| v.to_str().ok());
    if token != Some(state.token.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "missing token"})),
        )
            .into_response();
    }
    next.run(req).await
}

fn bad(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({"error": message.into()}))).into_response()
}

async fn get_state(AxumState(state): AxumState<State>) -> Response {
    Json(state.snapshot().await).into_response()
}

async fn get_models(
    AxumState(state): AxumState<State>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(id) = q.get("provider") else {
        return bad(
            StatusCode::BAD_REQUEST,
            "provider query parameter is required",
        );
    };
    let registry = state.registry.read().await;
    let Some(provider) = registry.provider(id) else {
        return bad(StatusCode::NOT_FOUND, format!("unknown provider {id}"));
    };
    Json(json!({
        "id": provider.id,
        "name": provider.name,
        "protocol": provider.protocol.label(),
        "env": provider.env,
        "api": provider.api,
        "models": provider.models,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct OnboardBody {
    provider: String,
    model: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    effort: Option<Effort>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    project: Option<String>,
}

async fn onboard(AxumState(state): AxumState<State>, Json(body): Json<OnboardBody>) -> Response {
    let registry = state.registry.read().await.clone();
    let Some(provider) = registry.provider(&body.provider) else {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown provider {}", body.provider),
        );
    };
    if !provider.models.iter().any(|m| m.id == body.model) {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown model {}", body.model),
        );
    }
    let mut cfg = state.cfg.read().await.clone();
    cfg.provider = body.provider.clone();
    cfg.model = body.model.clone();
    cfg.effort = body.effort.unwrap_or(Effort::Auto);
    if !body.api_key.trim().is_empty() {
        cfg.keys
            .insert(body.provider.clone(), body.api_key.trim().to_string());
    }
    cfg.base_url = body
        .base_url
        .filter(|base| !base.trim().is_empty())
        .map(|base| base.trim().to_string());
    if let Some(project) = body.project.filter(|project| !project.trim().is_empty()) {
        cfg.project = Some(project.trim().to_string());
    } else if cfg.provider != body.provider {
        cfg.project = None;
    }
    if cfg.key_for(provider).is_none() {
        return bad(
            StatusCode::BAD_REQUEST,
            format!(
                "no key for {}; set {} or paste one",
                provider.name,
                provider
                    .env
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "an API key".into())
            ),
        );
    }
    if let Err(e) = cfg.save() {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    *state.cfg.write().await = cfg;
    match state.start_agent(None).await {
        Ok(_) => Json(state.snapshot().await).into_response(),
        Err(e) => bad(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ModelBody {
    provider: String,
    model: String,
    #[serde(default)]
    effort: Option<Effort>,
}

async fn set_model(AxumState(state): AxumState<State>, Json(body): Json<ModelBody>) -> Response {
    let registry = state.registry.read().await.clone();
    let Some(provider) = registry.provider(&body.provider) else {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown provider {}", body.provider),
        );
    };
    let Some(model) = provider.models.iter().find(|m| m.id == body.model) else {
        return bad(
            StatusCode::BAD_REQUEST,
            format!("unknown model {}", body.model),
        );
    };
    {
        let mut cfg = state.cfg.write().await;
        if cfg.provider != body.provider {
            if body.provider != "custom" {
                cfg.base_url = None;
            }
            cfg.api_key.clear();
            cfg.project = None;
        }
        cfg.provider = body.provider.clone();
        cfg.model = body.model.clone();
        if let Some(effort) = body.effort {
            cfg.effort = effort;
        } else if !model.reasoning || model.efforts.is_empty() {
            cfg.effort = Effort::Auto;
        }
        if let Err(e) = cfg.save() {
            return bad(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
    }
    let mut guard = state.agent.lock().await;
    if let Some(agent) = guard.as_mut() {
        let cfg = state.cfg.read().await.clone();
        if let Err(e) = agent.reconfigure(&cfg, &registry) {
            return bad(StatusCode::BAD_REQUEST, e.to_string());
        }
        let meta = agent.session.meta.clone();
        drop(guard);
        *state.session.write().await = Some(meta.clone());
        state.broadcast(json!({"type": "model", "provider": body.provider, "model": body.model, "effort": state.cfg.read().await.effort}));
        state.broadcast(
            json!({"type": "session", "session": crate::state::session_payload(&meta, None)}),
        );
    }
    Json(state.snapshot().await).into_response()
}

async fn refresh_registry(AxumState(state): AxumState<State>) -> Response {
    match Registry::refresh().await {
        Ok(registry) => {
            *state.registry.write().await = registry;
            Json(state.snapshot().await).into_response()
        }
        Err(e) => bad(StatusCode::BAD_GATEWAY, e.to_string()),
    }
}

async fn list_sessions(AxumState(state): AxumState<State>) -> Response {
    let list: Vec<Value> = session::list()
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "title": m.title,
                "created": m.created,
                "provider": m.provider,
                "model": m.model,
                "effort": m.effort,
            })
        })
        .collect();
    Json(json!({"sessions": list, "current": state.session.read().await.clone()})).into_response()
}

async fn new_session(AxumState(state): AxumState<State>) -> Response {
    match state.start_agent(None).await {
        Ok(meta) => {
            Json(json!({"session": crate::state::session_payload(&meta, None)})).into_response()
        }
        Err(e) => bad(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn session_events(AxumState(state): AxumState<State>, Path(id): Path<String>) -> Response {
    let _ = &state;
    match Session::open(&id) {
        Ok(s) => Json(json!({
            "meta": s.meta,
            "events": s.events,
            "totals": {"input": s.totals.input, "output": s.totals.output},
        }))
        .into_response(),
        Err(e) => bad(StatusCode::NOT_FOUND, e.to_string()),
    }
}

#[derive(Deserialize)]
struct RenameBody {
    title: String,
}

async fn rename_session(Path(id): Path<String>, Json(body): Json<RenameBody>) -> Response {
    let title = body.title.trim();
    if title.is_empty() {
        return bad(StatusCode::BAD_REQUEST, "title is empty");
    }
    match session::rename(&id, title) {
        Ok(()) => Json(json!({"ok": true, "title": title})).into_response(),
        Err(e) => bad(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn delete_session(AxumState(state): AxumState<State>, Path(id): Path<String>) -> Response {
    if let Err(e) = session::delete(&id) {
        return bad(StatusCode::BAD_REQUEST, e.to_string());
    }
    let current = state.session.read().await.clone();
    if current.map(|m| m.id == id).unwrap_or(false) {
        let _ = state.start_agent(None).await;
    }
    Json(json!({"ok": true})).into_response()
}
```

=== FILE: crates/web/src/assets.rs ===
```rust
use axum::body::Body;
use axum::extract::State as AxumState;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use include_dir::{include_dir, Dir};

use crate::state::State;

static DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../web/dist");

pub async fn handler(AxumState(state): AxumState<State>, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(file) = DIST.get_file(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let bytes = file.contents();
        if path == "index.html" {
            return index(bytes, &state);
        }
        return Response::builder()
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(
                header::CACHE_CONTROL,
                if path.starts_with("assets/") {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-store"
                },
            )
            .body(Body::from(bytes.to_vec()))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    // SPA routes fall back to the shell; missing files stay 404.
    if !path.contains('.') || path.starts_with("s/") {
        if let Some(file) = DIST.get_file("index.html") {
            return index(file.contents(), &state);
        }
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn index(bytes: &[u8], state: &State) -> Response {
    let raw = String::from_utf8_lossy(bytes);
    let html = raw
        .replace("__TERMAGENT_TOKEN__", &state.token)
        .replace("__TERMAGENT_PORT__", &state.port.to_string());
    Response::builder()
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(html))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
```

=== FILE: crates/web/src/lib.rs ===
```rust
pub mod api;
pub mod assets;
pub mod state;
pub mod ws;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use axum::Router;
use rixagent_core::types::AgentEvent;
use rixagent_core::{Config, Registry};
use tokio::sync::{broadcast, RwLock};

pub use state::State;

pub fn build_state(cfg: Config, registry: Registry, cwd: std::path::PathBuf, port: u16) -> State {
    let (events, _) = broadcast::channel::<String>(2048);
    let (agent_tx, mut agent_rx) = tokio::sync::mpsc::unbounded_channel::<AgentEvent>();
    let broadcaster = events.clone();
    tokio::spawn(async move {
        while let Some(ev) = agent_rx.recv().await {
            if let Some(value) = state::event_json(&ev) {
                let _ = broadcaster.send(value.to_string());
            }
        }
    });

    State {
        cfg: Arc::new(RwLock::new(cfg)),
        registry: Arc::new(RwLock::new(registry)),
        agent: Arc::new(tokio::sync::Mutex::new(None)),
        session: Arc::new(RwLock::new(None)),
        totals: Arc::new(RwLock::new(Default::default())),
        approvals: Arc::new(state::WebApprovals::default()),
        events,
        cancel: Arc::new(Mutex::new(None)),
        busy: Arc::new(AtomicBool::new(false)),
        token: uuid::Uuid::new_v4().simple().to_string(),
        port,
        cwd,
        agent_tx,
    }
}

pub fn app(state: State) -> Router {
    Router::new()
        .merge(api::router(state.clone()))
        .merge(ws::router())
        .fallback(assets::handler)
        .with_state(state)
}

pub async fn serve(cfg: Config, registry: Registry, port: u16) -> rixagent_core::Result<()> {
    let cwd = std::env::current_dir()?;
    let configured = cfg.is_configured(&registry);
    let state = build_state(cfg, registry, cwd, port);
    if configured {
        if let Err(e) = state.start_agent(None).await {
            eprintln!("rixagent: {e}");
        }
    }

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| rixagent_core::Error::Config(format!("cannot bind 127.0.0.1:{port}: {e}")))?;
    println!("rixagent web: http://127.0.0.1:{port}  (local only, token protected)");
    axum::serve(listener, app(state))
        .await
        .map_err(|e| rixagent_core::Error::Http(e.to_string()))?;
    Ok(())
}
```

=== FILE: crates/web/src/state.rs ===
```rust
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use rixagent_core::session::{self, Session, SessionMeta};
use rixagent_core::tools::ApproveFn;
use rixagent_core::types::{AgentEvent, ApprovalRequest, Usage};
use rixagent_core::{Agent, Config, Registry};
use tokio::sync::{broadcast, oneshot, RwLock};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct WebApprovals {
    pub pending: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl WebApprovals {
    pub fn resolve(&self, id: &str, allow: bool) {
        if let Ok(mut map) = self.pending.lock() {
            if let Some(tx) = map.remove(id) {
                let _ = tx.send(allow);
            }
        }
    }
}

fn gate(approvals: Arc<WebApprovals>) -> ApproveFn {
    Arc::new(move |req: ApprovalRequest| -> BoxFuture<'static, bool> {
        let approvals = approvals.clone();
        Box::pin(async move {
            let (tx, rx) = oneshot::channel();
            if let Ok(mut map) = approvals.pending.lock() {
                map.insert(req.id.clone(), tx);
            }
            let result = tokio::time::timeout(Duration::from_secs(64), rx).await;
            if let Ok(mut map) = approvals.pending.lock() {
                map.remove(&req.id);
            }
            matches!(result, Ok(Ok(true)))
        })
    })
}

pub struct State {
    pub cfg: Arc<RwLock<Config>>,
    pub registry: Arc<RwLock<Registry>>,
    pub agent: Arc<tokio::sync::Mutex<Option<Agent>>>,
    pub session: Arc<RwLock<Option<SessionMeta>>>,
    pub totals: Arc<RwLock<Usage>>,
    pub approvals: Arc<WebApprovals>,
    pub events: broadcast::Sender<String>,
    pub cancel: Arc<Mutex<Option<CancellationToken>>>,
    pub busy: Arc<AtomicBool>,
    pub token: String,
    pub port: u16,
    pub cwd: PathBuf,
    pub agent_tx: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
}

impl Clone for State {
    fn clone(&self) -> Self {
        State {
            cfg: self.cfg.clone(),
            registry: self.registry.clone(),
            agent: self.agent.clone(),
            session: self.session.clone(),
            totals: self.totals.clone(),
            approvals: self.approvals.clone(),
            events: self.events.clone(),
            cancel: self.cancel.clone(),
            busy: self.busy.clone(),
            token: self.token.clone(),
            port: self.port,
            cwd: self.cwd.clone(),
            agent_tx: self.agent_tx.clone(),
        }
    }
}

impl State {
    pub fn broadcast(&self, value: Value) {
        let _ = self.events.send(value.to_string());
    }

    pub fn configured(&self, cfg: &Config, registry: &Registry) -> bool {
        cfg.is_configured(registry)
    }

    pub async fn start_agent(
        &self,
        session_id: Option<String>,
    ) -> rixagent_core::Result<SessionMeta> {
        let cfg = self.cfg.read().await.clone();
        let registry = self.registry.read().await.clone();
        let session = match session_id {
            Some(id) => Session::open(&id)?,
            None => Session::new(&self.cwd, &cfg.provider, &cfg.model, cfg.effort)?,
        };
        let agent = Agent::new(
            cfg,
            registry,
            session,
            self.agent_tx.clone(),
            gate(self.approvals.clone()),
        )?;
        let meta = agent.session.meta.clone();
        if let Some(token) = self.cancel.lock().ok().and_then(|mut c| c.take()) {
            token.cancel();
        }
        *self.agent.lock().await = Some(agent);
        *self.session.write().await = Some(meta.clone());
        *self.totals.write().await = Usage::default();
        self.broadcast(json!({"type": "session", "session": session_payload(&meta, None)}));
        Ok(meta)
    }

    pub async fn session_payload(&self) -> Value {
        let meta = self.session.read().await.clone();
        match meta {
            Some(meta) => {
                let events = Session::open(&meta.id)
                    .map(|s| s.events)
                    .unwrap_or_default();
                session_payload(&meta, Some(&events))
            }
            None => Value::Null,
        }
    }

    pub async fn snapshot(&self) -> Value {
        let cfg = self.cfg.read().await.clone();
        let registry = self.registry.read().await.clone();
        let configured = cfg.is_configured(&registry);
        let providers: Vec<Value> = registry
            .providers
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "protocol": p.protocol.label(),
                    "env": p.env,
                    "api": p.api,
                    "configured": cfg.key_for(p).is_some(),
                    "keySet": cfg.direct_key(p).is_some(),
                    "local": p.api.contains("127.0.0.1") || p.api.contains("localhost"),
                    "envSet": p.env.iter().any(|v| {
                        std::env::var(v).map(|s| !s.is_empty()).unwrap_or(false)
                    }),
                    "models": p.models.len(),
                    "reasoningModels": p.models.iter().filter(|m| m.reasoning).count(),
                })
            })
            .collect();
        let sessions: Vec<Value> = session::list()
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "title": m.title,
                    "created": m.created,
                    "provider": m.provider,
                    "model": m.model,
                    "effort": m.effort,
                })
            })
            .collect();
        let current = self.session_payload().await;
        let totals = *self.totals.read().await;
        let model = registry.model(&cfg.provider, &cfg.model).cloned();
        json!({
            "version": rixagent_core::VERSION,
            "configured": configured,
            "provider": cfg.provider,
            "model": cfg.model,
            "modelName": model.as_ref().map(|m| m.name.clone()),
            "reasoning": model.as_ref().map(|m| m.reasoning).unwrap_or(false),
            "efforts": model.as_ref().map(|m| m.effort_values()).unwrap_or_default(),
            "effort": cfg.effort,
            "autoApprove": cfg.auto_approve,
            "theme": cfg.theme,
            "providers": providers,
            "sessions": sessions,
            "session": current,
            "totals": {"input": totals.input, "output": totals.output},
            "registry": {"source": registry.source, "fetchedAt": registry.fetched_at, "providers": registry.providers.len(), "models": registry.total_models()},
            "busy": self.busy.load(Ordering::SeqCst),
        })
    }
}

pub fn session_payload(meta: &SessionMeta, events: Option<&[session::Stored]>) -> Value {
    json!({
        "id": meta.id,
        "title": meta.title,
        "created": meta.created,
        "cwd": meta.cwd,
        "provider": meta.provider,
        "model": meta.model,
        "effort": meta.effort,
        "events": events.map(|e| serde_json::to_value(e).unwrap_or(Value::Null)),
    })
}

pub fn event_json(ev: &AgentEvent) -> Option<Value> {
    let value = match ev {
        AgentEvent::Text(delta) => json!({"type": "text", "delta": delta}),
        AgentEvent::Reasoning(delta) => json!({"type": "reasoning", "delta": delta}),
        AgentEvent::Effort(effort) => json!({"type": "effort", "value": effort}),
        AgentEvent::ToolStart {
            id,
            name,
            args,
            risk,
        } => json!({
            "type": "tool_start",
            "id": id,
            "name": name,
            "summary": rixagent_core::safety::summarize_args(args),
            "args": args,
            "risk": risk,
        }),
        AgentEvent::ToolResult {
            id,
            ok,
            output,
            duration_ms,
        } => json!({
            "type": "tool_result",
            "id": id,
            "ok": ok,
            "output": output,
            "duration_ms": duration_ms,
        }),
        AgentEvent::Approval(req) => json!({
            "type": "approval",
            "id": req.id,
            "tool": req.tool,
            "summary": req.summary,
            "args": req.args,
            "risk": req.risk,
        }),
        AgentEvent::Usage(usage) => {
            json!({"type": "usage", "input": usage.input, "output_tokens": usage.output})
        }
        AgentEvent::Done => json!({"type": "done"}),
        AgentEvent::Error(message) => json!({"type": "error", "message": message}),
    };
    Some(value)
}
```

=== FILE: crates/web/src/ws.rs ===
```rust
use std::collections::HashMap;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State as AxumState};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use rixagent_core::{session, Effort};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;

use crate::state::State;

pub fn router() -> Router<State> {
    Router::new().route("/ws", get(upgrade))
}

async fn upgrade(
    ws: WebSocketUpgrade,
    AxumState(state): AxumState<State>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !query
        .get("token")
        .map(|t| t == &state.token)
        .unwrap_or(false)
    {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    if let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok()) {
        let allowed = origin == format!("http://127.0.0.1:{}", state.port)
            || origin == format!("http://localhost:{}", state.port);
        if !allowed {
            return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
        }
    }
    ws.on_upgrade(move |socket| handle(socket, state))
}

async fn handle(socket: WebSocket, state: State) {
    let (mut sink, mut stream) = socket.split();
    let hello = json!({"type": "hello", "state": state.snapshot().await});
    if sink
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    let mut events = state.events.subscribe();
    loop {
        tokio::select! {
            broadcast = events.recv() => {
                match broadcast {
                    Ok(text) => {
                        if sink.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
            incoming = stream.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        handle_client(&state, text.as_str()).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn handle_client(state: &State, raw: &str) {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        state.broadcast(json!({"type": "error", "message": "invalid json"}));
        return;
    };
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "message" => {
            let text = value
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                return;
            }
            if state
                .busy
                .compare_exchange(
                    false,
                    true,
                    std::sync::atomic::Ordering::SeqCst,
                    std::sync::atomic::Ordering::SeqCst,
                )
                .is_err()
            {
                state.broadcast(json!({"type": "error", "message": "a turn is already running"}));
                return;
            }
            let token = CancellationToken::new();
            if let Ok(mut slot) = state.cancel.lock() {
                *slot = Some(token.clone());
            }
            let st = state.clone();
            tokio::spawn(async move {
                let (result, totals, meta) = {
                    let mut guard = st.agent.lock().await;
                    match guard.as_mut() {
                        Some(agent) => {
                            let result = agent.run_turn(&text, token).await;
                            (
                                Some(result),
                                Some(agent.totals()),
                                Some(agent.session.meta.clone()),
                            )
                        }
                        None => (None, None, None),
                    }
                };
                st.busy.store(false, std::sync::atomic::Ordering::SeqCst);
                if let Some(totals) = totals {
                    *st.totals.write().await = totals;
                }
                if let Some(meta) = meta {
                    *st.session.write().await = Some(meta.clone());
                    st.broadcast(json!({"type": "session", "session": crate::state::session_payload(&meta, None)}));
                }
                match result {
                    Some(Ok(())) | Some(Err(rixagent_core::Error::Cancelled)) => {}
                    Some(Err(e)) => {
                        st.broadcast(json!({"type": "error", "message": e.to_string()}))
                    }
                    None => {
                        st.broadcast(json!({"type": "error", "message": "session is not ready"}))
                    }
                }
                st.broadcast(json!({"type": "busy", "busy": false}));
            });
        }
        "approve" => {
            let id = value.get("id").and_then(Value::as_str).unwrap_or("");
            let allow = value.get("allow").and_then(Value::as_bool).unwrap_or(false);
            state.approvals.resolve(id, allow);
        }
        "cancel" => {
            if let Ok(slot) = state.cancel.lock() {
                if let Some(token) = slot.as_ref() {
                    token.cancel();
                }
            }
        }
        "set_model" => {
            let provider = value
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let model = value
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let effort = value
                .get("effort")
                .and_then(Value::as_str)
                .and_then(|e| e.parse::<Effort>().ok());
            let st = state.clone();
            tokio::spawn(async move {
                if let Err(e) = apply_model(&st, provider, model, effort).await {
                    st.broadcast(json!({"type": "error", "message": e}));
                }
            });
        }
        "new_session" => {
            let st = state.clone();
            tokio::spawn(async move {
                match st.start_agent(None).await {
                    Ok(meta) => st.broadcast(json!({
                        "type": "session",
                        "session": crate::state::session_payload(&meta, Some(&[])),
                    })),
                    Err(e) => st.broadcast(json!({"type": "error", "message": e.to_string()})),
                }
            });
        }
        "load_session" => {
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let st = state.clone();
            tokio::spawn(async move {
                match st.start_agent(Some(id)).await {
                    Ok(meta) => {
                        let events = session::Session::open(&meta.id)
                            .map(|s| s.events)
                            .unwrap_or_default();
                        st.broadcast(json!({
                            "type": "session",
                            "session": crate::state::session_payload(&meta, Some(&events)),
                        }));
                    }
                    Err(e) => st.broadcast(json!({"type": "error", "message": e.to_string()})),
                }
            });
        }
        "rename" => {
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let title = value
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Err(e) = session::rename(&id, &title) {
                state.broadcast(json!({"type": "error", "message": e.to_string()}));
            } else {
                state.broadcast(json!({"type": "renamed", "id": id, "title": title}));
            }
        }
        _ => {
            state.broadcast(json!({"type": "error", "message": format!("unknown message {kind}")}))
        }
    }
}

async fn apply_model(
    state: &State,
    provider: String,
    model: String,
    effort: Option<Effort>,
) -> Result<(), String> {
    let registry = state.registry.read().await.clone();
    let Some(p) = registry.provider(&provider) else {
        return Err(format!("unknown provider {provider}"));
    };
    let Some(m) = p.models.iter().find(|m| m.id == model) else {
        return Err(format!("unknown model {model}"));
    };
    {
        let mut cfg = state.cfg.write().await;
        if cfg.provider != provider {
            if provider != "custom" {
                cfg.base_url = None;
            }
            cfg.api_key.clear();
            cfg.project = None;
        }
        cfg.provider = provider.clone();
        cfg.model = model.clone();
        if let Some(effort) = effort {
            cfg.effort = effort;
        } else if !m.reasoning || m.efforts.is_empty() {
            cfg.effort = Effort::Auto;
        }
        cfg.save().map_err(|e| e.to_string())?;
    }
    let mut guard = state.agent.lock().await;
    if let Some(agent) = guard.as_mut() {
        let cfg = state.cfg.read().await.clone();
        agent
            .reconfigure(&cfg, &registry)
            .map_err(|e| e.to_string())?;
        let meta = agent.session.meta.clone();
        drop(guard);
        *state.session.write().await = Some(meta);
        let cfg = state.cfg.read().await.clone();
        state.broadcast(
            json!({"type": "model", "provider": provider, "model": model, "effort": cfg.effort}),
        );
    }
    Ok(())
}
```

=== FILE: crates/web/tests/api.rs ===
```rust
use std::sync::{Arc, OnceLock};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use rixagent_core::registry::{Model, Protocol, Provider, Registry};
use rixagent_core::{Config, Effort};
use rixagent_web::{build_state, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;

fn config_dir() -> &'static std::path::Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("TERMAGENT_CONFIG_DIR", d.path());
        d
    });
    dir.path()
}

fn configured_cfg(_base: &str) -> Config {
    Config {
        provider: "mock".into(),
        model: "mock-model".into(),
        api_key: "sk-test-secret".into(),
        effort: Effort::Auto,
        ..Config::default()
    }
}

fn mock_registry(base: &str) -> Registry {
    Registry {
        fetched_at: 0,
        source: "test".into(),
        providers: vec![Provider {
            id: "mock".into(),
            name: "Mock".into(),
            env: vec!["MOCK_API_KEY".into()],
            api: base.to_string(),
            protocol: Protocol::OpenAi,
            models: vec![Model {
                id: "mock-model".into(),
                name: "Mock Model".into(),
                reasoning: true,
                efforts: vec!["low".into(), "high".into()],
                tool_call: true,
                context: 64_000,
                cost_in: 0.0,
                cost_out: 0.0,
            }],
        }],
    }
}

async fn mock_server() -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"hi there\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n";
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut buf = vec![0u8; 65536];
            let _ = socket.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });
    (format!("http://{addr}"), hits)
}

async fn state() -> State {
    let _ = config_dir();
    let (base, _hits) = mock_server().await;
    let registry = mock_registry(&base);
    let cwd = tempfile::tempdir().unwrap();
    let st = build_state(
        configured_cfg(&base),
        registry,
        cwd.path().to_path_buf(),
        6033,
    );
    st.start_agent(None).await.unwrap();
    st
}

async fn call(st: &State, req: Request<Body>) -> (StatusCode, String) {
    let app = rixagent_web::app(st.clone());
    let resp = app.oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

fn authorized(st: &State, method: &str, uri: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("x-rixagent-token", &st.token)
        .header("content-type", "application/json")
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn api_requires_the_boot_token() {
    let st = state().await;
    let (status, _) = call(
        &st,
        Request::builder()
            .uri("/api/state")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(&st, authorized(&st, "GET", "/api/state")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"configured\":true"));
    assert!(!body.contains("sk-test-secret"), "api key leaked: {body}");
    assert!(body.contains("\"providers\""));
    assert!(body.contains("\"session\""));
}

#[tokio::test]
async fn index_injects_the_token() {
    let st = state().await;
    let (status, body) = call(
        &st,
        Request::builder().uri("/").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(&st.token));
}

#[tokio::test]
async fn models_endpoint_lists_only_a_provider() {
    let _ = config_dir();
    let registry = Registry::snapshot().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let st = build_state(Config::default(), registry, cwd.path().to_path_buf(), 6033);
    let (status, body) = call(
        &st,
        authorized(&st, "GET", "/api/models?provider=anthropic"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("claude"));
    assert!(!body.contains("api_key"));
    let (status, _) = call(&st, authorized(&st, "GET", "/api/models?provider=nope")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn onboarding_requires_a_key_then_succeeds() {
    let _ = config_dir();
    std::env::remove_var("ANTHROPIC_API_KEY");
    let registry = Registry::snapshot().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let cfg = Config {
        base_url: Some("http://127.0.0.1:9/old".into()),
        ..Config::default()
    };
    let st = build_state(cfg, registry, cwd.path().to_path_buf(), 6033);
    let body = serde_json::json!({"provider":"anthropic","model":"claude-fable-5-2"}).to_string();
    let req = Request::builder()
        .method("POST")
        .uri("/api/onboard")
        .header("x-rixagent-token", &st.token)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let (status, text) = call(&st, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");

    let body = serde_json::json!({
        "provider":"anthropic","model":"claude-fable-5-2","api_key":"sk-ant-test","effort":"medium"
    })
    .to_string();
    let req = Request::builder()
        .method("POST")
        .uri("/api/onboard")
        .header("x-rixagent-token", &st.token)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let (status, text) = call(&st, req).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("\"configured\":true"));
    let saved = Config::load().unwrap();
    assert!(
        saved.base_url.is_none(),
        "stale base url survived onboarding"
    );
}

#[tokio::test]
async fn session_ids_reject_traversal() {
    let st = state().await;
    let (status, _) = call(
        &st,
        authorized(&st, "DELETE", "/api/sessions/..%2F..%2Fetc"),
    )
    .await;
    assert!(
        status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
        "{status}"
    );
}

#[tokio::test]
async fn websocket_streams_a_turn_end_to_end() {
    let st = state().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = rixagent_web::app(st.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let bad =
        tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws?token=wrong")).await;
    assert!(bad.is_err(), "unauthorized websocket connected");

    let url = format!("ws://127.0.0.1:{port}/ws?token={}", st.token);
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = ws.next().await.unwrap().unwrap().into_text().unwrap();
    assert!(hello.contains("\"hello\""), "{hello}");

    ws.send(tokio_tungstenite::tungstenite::Message::Text(
        serde_json::json!({"type":"message","text":"say hi"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    let mut saw_text = false;
    let mut saw_done = false;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && !saw_done {
        let Ok(Some(Ok(msg))) =
            tokio::time::timeout(std::time::Duration::from_millis(800), ws.next()).await
        else {
            continue;
        };
        if !msg.is_text() {
            continue;
        }
        let text = msg.into_text().unwrap();
        if text.contains("\"text\"") && text.contains("hi there") {
            saw_text = true;
        }
        if text.contains("\"done\"") {
            saw_done = true;
        }
    }
    assert!(saw_text, "no streamed text");
    assert!(saw_done, "turn never finished");
}
```
