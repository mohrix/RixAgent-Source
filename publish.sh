#!/bin/bash
set -e

# 1. البناء المحلي (Termux - Android/Linux arm64)
echo "🔨 Building RixAgent for local architecture..."
cargo build --release

# 2. نسخ الملف التنفيذي إلى حزمة npm الخاصة بـ arm64
echo "📦 Copying binary to npm package..."
mkdir -p npm/rixagent-linux-arm64/bin
cp target/release/rixagent npm/rixagent-linux-arm64/bin/rixagent

# 3. إذا كنت تستخدم أندرويد (Termux)، استخدم linux-arm64 في npm
# (ملاحظة: npm يعتبر أندرويد ضمن نظام لينكس)

# 4. رفع الكود إلى GitHub ليقوم Actions بالبناء لباقي الأنظمة
echo "🚀 Pushing to GitHub to trigger CI build..."
git add .
git commit -m "Release v1.0.0" || echo "Nothing to commit"
git push origin main

# 5. إنشاء إصدار (Tag) ليقوم GitHub Actions ببناء باقي الأنظمة
# ملاحظة: قم بتغيير الرقم في كل مرة تنشر فيها إصداراً جديداً
git tag v1.0.0
git push origin v1.0.0

echo "✅ Done! Check GitHub Actions tab, then run 'npm publish' manually or automate it."
