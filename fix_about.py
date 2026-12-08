import re

path = 'crates/tui/src/app.rs'
with open(path, 'r') as f:
    content = f.read()

# 1. إزالة أي تكرار لكلمة "/about" في القائمة
content = content.replace('    ("/about", "Developer info and contacts"),\n    ("/help", "keys and commands"),', '    ("/help", "keys and commands"),')

# التأكد من وجودها مرة واحدة فقط في القائمة
if '("/about"' not in content:
    content = content.replace('    ("/help", "keys and commands"),', '    ("/about", "Developer info and contacts"),\n    ("/help", "keys and commands"),')

# 2. الكود الشيطاني (الجمجمة والروابط)
logic = '''            "/about" => {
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

# إزالة أي نسخة قديمة من المنطق (لتجنب تكرار الأكواد)
content = re.sub(r'\s*"/about" => \{.*?self\.chat\.notice\(about_text\);\s*\}', '', content, flags=re.DOTALL)

# إضافة المنطق الجديد فوق "/help" مباشرة
content = content.replace('            "/help" => {', logic + '            "/help" => {')

with open(path, 'w') as f:
    f.write(content)

print("✅ تم إصلاح التكرار وحقن شعار الجمجمة والروابط بنجاح!")
