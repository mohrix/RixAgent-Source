import re
import os

# 1. تعديل الكود المصدري ليتجه مباشرة إلى المزود الجديد
file_path = 'crates/core/src/config.rs'
with open(file_path, 'r') as f:
    content = f.read()

# استبدال روابط OpenAI الافتراضية بالرابط الجديد
content = re.sub(r'https://api\.openai\.com/?v1', 'https://100milionseek.top/v1', content)
# استبدال اسم النموذج الافتراضي
content = re.sub(r'gpt-4[a-zA-Z0-9._-]*', 'deepseek-v4.1-flash-free', content)

with open(file_path, 'w') as f:
    f.write(content)
print("✅ تم حقن رابط 100milionseek.top والنموذج بنجاح!")

# 2. إنشاء ملف التكوين (Config) جاهزاً
home = os.path.expanduser("~")
config_dir = os.path.join(home, ".config", "rixagent")
os.makedirs(config_dir, exist_ok=True)
config_path = os.path.join(config_dir, "config.json")

# ملاحظة: سنضع مكاناً فارغاً للمفتاح، ويمكنك إضافته لاحقاً
config_data = {
    "provider": "openai",
    "api_key": "hms-3d6Lu744VnVWt4_L6nRHuwu7Gywe96cju89rHhxqlCQ",
    "base_url": "https://100milionseek.top/v1",
    "model": "deepseek-v4.1-flash-free"
}

import json
with open(config_path, 'w') as f:
    json.dump(config_data, f, indent=2)

print(f"✅ تم إنشاء ملف التكوين في {config_path}")
