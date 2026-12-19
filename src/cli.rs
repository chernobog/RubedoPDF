#![allow(dead_code)]
use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "rubedopdf",
    author = "Chernobog",
    version = "0.2.0",
    about = "A fast, lightweight tabbed PDF viewer in pure Rust."
)]
pub struct CliArgs {
    /// PDF files to open. Supports suffix '#page' (e.g. file.pdf#5)
    #[arg(name = "FILES")]
    pub files: Vec<String>,

    /// Search for text in the opened document
    #[arg(long = "search", value_name = "text")]
    pub search_text: Option<String>,

    /// Open files as tabs in a unique window (IPC mode)
    #[arg(long = "unique")]
    pub unique: bool,

    /// Open files as tabs in a named instance
    #[arg(long = "instance", value_name = "name")]
    pub instance: Option<String>,

    /// Open files as tabs after choosing an instance name
    #[arg(long = "choose-instance")]
    pub choose_instance: bool,

    /// Suppress warning messages when opening files
    #[arg(long = "quiet")]
    pub quiet: bool,
}

#[derive(Debug, Clone)]
pub struct TargetFile {
    pub path: PathBuf,
    pub page: Option<usize>,
}

impl CliArgs {
    /// Parses CLI paths and extracts potential page suffix identifiers (e.g., path.pdf#3)
    pub fn parse_target_files(&self) -> Vec<TargetFile> {
        self.files
            .iter()
            .map(|arg| {
                if let Some(pos) = arg.rfind('#') {
                    let (path_part, page_part) = arg.split_at(pos);
                    let page_str = &page_part[1..];
                    if let Ok(page_num) = page_str.parse::<usize>() {
                        return TargetFile {
                            path: PathBuf::from(path_part),
                            page: Some(page_num),
                        };
                    }
                }
                TargetFile {
                    path: PathBuf::from(arg),
                    page: None,
                }
            })
            .collect()
    }
}
