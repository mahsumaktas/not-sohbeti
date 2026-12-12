//! `cargo build --release && cargo run --example paketle` → `dagitim/Not Sohbeti.app`
use std::{fs, io, path::Path, process::Command};

const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Not Sohbeti</string>
<key>CFBundleIdentifier</key><string>app.not-sohbeti</string>
<key>CFBundleVersion</key><string>1.0.0</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleExecutable</key><string>not-sohbeti</string>
<key>CFBundleIconFile</key><string>simge</string>
<key>CFBundleDevelopmentRegion</key><string>tr</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>"#;

fn main() -> io::Result<()> {
    let kok = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = kok.join("dagitim/Not Sohbeti.app");
    let ic = app.join("Contents");
    fs::create_dir_all(ic.join("MacOS"))?;
    fs::create_dir_all(ic.join("Resources"))?;
    fs::write(ic.join("Info.plist"), PLIST)?;
    fs::copy(kok.join("simge.icns"), ic.join("Resources/simge.icns"))?;
    fs::copy(kok.join("target/release/not-sohbeti"), ic.join("MacOS/yeni"))?;
    fs::rename(ic.join("MacOS/yeni"), ic.join("MacOS/not-sohbeti"))?;
    let imza = Command::new("codesign").args(["--force", "--sign", "-"]).arg(app).status()?;
    if imza.success() { Ok(()) } else { Err(io::Error::other("imzalanamadı")) }
}
