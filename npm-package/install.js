const https = require('https');
const fs = require('fs');
const path = require('path');

const platform = process.platform;
const arch = process.arch;
// نستخدم v1.0.1 من GitHub لأن الملف التنفيذي متوفر هناك، بينما حزمة npm هي 1.0.0
const version = "v1.0.2"; 

let binaryName = "";

if (platform === 'android' || (platform === 'linux' && arch === 'arm64')) {
    binaryName = "rixagent-aarch64-linux-android";
} else if (platform === 'win32') {
    binaryName = "rixagent-x86_64-pc-windows-msvc.exe";
} else if (platform === 'darwin') {
    binaryName = arch === 'arm64' ? "rixagent-aarch64-apple-darwin" : "rixagent-x86_64-apple-darwin";
} else if (platform === 'linux') {
    binaryName = "rixagent-x86_64-unknown-linux-gnu";
}

const downloadUrl = `https://github.com/mohrix/RixAgent/releases/download/${version}/${binaryName}`;
const destDir = path.join(__dirname, 'vendor');
const destFile = path.join(destDir, platform === 'win32' ? 'rixagent.exe' : 'rixagent');

if (!fs.existsSync(destDir)) {
    fs.mkdirSync(destDir, { recursive: true });
}

console.log(`📥 Downloading RixAgent binary for ${platform}-${arch}...`);

const file = fs.createWriteStream(destFile);

https.get(downloadUrl, (response) => {
    if (response.statusCode === 302 || response.statusCode === 301) {
        https.get(response.headers.location, (res) => {
            res.pipe(file);
            file.on('finish', () => {
                file.close();
                fs.chmodSync(destFile, 0o755);
                console.log("✅ RixAgent installed successfully!");
            });
        });
    } else if (response.statusCode === 200) {
        response.pipe(file);
        file.on('finish', () => {
            file.close();
            fs.chmodSync(destFile, 0o755);
            console.log("✅ RixAgent installed successfully!");
            });
    } else {
        console.error(`❌ Download failed. Status: ${response.statusCode}`);
        file.close();
        fs.unlinkSync(destFile);
    }
}).on('error', (err) => {
    fs.unlinkSync(destFile);
    console.error(`❌ Error downloading binary: ${err.message}`);
});
