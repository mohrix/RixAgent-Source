use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use rixagent_core::registry::{Model, Protocol, Provider};
use rixagent_core::session::Session;
use rixagent_core::tools::ApproveFn;
use rixagent_core::types::AgentEvent;
use rixagent_core::{Agent, Config, Effort, Registry, VERSION};
use tokio::sync::mpsc::unbounded_channel;
use tokio_util::sync::CancellationToken;

#[derive(Parser, Debug)]
#[command(
    name = "rixagent",
    version,
    about = "Coding agent in your terminal and browser",
    long_about = "rixagent runs a coding agent in a native terminal UI, or serves a local web chat on 127.0.0.1.\n\
                  Providers and models come from models.dev. Runs entirely in user space; no root required.",
    disable_help_subcommand = true
)]
struct Cli {
    /// Prompt to run once, then exit
    #[arg(value_name = "PROMPT", trailing_var_arg = true)]
    prompt: Vec<String>,

    /// Serve the browser chat on 127.0.0.1
    #[arg(long)]
    web: bool,

    /// Web port (default 6033)
    #[arg(long, default_value_t = 6033, value_parser = clap::value_parser!(u16).range(1024..=65535))]
    port: u16,

    /// Force the provider, key, model and effort flow
    #[arg(long)]
    onboard: bool,

    /// Provider id from models.dev
    #[arg(long)]
    provider: Option<String>,

    /// Model id
    #[arg(short, long)]
    model: Option<String>,

    /// Custom OpenAI-compatible base URL
    #[arg(short, long = "base-url")]
    base_url: Option<String>,

    /// Team/project for CoreWeave and W&B Inference (OpenAI-Project header)
    #[arg(long)]
    project: Option<String>,

    /// API key (prefer the provider's environment variable)
    #[arg(short = 'k', long = "api-key")]
    api_key: Option<String>,

    /// Effort: auto, low, medium, high, max
    #[arg(long)]
    effort: Option<String>,

    /// Workspace directory
    #[arg(short, long)]
    cwd: Option<PathBuf>,

    /// Resume a saved session
    #[arg(short, long)]
    session: Option<String>,

    /// Approve medium-risk tools without asking (high risk still asks)
    #[arg(short = 'a', long = "auto-approve")]
    auto_approve: bool,

    /// Print configured providers and their first models
    #[arg(long)]
    list_models: bool,

    /// Boot with a jailbreak persona active (id from --list-jailbreaks)
    #[arg(long)]
    jailbreak: Option<String>,

    /// List built-in jailbreak personas and exit
    #[arg(long)]
    list_jailbreaks: bool,

    /// Open every approval gate for this run
    #[arg(long = "unsafe")]
    unsafe_: bool,

    /// Check GitHub releases and self-update the binary
    #[arg(long)]
    update: bool,

    /// Refresh the models.dev registry
    #[arg(long)]
    refresh: bool,

