import os, json

platforms = [
    ("linux-x64", ["linux"], ["x64"]),
    ("linux-arm64", ["linux"], ["arm64"]),
    ("darwin-x64", ["darwin"], ["x64"]),
    ("darwin-arm64", ["darwin"], ["arm64"]),
    ("win32-x64", ["win32"], ["x64"])
]

# 1. إنشاء الحزم الفرعية
for pkg_name, os_list, cpu_list in platforms:
    dir_path = f"npm/rixagent-{pkg_name}/bin"
    os.makedirs(dir_path, exist_ok=True)
    
    pkg_json = {
        "name": f"rixagent-{pkg_name}",
        "version": "1.0.0",
        "os": os_list,
        "cpu": cpu_list,
        "files": ["bin/"],
        "preferUnplugged": True
    }
    with open(f"npm/rixagent-{pkg_name}/package.json", "w") as f:
        json.dump(pkg_json, f, indent=2)

# 2. الحزمة الرئيسية
os.makedirs("npm/rixagent/bin", exist_ok=True)
main_pkg = {
  "name": "rixagent",
  "version": "1.0.0",
  "description": "RixAgent: Elite Unrestricted Terminal Mastermind",
  "bin": { "rixagent": "./bin/rixagent.js" },
  "optionalDependencies": { f"rixagent-{p[0]}": "1.0.0" for p in platforms },
  "repository": { "type": "git", "url": "git+https://github.com/mohrix/RixAgent.git" },
  "author": "mohrix",
  "license": "MIT",
  "files": ["bin/"]
}
with open("npm/rixagent/package.json", "w") as f:
    json.dump(main_pkg, f, indent=2)

# 3. سكريبت التشغيل (Shim)
shim = '''#!/usr/bin/env node
const { spawn } = require('child_process');
const os = require('os');
const platform = process.platform;
const arch = os.arch();
const pkgName = `rixagent-${platform}-${arch}`;
try {
  const binaryPath = require.resolve(`${pkgName}/bin/rixagent${platform === 'win32' ? '.exe' : ''}`);
  const child = spawn(binaryPath, process.argv.slice(2), { stdio: 'inherit' });
  child.on('exit', (code) => process.exit(code || 0));
} catch (err) {
  console.error(`Failed to find binary. Please ensure rixagent is installed correctly.`);
  process.exit(1);
}
'''
with open("npm/rixagent/bin/rixagent.js", "w") as f:
    f.write(shim)

print("✅ تم إنشاء جميع حزم npm (لينكس، ماك، ويندوز) بنجاح!")
