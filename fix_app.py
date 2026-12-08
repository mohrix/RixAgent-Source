import re

path = 'crates/tui/src/app.rs'
with open(path, 'r') as f:
    content = f.read()

# 1. تنظيف قائمة SLASH_COMMANDS من أي تكرار سابق
content = re.sub(r'\s*\("/about", "[^"]*"\),', '', content)
content = re.sub(r'\s*\("/skills", "[^"]*"\),', '', content)

# إضافة الأوامر بشكل نظيف قبل /help
content = content.replace('    ("/help", "keys and commands"),', 
                          '    ("/about", "Developer info and contacts"),\n    ("/skills", "list available custom skills"),\n    ("/help", "keys and commands"),')

# 2. حذف أي أكواد قديمة مكررة (تنظيف)
content = re.sub(r'\s*"/about" => \{.*?self\.chat\.notice\([^)]*\);\s*\}', '', content, flags=re.DOTALL)
content = re.sub(r'\s*"/skills" => \{.*?self\.chat\.notice\([^)]*\);\s*\}', '', content, flags=re.DOTALL)

# 3. الأكواد الجديدة (الجمجمة + المهارات)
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
                    skill_list.push_str("No skills found. Create one in ~/.rixagent/skills/\\n");
                }
                self.chat.notice(&skill_list);
            }
'''

# 4. حقن الأكواد فوق "/help" مباشرة
content = content.replace('            "/help" => {', about_logic + skills_logic + '            "/help" => {')

with open(path, 'w') as f:
    f.write(content)

print("✅ app.rs fixed successfully (About + Skills added)!")
