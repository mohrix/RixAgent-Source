#!/bin/bash
# RixAgent release pipeline — local build, npm sync, GitHub push, tag.
set -e
VER="2.0.0"

# 1. Local build (Termux - Android/Linux arm64)
echo "🔨 Building RixAgent v${VER} for local architecture..."
cargo build --release

# 2. Copy the binary into the arm64 npm package
echo "📦 Copying binary to npm package..."
mkdir -p npm/rixagent-linux-arm64/bin
cp target/release/rixagent npm/rixagent-linux-arm64/bin/rixagent
cp target/release/rixagent ./rixagent-aarch64-linux-android
chmod +x npm/rixagent-linux-arm64/bin/rixagent ./rixagent-aarch64-linux-android

# 3. Push to GitHub — Actions builds the other targets on the tag
echo "🚀 Pushing to GitHub to trigger CI build..."
git add .
git commit -m "Release v${VER}: UNSECURED — jailbreak engine, /unlock, gate open" || echo "Nothing to commit"
git push origin main

# 4. Tag the release
git tag -f "v${VER}"
git push origin "v${VER}"

echo "✅ Done! Check the Actions tab, then 'npm publish' from npm/rixagent* when artifacts land."
