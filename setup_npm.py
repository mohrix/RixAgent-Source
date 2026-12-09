import os
import json

os.makedirs('npm/rixagent/bin', exist_ok=True)
os.makedirs('npm/rixagent-linux-x64/bin', exist_ok=True)

# 1. الحزمة الرئيسية
package_json = {
  "name": "rixagent",
  "version": "1.0.0",
  "description": "RixAgent: Elite Unrestricted Terminal Mastermind",
  "bin": { "rixagent": "./bin/rixagent.js" },
  "optionalDependencies": {
    "rixagent-linux-x64": "1.0.0",
    "rixagent-linux-arm64": "1.0.0",
    "rixagent-darwin-x64": "1.0.0",
    "rixagent-darwin-arm64": "1.0.0",
    "rixagent-win32-x64": "1.0.0"
  },
  "repository": { "type": "git", "url": "git+https://github.com/mohrix/RixAgent.git" },
  "author": "mohrix",
  "license": "MIT",
  "files": ["bin/"]
}

with open('npm/rixagent/package.json', 'w') as f:
    json.dump(package_json, f, indent=2)

# 2. سكريبت التشغيل (Shim)
shim_js = '''#!/usr/bin/env node
const { spawn } = require('child_process');
const os = require('os');
const path = require('path');

const platform = process.platform;
const arch = os.arch();
const pkgMap = {
  'linux-x64': 'rixagent-linux-x64',
  'linux-arm64': 'rixagent-linux-arm64',
  'darwin-x64': 'rixagent-darwin-x64',
  'darwin-arm64': 'rixagent-darwin-arm64',
  'win32-x64': 'rixagent-win32-x64',
};
const key = `${platform}-${arch}`;
const pkgName = pkgMap[key];
if (!pkgName) {
  console.error(`Unsupported platform: ${key}`);
  process.exit(1);
}
try {
  const binaryPath = require.resolve(`${pkgName}/bin/rixagent${platform === 'win32' ? '.exe' : ''}`);
  const child = spawn(binaryPath, process.argv.slice(2), { stdio: 'inherit' });
  child.on('exit', (code) => process.exit(code || 0));
} catch (err) {
  console.error(`Failed to find binary for ${pkgName}. Is it installed?`);
  process.exit(1);
}
'''
with open('npm/rixagent/bin/rixagent.js', 'w') as f:
    f.write(shim_js)

# 3. حزمة لينكس (كمثال - لأنك تبني على أندرويد حالياً)
linux_pkg = {
  "name": "rixagent-linux-x64",
  "version": "1.0.0",
  "os": ["linux"],
  "cpu": ["x64"],
  "files": ["bin/"],
  "preferUnplugged": True
}
with open('npm/rixagent-linux-x64/package.json', 'w') as f:
    json.dump(linux_pkg, f, indent=2)

print("✅ تم إنشاء هيكل npm بنجاح!")
