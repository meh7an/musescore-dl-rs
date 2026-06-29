# musescore-dl

A CLI tool to download user-uploaded scores from MuseScore as PDF or MP3.

> **Fair use notice:** This tool is intended only for scores you are legally
> entitled to access — personal backups, public domain works, or content you
> own. Do not use it to infringe on the rights of composers or publishers.

---

## Installation

### Download a pre-built binary

Download the latest binary for your platform from the
[Releases](../../releases) page and place it somewhere on your `$PATH`.

### Build from source

Requires Rust stable (1.75+).

```bash
cargo install --path .
```

---

## Usage

### Download a score by URL

```
musescore-dl get <URL> [--name <filename>] [--dir <directory>]
```

```bash
# Interactive: prompts for format (PDF / MP3)
musescore-dl get https://musescore.com/user/12345/scores/67890

# Save as a specific name in a specific directory
musescore-dl get https://musescore.com/user/12345/scores/67890 \
    --name "fur-elise" \
    --dir ~/Music
```

### Search for a score interactively

```
musescore-dl search <query>
```

```bash
musescore-dl search "beethoven fur elise"
```

You will be prompted to:
1. Pick a score from the results
2. Choose an output directory
3. Enter a filename (defaults to the score title)
4. Select format(s): PDF and/or MP3

### Global flags

| Flag | Short | Description |
|------|-------|-------------|
| `--quiet` | `-q` | Suppress all progress output |
| `--help` | | Show help for any command |
| `--version` | | Show version |

---

## Known limitations

- **Official scores** (MuseScore's own arrangements) cannot be downloaded.
- Search results are not paginated — only the first page is returned.
- Some scores may not have an MP3 render available; the tool will report
  this as an error rather than silently skipping.

---

## Credits

Rust port of the original Python
[musescore-dl](https://github.com/XX-05/musescore-dl) project.
