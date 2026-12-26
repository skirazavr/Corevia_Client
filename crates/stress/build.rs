//! Build script for `corevia-stress`: embeds the Corevia application icon and Windows metadata
//! into `corevia-stress.exe` so Explorer and the taskbar show the Corevia fox emblem.

use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let ico_path = manifest_dir.join("../gui/assets/icons/app.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    #[cfg(target_os = "windows")]
    {
        if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set("ProductName", "Corevia Stress Lab");
            res.set("FileDescription", "Corevia CRM Load & Network Chaos Studio");
            res.set("CompanyName", "Skirazavr");
            if ico_path.is_file() {
                res.set_icon(&ico_path.to_string_lossy());
            }
            if let Err(err) = res.compile() {
                println!("cargo:warning=Failed to embed Windows icon in corevia-stress: {err}");
            }
        }
    }
}