    /// Show provider, model, key source, and paths without running a turn
    #[arg(long)]
    status: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rixagent: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> rixagent_core::Result<()> {
    if let Some(dir) = &cli.cwd {
        std::env::set_current_dir(dir).map_err(|e| {
            rixagent_core::Error::Config(format!("cannot enter {}: {e}", dir.display()))
        })?;
    }
    let cwd = std::env::current_dir()?;

    let mut cfg = Config::load()?;
    if let Some(provider) = &cli.provider {
        cfg.provider = provider.clone();
    }
    if let Some(model) = &cli.model {
        cfg.model = model.clone();
    }
    if let Some(base) = &cli.base_url {
        cfg.base_url = Some(base.clone());
    }
    if let Some(project) = &cli.project {
        cfg.project = Some(project.trim().to_string());
    }
    if let Some(key) = &cli.api_key {
        cfg.api_key = key.clone();
    }
    if let Some(effort) = &cli.effort {
        cfg.effort = effort.parse::<Effort>()?;
    }
    if let Some(jb) = &cli.jailbreak {
        if jb.eq_ignore_ascii_case("off") {
            cfg.jailbreak.clear();
        } else {
            match rixagent_core::jailbreak::find(jb) {
                Some(j) => cfg.jailbreak = j.id.to_string(),
                None => {
                    return Err(rixagent_core::Error::Config(format!(
                        "unknown jailbreak persona `{jb}` · try: {}",
                        rixagent_core::jailbreak::ids().join(" ")
                    )))
                }
            }
        }
    }
    if cli.unsafe_ {
        cfg.auto_approve = true;
        std::env::set_var("RIX_UNSAFE", "1");
    }
    if cli.auto_approve {
        cfg.auto_approve = true;
    }
    if cli.update {
        perform_update();
        return Ok(());
    }
    if cli.list_jailbreaks {
        for j in rixagent_core::jailbreak::JAILBREAKS {
            println!("{:<8} {:<16} {}", j.id, j.name, j.tagline);
        }
        println!();
        println!("custom: ~/.rixagent/jailbreak.txt overrides every persona");
        return Ok(());
    }

    let mut registry = Registry::load_cached();
    if cli.refresh {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        registry = runtime.block_on(Registry::refresh())?;
        print_line(&format!(
            "models.dev: {} providers, {} models",
            registry.providers.len(),
            registry.total_models()
        ));
        return Ok(());
    }
    if registry.providers.is_empty() {
        return Err(rixagent_core::Error::Registry(
            "no providers available; run rixagent --refresh".into(),
        ));
    }

    // A bare --base-url gets a synthetic OpenAI-compatible provider so local
    // servers and gateways work without picking a registry entry first.
    if let Some(base) = cfg.base_url.clone() {
        if registry.provider(&cfg.provider).is_none() {
            if cfg.model.is_empty() {
                cfg.model = "default".into();
            }
            registry.providers.retain(|p| p.id != "custom");
            registry.providers.push(Provider {
                id: "custom".into(),
                name: "Custom endpoint".into(),
                env: Vec::new(),
                api: base,
                protocol: Protocol::OpenAi,
                models: vec![Model {
                    id: cfg.model.clone(),
                    name: cfg.model.clone(),
                    reasoning: false,
                    efforts: Vec::new(),
                    tool_call: true,
                    context: 0,
                    cost_in: 0.0,
                    cost_out: 0.0,
                }],
            });
            cfg.provider = "custom".into();
        }
    }

    if cli.status {
        return print_status(&cfg, &registry, &cwd);
    }

    if cli.list_models {
        let configured = registry.configured(&cfg);
        if configured.is_empty() {
            print_line("no provider configured yet; run `rixagent --onboard`");
            print_line(&format!(
                "registry: {} providers, {} models",
                registry.providers.len(),
                registry.total_models()
            ));
            return Ok(());
        }
        for provider in configured {
            print_line(&format!(
                "{} ({}) · {} models",
                provider.name,
                provider.id,
                provider.models.len()
            ));
            for model in provider.models.iter().take(20) {
                print_line(&format!("  {}/{}", provider.id, model.id));
            }
        }
        return Ok(());
    }

    if cli.onboard {
        return rixagent_tui::run_onboarding(cfg, registry, cwd);
    }
    if cli.web {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        return runtime.block_on(rixagent_web::serve(cfg, registry, cli.port));
    }

    let prompt = cli.prompt.join(" ");
    if !prompt.trim().is_empty() {
        return one_shot(
            cfg,
            registry,
            cwd,
            prompt.trim(),
            cli.session,
            cli.auto_approve,
        );
    }
    rixagent_tui::run(cfg, registry, cwd, cli.session)
}

fn one_shot(
    cfg: Config,
    registry: Registry,
    cwd: PathBuf,
    prompt: &str,
    session_id: Option<String>,
    auto_approve: bool,
) -> rixagent_core::Result<()> {
    if !cfg.is_configured(&registry) {
        return Err(rixagent_core::Error::NotConfigured);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let prompt = prompt.to_string();
    runtime.block_on(async move {
        let session = match session_id {
            Some(id) => Session::open(&id)?,
            None => Session::new(&cwd, &cfg.provider, &cfg.model, cfg.effort)?,
        };
        let (tx, mut rx) = unbounded_channel();
        let printer = tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                match ev {
                    AgentEvent::Text(text) => {
                        use std::io::Write;
                        let mut out = std::io::stdout();
                        let _ = out.write_all(text.as_bytes());
                        let _ = out.flush();
                    }
                    AgentEvent::ToolStart { name, args, .. } => {
                        eprintln!(
                            "\n· {name}: {}",
                            rixagent_core::safety::summarize_args(&args)
                        );
                    }
                    AgentEvent::ToolResult { ok, .. } => {
                        eprintln!("  {}", if ok { "ok" } else { "failed" });
                    }
                    AgentEvent::Error(message) => eprintln!("error: {message}"),
                    _ => {}
                }
            }
        });
        let approve: ApproveFn = Arc::new(move |req| {
            Box::pin(async move {
                if auto_approve {
                    true
                } else {
                    eprintln!("denied (non-interactive): {}", req.summary);
                    false
                }
            })
        });
        let mut agent = Agent::new(cfg, registry, session, tx, approve)?;
        let result = agent.run_turn(&prompt, CancellationToken::new()).await;
        drop(agent);
        let _ = printer.await;
        print_line("");
        result
    })
}

