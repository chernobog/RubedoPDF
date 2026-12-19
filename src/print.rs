use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintRangeMode {
    All,
    Current,
    Custom,
}

#[derive(Debug, Clone)]
pub struct PrintJob {
    pub path: PathBuf,
    pub printer: Option<String>,
    pub copies: u32,
    pub page_spec: Option<String>,
}

/// Lists available CUPS printer names on Unix via `lpstat -a`.
pub fn list_printers() -> Vec<String> {
    #[cfg(unix)]
    {
        if let Ok(out) = Command::new("lpstat").arg("-a").output() {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                return parse_printer_list(&stdout);
            }
        }
    }
    Vec::new()
}

pub fn parse_printer_list(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with(char::is_whitespace))
        .filter_map(|line| {
            let name = line.split_whitespace().next()?;
            if name.eq_ignore_ascii_case("lpstat:") {
                None
            } else {
                Some(name.to_string())
            }
        })
        .collect()
}

/// Validates a comma-separated list of 1-based pages or `A-B` ranges against `1..=max_page`.
pub fn validate_page_range(spec: &str, max_page: usize) -> Result<String, String> {
    if max_page == 0 {
        return Err("Document has no pages.".to_string());
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("Enter a page range (e.g. 1-5, 8).".to_string());
    }
    let mut parts = Vec::new();
    for raw in trimmed.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            return Err("Invalid empty range segment.".to_string());
        }
        if let Some((a_str, b_str)) = token.split_once('-') {
            let a_str = a_str.trim();
            let b_str = b_str.trim();
            if a_str.is_empty()
                || b_str.is_empty()
                || !a_str.bytes().all(|b| b.is_ascii_digit())
                || !b_str.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(format!("Invalid range '{}'.", token));
            }
            let a: usize = a_str.parse().map_err(|_| format!("Invalid page '{}'.", a_str))?;
            let b: usize = b_str.parse().map_err(|_| format!("Invalid page '{}'.", b_str))?;
            if a == 0 || b > max_page || a > b {
                return Err(format!("Range '{}' must be within 1-{}.", token, max_page));
            }
            parts.push(format!("{}-{}", a, b));
        } else {
            if !token.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("Invalid page '{}'.", token));
            }
            let p: usize = token.parse().map_err(|_| format!("Invalid page '{}'.", token))?;
            if p == 0 || p > max_page {
                return Err(format!("Page {} must be within 1-{}.", p, max_page));
            }
            parts.push(p.to_string());
        }
    }
    Ok(parts.join(","))
}

pub fn execute_print(job: PrintJob) -> Result<String, String> {
    #[cfg(unix)]
    {
        let mut cmd = Command::new("lp");
        if let Some(ref printer) = job.printer {
            cmd.arg("-d").arg(printer);
        }
        if job.copies > 1 {
            cmd.arg("-n").arg(job.copies.to_string());
        }
        if let Some(ref spec) = job.page_spec {
            cmd.arg("-P").arg(spec);
        }
        cmd.arg("--").arg(&job.path);
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to invoke 'lp': {}", e))?;
        if out.status.success() {
            return Ok("Sent document to printer".to_string());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Printing failed.".to_string()
        } else {
            err
        });
    }
    #[cfg(windows)]
    {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Process -FilePath $env:RUBEDOPDF_PRINT_PATH -Verb Print",
            ])
            .env("RUBEDOPDF_PRINT_PATH", &job.path)
            .output()
            .map_err(|e| format!("Failed to invoke print: {}", e))?;
        if out.status.success() {
            return Ok("Sent document to printer".to_string());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Printing failed.".to_string()
        } else {
            err
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_printer_list_extracts_names() {
        let sample = "\
Brother_HL_L2350DW accepting requests since Mon 01 Jan 2026 12:00:00 PM
Office_PDF accepting requests since Tue 02 Jan 2026 09:00:00 AM
";
        assert_eq!(
            parse_printer_list(sample),
            vec!["Brother_HL_L2350DW", "Office_PDF"]
        );
        assert!(parse_printer_list("lpstat: No destinations added.\n").is_empty());
    }

    #[test]
    fn validate_page_range_accepts_valid_and_rejects_invalid() {
        assert_eq!(
            validate_page_range(" 1 - 5 , 10 , 15-20 ", 25).unwrap(),
            "1-5,10,15-20"
        );
        assert!(validate_page_range("", 10).is_err());
        assert!(validate_page_range("0-5", 10).is_err());
        assert!(validate_page_range("5-3", 10).is_err());
        assert!(validate_page_range("1-12", 10).is_err());
        assert!(validate_page_range("abc", 10).is_err());
    }
}
