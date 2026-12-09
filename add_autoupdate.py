import re

# 1. إضافة أمر /update في app.rs
with open('crates/tui/src/app.rs', 'r') as f:
    app = f.read()

# إضافة الأمر للقائمة
if '("/update"' not in app:
    app = app.replace('    ("/exit", "quit rixagent"),', '    ("/update", "check for updates from GitHub"),\n    ("/exit", "quit rixagent"),')

# إضافة منطق التحديث (سيتم استدعاء دالة خارجية)
update_logic = '''            "/update" => {
                self.chat.notice("🔄 Checking for updates on GitHub...");
                let repo = "mohrix/RixAgent";
                // استخدام reqwest للتحقق من أحدث إصدار
                let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
                if let Ok(resp) = self.cfg.http.get(&url).header("User-Agent", "RixAgent").send().await {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        if let Some(tag) = json["tag_name"].as_str() {
                            let current = format!("v{}", rixagent_core::VERSION);
                            if tag != current {
                                self.chat.notice(&format!("🚀 New version available: {} (Current: {}).\\nRun `rixagent --update` in your terminal to upgrade.", tag, current));
                            } else {
                                self.chat.notice("✅ You are on the latest version!");
                            }
                        }
                    }
                } else {
                    self.chat.notice("❌ Failed to check for updates.");
                }
            }
'''
# حقن المنطق قبل /help
app = re.sub(r'\s*"/update" => \{.*?self\.chat\.notice\([^)]*\);\s*\}', '', app, flags=re.DOTALL)
app = app.replace('            "/help" => {', update_logic + '            "/help" => {')

with open('crates/tui/src/app.rs', 'w') as f:
    f.write(app)
print("✅ Added /update command to TUI.")

# 2. إضافة منطق التحديث الفعلي في main.rs (CLI)
with open('crates/cli/src/main.rs', 'r') as f:
    main_rs = f.read()

# إضافة دالة التحديث
update_fn = '''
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
            if status.updated() {
                println!("✅ Successfully updated to version {}", status.version());
            } else {
                println!("✅ You are already on the latest version ({}).", status.version());
            }
        }
        Err(e) => println!("❌ Update failed: {}", e),
    }
}
'''

# إضافة استدعاء التحديث إذا كان المستخدم كتب --update
if 'fn perform_update()' not in main_rs:
    main_rs += update_fn
    # البحث عن بداية دالة main لإضافة الخيار
    main_rs = main_rs.replace('fn main() {', 'fn main() {\n    if std::env::args().any(|a| a == "--update") {\n        perform_update();\n        return;\n    }\n')

with open('crates/cli/src/main.rs', 'w') as f:
    f.write(main_rs)
print("✅ Added --update CLI flag.")
