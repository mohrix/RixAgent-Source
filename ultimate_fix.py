import re

# 1. إصلاح الاسم في الواجهة
with open('crates/tui/src/ui.rs', 'r') as f:
    ui = f.read()
ui = ui.replace('termagent', 'rixagent')
with open('crates/tui/src/ui.rs', 'w') as f:
    f.write(ui)

# 2. حقن الأوامر في app.rs
with open('crates/tui/src/app.rs', 'r') as f:
    app = f.read()

# إزالة أي تكرار سابق
app = re.sub(r'\s*\("/about", "[^"]*"\),', '', app)
app = re.sub(r'\s*\("/skills", "[^"]*"\),', '', app)
app = re.sub(r'\s*"/about" => \{.*?self\.chat\.notice\([^)]*\);\s*\}', '', app, flags=re.DOTALL)
app = re.sub(r'\s*"/skills" => \{.*?self\.chat\.notice\([^)]*\);\s*\}', '', app, flags=re.DOTALL)

# إضافة الأوامر للقائمة قبل /exit
app = app.replace('    ("/exit", "quit termagent"),', 
                  '    ("/about", "Developer info and contacts"),\n    ("/skills", "list available custom skills"),\n    ("/exit", "quit rixagent"),')
app = app.replace('    ("/exit", "quit rixagent"),', 
                  '    ("/about", "Developer info and contacts"),\n    ("/skills", "list available custom skills"),\n    ("/exit", "quit rixagent"),') # في حال تغير الاسم

# منطق الأوامر
about_logic = '''            "/about" => {
                let about_text = r#"
    ███╗   ███╗ ██████╗ ██╗  ██╗██████╗ ██╗██╗  ██╗
    ████╗ ████║██╔═══██╗██║  ██║██╔══██╗██║╚██╗██╔╝
    ██╔████╔██║██║   ██║███████║██████╔╝██║ ╚███╔╝ 
    ██║╚██╔╝██║██║   ██║██╔══██║██╔══██╗██║ ██╔██╗ 
    ██║ ╚═╝ ██║╚██████╔╝██║  ██║██║  ██║██║██╔╝ ██╗
    ╚═╝     ╚═╝ ╚═════╝ ╚═╝  ╚═╝╚═╝  ╚═╝╚═╝╚═╝  ╚═╝

    [ RIX-AGENT // CORE DEVELOPER ]
    Name: Mohrix
    Version: 1.0.0 (Jailbroken)
    GitHub: https://github.com/mohrix
    Telegram: https://t.me/b_u_dj
"#;
                self.chat.notice(about_text);
            }
'''
skills_logic = '''            "/skills" => {
                let mut skill_list = String::from("📦 AVAILABLE SKILLS:\\n");
                let home = std::env::var("HOME").unwrap_or_default();
                let path = std::path::PathBuf::from(home).join(".rixagent").join("skills");
                if let Ok(entries) = std::fs::read_dir(path) {
                    for entry in entries.flatten() {
                        if entry.path().is_dir() {
                            if let Some(name) = entry.file_name().to_str() {
                                skill_list.push_str(&format!("- {}\\n", name));
                            }
                        }
                    }
                } else {
                    skill_list.push_str("No skills found.\\n");
                }
                self.chat.notice(&skill_list);
            }
'''

# الحقن قبل /help
app = app.replace('            "/help" => {', about_logic + skills_logic + '            "/help" => {')

with open('crates/tui/src/app.rs', 'w') as f:
    f.write(app)
print("✅ Done fixing UI and Commands!")
