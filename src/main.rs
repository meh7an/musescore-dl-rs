mod auth;
mod cli;
mod download;
mod pdf;
mod scraper;
mod types;

use anyhow::{Context, Result};
use clap::Parser;
use cli::{Cli, Commands};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static QUIET: AtomicBool = AtomicBool::new(false);

/// Prints to stderr unless --quiet is active.
macro_rules! log {
    ($($arg:tt)*) => {
        if !QUIET.load(Ordering::Relaxed) {
            eprintln!($($arg)*);
        }
    };
}

#[tokio::main]
async fn main() {
    match run().await {
        Ok(()) => {}
        // Esc or Ctrl-C on any prompt: exit cleanly with no output.
        Err(e) if is_user_cancel(&e) => {}
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }
}

/// Returns true when the error is an inquire cancellation (Esc or Ctrl-C).
/// Inquire errors must NOT be wrapped with .context() — they must be the
/// outermost error so downcast_ref finds them here.
fn is_user_cancel(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<inquire::InquireError>(),
        Some(
            inquire::InquireError::OperationInterrupted
                | inquire::InquireError::OperationCanceled
        )
    )
}

async fn run() -> Result<()> {
    let cli = Cli::parse();

    QUIET.store(cli.quiet, Ordering::Relaxed);

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; musescore-dl)")
        .build()
        .context("failed to build HTTP client")?;

    match cli.command {
        Commands::Get { url, name, dir } => run_get(&client, &url, name.as_deref(), &dir).await,
        Commands::Search { query } => run_search(&client, &query).await,
    }
}

async fn run_get(
    client: &reqwest::Client,
    url: &str,
    name: Option<&str>,
    dir: &Path,
) -> Result<()> {
    log!("Fetching score info...");

    let html = client
        .get(url)
        .send()
        .await
        .context("failed to fetch score page")?
        .text()
        .await
        .context("failed to read score page body")?;

    let score = scraper::extract_single_score(&html)
        .with_context(|| format!("could not parse score from '{url}'"))?;

    let auth = auth::get_auth_headers(score.user.id, score.id, client).await?;

    let filename = name
        .map(str::to_owned)
        .unwrap_or_else(|| score.clean_title());

    std::fs::create_dir_all(dir)
        .with_context(|| format!("failed to create output directory '{}'", dir.display()))?;

    download_score(client, &score, &auth, &filename, dir).await
}

async fn run_search(client: &reqwest::Client, query: &str) -> Result<()> {
    log!("Searching for '{query}'...");

    let html = client
        .get("https://musescore.com/sheetmusic")
        .query(&[("text", query)])
        .send()
        .await
        .context("failed to fetch search results")?
        .text()
        .await
        .context("failed to read search results body")?;

    let all_scores = scraper::extract_scores(&html)?;
    let choices: Vec<_> = all_scores.into_iter().filter(|s| !s.is_official).collect();

    if choices.is_empty() {
        eprintln!("No downloadable results found for '{query}'");
        return Ok(());
    }

    let display_names: Vec<String> = choices
        .iter()
        .map(|s| format!("{} (id: {})", s.clean_title(), s.id))
        .collect();

    // No .context() on inquire calls — InquireError must stay as the outermost
    // error so is_user_cancel() can downcast it.
    let selected = inquire::Select::new("Search results:", display_names.clone()).prompt()?;

    let score = choices
        .iter()
        .zip(display_names.iter())
        .find(|(_, label)| *label == &selected)
        .map(|(s, _)| s)
        .expect("invariant: selected label must match a choice");

    let auth = auth::get_auth_headers(score.user.id, score.id, client).await?;

    let out_dir_str = inquire::Text::new("Write directory:").with_default(".").prompt()?;
    let dir = PathBuf::from(&out_dir_str);

    let default_name = score.clean_title();
    let filename = inquire::Text::new("Name (no extension):")
        .with_default(&default_name)
        .prompt()?;

    std::fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create directory '{out_dir_str}'"))?;

    download_score(client, score, &auth, &filename, &dir).await
}

/// Prompts for format(s), then downloads PDF and/or MP3 as requested.
async fn download_score(
    client: &reqwest::Client,
    score: &types::Score,
    auth: &auth::AuthHeaders,
    filename: &str,
    dir: &Path,
) -> Result<()> {
    log!("Downloading '{}' from {}", score.clean_title(), score.url);

    // No .context() — see is_user_cancel.
    let formats = inquire::MultiSelect::new("Select format(s):", vec!["pdf", "mp3"]).prompt()?;

    if formats.contains(&"pdf") {
        let page_urls =
            download::fetch_all_page_urls(client, score.id, score.pages_count, auth).await?;
        let total = page_urls.len();
        let mut png_pages = Vec::with_capacity(total);

        for (i, svg_url) in page_urls.iter().enumerate() {
            log!("Fetching page {}/{total}", i + 1);
            let svg_bytes = download::download_bytes(client, svg_url).await?;
            png_pages.push(pdf::svg_to_png(&svg_bytes)?);
        }

        let out_path = dir.join(format!("{filename}.pdf"));
        pdf::assemble_pdf(&png_pages, &score.clean_title(), &out_path)?;
        log!("Saved '{}'", out_path.display());
    }

    if formats.contains(&"mp3") {
        let mp3_url = download::get_mp3_url(client, score.id, auth).await?;
        let mp3_bytes = download::download_bytes(client, &mp3_url).await?;
        let out_path = dir.join(format!("{filename}.mp3"));
        std::fs::write(&out_path, mp3_bytes)
            .with_context(|| format!("failed to write MP3 to '{}'", out_path.display()))?;
        log!("Saved '{}'", out_path.display());
    }

    Ok(())
}
