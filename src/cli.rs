use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// Download user-uploaded scores from MuseScore
#[derive(Debug, Parser)]
#[command(name = "musescore-dl", version)]
pub struct Cli {
    /// Suppress all progress output
    #[arg(long, short = 'q', global = true)]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Download a score given its URL
    Get {
        /// URL of the score page
        url: String,
        /// Output filename without extension (defaults to the score title)
        #[arg(long)]
        name: Option<String>,
        /// Output directory
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Search MuseScore for scores and pick one interactively
    Search {
        /// Search query
        query: String,
    },
}
