use std::path::Path;
use std::process::Command;

/// Pinned non-V8 PDFium release from bblanchon/pdfium-binaries (no PDF JavaScript engine).
const PDFIUM_TAG: &str = "chromium/8206";
const PDFIUM_TAG_FILE: &str = ".pdfium-tag";

fn sha256_file(path: &str, target_os: &str) -> Result<String, String> {
    let output = match target_os {
        "linux" => Command::new("sha256sum").arg(path).output(),
        "macos" => Command::new("shasum").args(["-a", "256", path]).output(),
        "windows" => Command::new("certutil")
            .args(["-hashfile", path, "SHA256"])
            .output(),
        other => return Err(format!("Unsupported OS for sha256: {other}")),
    }
    .map_err(|e| format!("Failed to run sha256 tool: {e}"))?;

    if !output.status.success() {
        return Err("sha256 tool exited with non-zero status".to_string());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let hash = if target_os == "windows" {
        stdout
            .lines()
            .find(|l| {
                let t = l.trim();
                t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit())
            })
            .map(|l| l.trim().to_ascii_lowercase())
    } else {
        stdout
            .split_whitespace()
            .next()
            .map(|s| s.to_ascii_lowercase())
    };

    hash.filter(|h| h.len() == 64)
        .ok_or_else(|| format!("Could not parse SHA-256 from output: {stdout}"))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RUBEDOPDF_SYSTEM_PDFIUM");
    println!("cargo:rerun-if-env-changed=RUBEDOPDF_PDFIUM_PATH");

    if std::env::var("RUBEDOPDF_SYSTEM_PDFIUM").as_deref() == Ok("1") {
        println!("cargo:warning=RUBEDOPDF_SYSTEM_PDFIUM=1 set; skipping PDFium download (expecting system libpdfium at runtime).");
        return;
    }

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    let (archive, archive_member, target_lib, expected_sha256) =
        match (target_os.as_str(), target_arch.as_str()) {
            ("linux", "x86_64") => (
                "pdfium-linux-x64.tgz",
                "lib/libpdfium.so",
                "libpdfium.so",
                "d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89",
            ),
            ("linux", "aarch64") => (
                "pdfium-linux-arm64.tgz",
                "lib/libpdfium.so",
                "libpdfium.so",
                "f45c3e58b3d1a478533ac19fd8a508e19c6bb847a98de6b320c0e51b14628971",
            ),
            ("macos", "x86_64") => (
                "pdfium-mac-x64.tgz",
                "lib/libpdfium.dylib",
                "libpdfium.dylib",
                "db2e919b147fb3135ee7a8c4ee6266facf0639c29c15f4b057b13d57a0101122",
            ),
            ("macos", "aarch64") => (
                "pdfium-mac-arm64.tgz",
                "lib/libpdfium.dylib",
                "libpdfium.dylib",
                "ff8b91a67548f723170700a4b6ca68d4facf40c12996b503f33b7a8b440fbc45",
            ),
            ("windows", "x86_64") => (
                "pdfium-win-x64.tgz",
                "bin/pdfium.dll",
                "pdfium.dll",
                "6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489",
            ),
            ("windows", "aarch64") => (
                "pdfium-win-arm64.tgz",
                "bin/pdfium.dll",
                "pdfium.dll",
                "3cc5480ae11832940b54d974b7f1030fb42503361ae8d9ffd235673d3c6cf93d",
            ),
            _ => {
                println!(
                    "cargo:warning=Unsupported PDFium auto-download target {target_os}/{target_arch}; provide the PDFium library manually."
                );
                return;
            }
        };

    let custom_pdfium = std::env::var("RUBEDOPDF_PDFIUM_PATH").ok().filter(|s| !s.is_empty());
    if let Some(ref custom_path) = custom_pdfium {
        assert!(
            Path::new(custom_path).is_file(),
            "RUBEDOPDF_PDFIUM_PATH does not point to an existing file: {custom_path}"
        );
        std::fs::copy(custom_path, target_lib)
            .unwrap_or_else(|e| panic!("Failed to copy {custom_path} to {target_lib}: {e}"));
        let _ = std::fs::write(PDFIUM_TAG_FILE, "custom");
        if let Ok(out_dir) = std::env::var("OUT_DIR") {
            if let Some(profile_dir) = Path::new(&out_dir).ancestors().nth(3) {
                let _ = std::fs::copy(target_lib, profile_dir.join(target_lib));
            }
        }
        return;
    }

    let tag_matches = std::fs::read_to_string(PDFIUM_TAG_FILE)
        .map(|s| s.trim() == PDFIUM_TAG)
        .unwrap_or(false);

    if !Path::new(target_lib).exists() || !tag_matches {
        println!("cargo:warning=Downloading PDFium {PDFIUM_TAG} ({archive})...");
        let download_url = format!(
            "https://github.com/bblanchon/pdfium-binaries/releases/download/{PDFIUM_TAG}/{archive}"
        );

        let curl_ok = Command::new("curl")
            .args(["-fsSL", &download_url, "-o", archive])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !curl_ok {
            let _ = std::fs::remove_file(archive);
            panic!("Failed to download {download_url}");
        }

        let actual_sha256 = sha256_file(archive, target_os.as_str()).unwrap_or_else(|e| {
            let _ = std::fs::remove_file(archive);
            panic!("Failed to verify SHA-256 of {archive}: {e}");
        });
        if actual_sha256 != expected_sha256 {
            let _ = std::fs::remove_file(archive);
            panic!(
                "SHA-256 mismatch for {archive}: expected {expected_sha256}, got {actual_sha256}"
            );
        }

        let tar_ok = Command::new("tar")
            .args(["-xzf", archive, archive_member])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let _ = std::fs::remove_file(archive);

        if !tar_ok {
            panic!("Failed to extract {archive_member} from {archive}");
        }

        std::fs::rename(archive_member, target_lib)
            .unwrap_or_else(|e| panic!("Failed to move {archive_member} to {target_lib}: {e}"));
        let _ = std::fs::write(PDFIUM_TAG_FILE, PDFIUM_TAG);
        if let Some(parent) = Path::new(archive_member).parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    }

    // Copy target_lib next to the compiled binary (target/{debug,release}/) so
    // `cargo run --release` and `./target/release/rubedopdf` find it via exe_dir.
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        if let Some(profile_dir) = Path::new(&out_dir).ancestors().nth(3) {
            let dest = profile_dir.join(target_lib);
            if !dest.exists() || !tag_matches {
                let _ = std::fs::copy(target_lib, &dest);
            }
        }
    }
}
