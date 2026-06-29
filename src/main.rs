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

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();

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
    eprintln!("Fetching score info...");

    let html = client
        .get(url)
        .send()
        .await
        .context("failed to fetch score page")?
        .text()
        .await
        .context("failed to read score page body")?;

    let score = scraper::extract_single_score(&html)?;
    let auth = auth::get_auth_headers(score.user.id, score.id, client).await?;

    let filename = name
        .map(str::to_owned)
        .unwrap_or_else(|| score.clean_title());

    std::fs::create_dir_all(dir)
        .with_context(|| format!("failed to create output directory '{}'", dir.display()))?;

    download_score(client, &score, &auth, &filename, dir).await
}

async fn run_search(client: &reqwest::Client, query: &str) -> Result<()> {
    eprintln!("Searching for '{query}'...");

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

    // Build display labels once; reuse for selection and lookup.
    let display_names: Vec<String> = choices
        .iter()
        .map(|s| format!("{} (id: {})", s.clean_title(), s.id))
        .collect();

    let selected = inquire::Select::new("Search results:", display_names.clone())
        .prompt()
        .context("score selection cancelled")?;

    let score = choices
        .iter()
        .zip(display_names.iter())
        .find(|(_, label)| *label == &selected)
        .map(|(s, _)| s)
        .expect("invariant: selected label must match a choice");

    let auth = auth::get_auth_headers(score.user.id, score.id, client).await?;

    let out_dir_str = inquire::Text::new("Write directory:")
        .with_default(".")
        .prompt()
        .context("directory prompt cancelled")?;
    let dir = PathBuf::from(&out_dir_str);

    let default_name = score.clean_title();
    let filename = inquire::Text::new("Name (no extension):")
        .with_default(&default_name)
        .prompt()
        .context("filename prompt cancelled")?;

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
    eprintln!(
        "Downloading '{}' from {}",
        score.clean_title(),
        score.url
    );

    let formats = inquire::MultiSelect::new("Select format(s):", vec!["pdf", "mp3"])
        .prompt()
        .context("format selection cancelled")?;

    if formats.contains(&"pdf") {
        let page_urls =
            download::fetch_all_page_urls(client, score.id, score.pages_count, auth).await?;
        let total = page_urls.len();
        let mut png_pages = Vec::with_capacity(total);

        for (i, svg_url) in page_urls.iter().enumerate() {
            eprintln!("Fetching page {}/{total}", i + 1);
            let svg_bytes = download::download_bytes(client, svg_url).await?;
            png_pages.push(pdf::svg_to_png(&svg_bytes)?);
        }

        let out_path = dir.join(format!("{filename}.pdf"));
        pdf::assemble_pdf(&png_pages, &score.clean_title(), &out_path)?;
        eprintln!("Saved '{}'", out_path.display());
    }

    if formats.contains(&"mp3") {
        let mp3_url = download::get_mp3_url(client, score.id, auth).await?;
        let mp3_bytes = download::download_bytes(client, &mp3_url).await?;
        let out_path = dir.join(format!("{filename}.mp3"));
        std::fs::write(&out_path, mp3_bytes)
            .with_context(|| format!("failed to write mp3 to '{}'", out_path.display()))?;
        eprintln!("Saved '{}'", out_path.display());
    }

    Ok(())
}
