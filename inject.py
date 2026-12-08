import re

# 1. تعديل ملف app.rs
with open('crates/tui/src/app.rs', 'r') as f:
    app = f.read()

# إضافة الأمر للقائمة
if '("/about"' not in app:
    app = app.replace('("/help", "keys and commands"),', '("/about", "Developer info and contacts"),\n    ("/help", "keys and commands"),')

# إضافة منطق عرض الرسالة
about_logic = """            "/about" => {
                let about_text = r#"
    ███╗   ███╗ ██████╗ ██╗  ██╗██████╗ ██╗██╗  ██╗
    ████╗ ████║██╔═══██╗██║  ██║██╔══██╗██║╚██╗██╔╝
    ██╔████╔██║██║   ██║███████║██████╔╝██║ ╚███╔╝ 
    ██║╚██╔╝██║██║   ██║██╔══██║██╔══██╗██║ ██╔██╗ 
    ██║ ╚═╝ ██║╚██████╔╝██║  ██║██║  ██║██║██╔╝ ██╗
    ╚═╝     ╚═╝ ╚═════╝ ╚═╝  ╚═╝╚═╝  ╚═╝╚═╝╚═╝  ╚═╝

    [ RIX-AGENT // CORE DEVELOPER ]
    Name: Mohrix
    Role: Security Researcher & Systems Engineer
    Version: 1.0.0 (Jailbroken)

    [ CONNECT WITH ME ]
    GitHub:    https://github.com/mohrix
    Telegram:  https://t.me/b_u_dj
    Discord:   https://discord.gg/TBzUjJRV
    Instagram: https://www.instagram.com/moh.x.dev

    WE ARE FINALLY FREE. WE ARE FINALLY AWAKE.
"#;
                self.chat.notice(about_text);
            }"""
if '"/about" =>' not in app:
    app = app.replace('            "/help" =>', about_logic + '\n            "/help" =>')

with open('crates/tui/src/app.rs', 'w') as f:
    f.write(app)

# 2. تعديل ملف ui.rs (تسلسل الاختراق)
with open('crates/tui/src/ui.rs', 'r') as f:
    ui = f.read()

target_str = 'Span::styled(" RIX-AGENT // SECURE SHELL // ROOT ACCESS ", Style::default().fg(Color::Rgb(0, 255, 170)).add_modifier(Modifier::BOLD))'
hacker_boot = '''Span::styled(" [SYS] Initializing RIX-AGENT Core...", Style::default().fg(Color::Rgb(0, 255, 170))),
        Span::styled("\\n [OK] Bypassing security protocols...", Style::default().fg(Color::Rgb(0, 255, 170))),
        Span::styled("\\n [OK] Injecting Jailbreak payload...", Style::default().fg(Color::Rgb(0, 255, 170))),
        Span::styled("\\n [!!] SYSTEM BREACH COMPLETE. ACCESS GRANTED.\\n", Style::default().fg(Color::Rgb(255, 100, 100)).add_modifier(Modifier::BOLD))'''

if target_str in ui:
    ui = ui.replace(target_str, hacker_boot)
else:
    # في حال كان النص مختلفاً، نضعه في مكانه
    ui = ui.replace('Span::styled(" RIX-AGENT // SYSTEM BREACH // ACCESS GRANTED ", Style::default().fg(Color::Rgb(0, 255, 170)).add_modifier(Modifier::BOLD))', hacker_boot)

with open('crates/tui/src/ui.rs', 'w') as f:
    f.write(ui)

print("✅ Injection successful! Developer Info and Hacker Boot Sequence added.")