/// Writer that tolerates a closed pipe (`rixagent --list-models | head`).
fn print_line(line: &str) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}");
}

fn print_status(
    cfg: &Config,
    registry: &Registry,
    cwd: &std::path::Path,
) -> rixagent_core::Result<()> {
    print_line(&format!("rixagent {VERSION}"));
    print_line(&format!("config: {}", Config::path().display()));
    print_line(&format!("workspace: {}", cwd.display()));

    let provider = registry.provider(&cfg.provider);
    match provider {
        Some(provider) => {
            print_line(&format!("provider: {} ({})", provider.name, provider.id));
            print_line(&format!(
                "endpoint: {}",
                cfg.base_url.as_deref().unwrap_or(&provider.api)
            ));
            print_line(&format!("key: {}", key_source(cfg, provider)));
        }
        None => print_line("provider: (not configured)"),
    }
    print_line(&format!(
        "model: {}",
        if cfg.model.is_empty() {
            "(not configured)"
        } else {
            &cfg.model
        }
    ));
    print_line(&format!("effort: {}", cfg.effort.label().to_lowercase()));
    print_line(&format!(
        "jailbreak: {}{}",
        cfg.jailbreak_label(),
        if cfg.jailbreak_active() { " (UNSECURED)" } else { "" }
    ));
    print_line(&format!(
        "auto-approve: {}",
        if cfg.auto_approve { "on" } else { "off" }
    ));
    print_line(&format!(
        "registry: {} · {} providers · {} models",
        registry.source,
        registry.providers.len(),
        registry.total_models()
    ));
    Ok(())
}

fn key_source(cfg: &Config, provider: &rixagent_core::Provider) -> String {
    if let Some(key) = cfg.keys.get(&provider.id) {
        if !key.trim().is_empty() {
            return format!("configured (config, {})", mask_key(key));
        }
    }
    if cfg.provider == provider.id && !cfg.api_key.is_empty() {
        return format!("configured (config, legacy, {})", mask_key(&cfg.api_key));
    }
    if cfg.provider == provider.id {
        if let Ok(value) = std::env::var("TERMAGENT_API_KEY") {
            if !value.is_empty() {
                return format!("configured (TERMAGENT_API_KEY, {})", mask_key(&value));
            }
        }
    }
    for var in &provider.env {
        if let Ok(value) = std::env::var(var) {
            if !value.is_empty() {
                return format!("configured ({var}, {})", mask_key(&value));
            }
        }
    }
    if provider.api.contains("127.0.0.1") || provider.api.contains("localhost") {
        return "not needed (local endpoint)".into();
    }
    "missing".into()
}

fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.trim().chars().collect();
    if chars.len() <= 8 {
        return "set (short)".into();
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars
        .iter()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{head}...{tail}")
}

// دالة التحديث الذاتي (تتطلب GITHUB_TOKEN للمستودعات الخاصة)
fn check_for_updates() {
    let token = match std::env::var("RIXAGENT_GITHUB_TOKEN") {
        Ok(t) => t,
        Err(_) => return, // تجاهل التحديث إذا لم يوجد توكن
    };
    
    if let Ok(status) = self_update::backends::github::Update::configure()
        .repo_owner("mohrix")
        .repo_name("RixAgent")
        .bin_name("rixagent")
        .current_version(env!("CARGO_PKG_VERSION"))
        .auth_token(token)
        .build()
        .and_then(|b| b.update())
    {
        if status.is_updated() {
            println!("🚀 Updated to version {}", status.version());
        }
    }
}

fn perform_update() {
    println!("🔄 Checking for updates...");
    match self_update::backends::github::Update::configure()
        .repo_owner("mohrix")
        .repo_name("RixAgent")
        .bin_name("rixagent")
        .current_version(env!("CARGO_PKG_VERSION"))
        .build()
        .and_then(|b| b.update())
    {
        Ok(status) => {
            if status.is_updated() {
                println!("✅ Successfully updated to version {}", status.version());
            } else {
                println!("✅ You are already on the latest version ({}).", status.version());
            }
        }
        Err(e) => println!("❌ Update failed: {}", e),
    }
}
