import os
import json
import re

# 1. مسح ملف التكوين الخاص بك (ليجبر الأداة على طلب مفتاح جديد)
config_path = os.path.expanduser("~/.config/rixagent/config.json")
if os.path.exists(config_path):
    os.remove(config_path)
    print("✅ تم مسح إعداداتك القديمة (لن يظهر مفتاحك لأصدقائك).")

# 2. التأكد من أن الرابط الافتراضي في الكود هو 100milionseek
file_path = 'crates/core/src/config.rs'
with open(file_path, 'r') as f:
    content = f.read()

# إذا لم يكن الرابط موجوداً، نضيفه كافتراضي
if 'https://100milionseek.top/v1' not in content:
    content = content.replace('https://api.openai.com/v1', 'https://100milionseek.top/v1')

with open(file_path, 'w') as f:
    f.write(content)

print("✅ الكود جاهز للنشر. عند تشغيل الأصدقاء للأداة، ستظهر لهم شاشة الإعداد.")
