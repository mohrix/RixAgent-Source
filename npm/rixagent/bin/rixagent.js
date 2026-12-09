#!/usr/bin/env node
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
