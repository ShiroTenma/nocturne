# Nocturne

Nocturne is a lightweight, self-hosted Discord music bot written in Rust.

N-R1 implements the core playback foundation:

- `/join` — join the requesting user's voice channel
- `/leave` — disconnect from the current voice channel
- `/play <query>` — resolve and stream audio from a supported URL or search query
- `/stop` — stop playback and clear pending tracks
- `/ping` — basic responsiveness check

Audio is streamed incrementally through Songbird. No audio files are downloaded or stored permanently.

## Requirements

- Rust stable toolchain (`rustup default stable`)
- A Discord bot token
- `yt-dlp` available on `PATH` (or set `YTDLP_PATH`)
- `ffmpeg` available on `PATH` (recommended; required by many media/source setups)
- A C toolchain for native audio dependencies used by Songbird (`audiopus_sys`)
  - Windows: Visual Studio Build Tools (MSVC) and CMake
  - Linux: a C compiler, CMake, and usual build tools

### Windows build note

Songbird depends on `audiopus_sys`, which builds Opus via CMake. With newer CMake releases, the bundled Opus build may require:

```powershell
$env:CMAKE_POLICY_VERSION_MINIMUM = "3.5"
cargo build
```

If CMake is installed but not on `PATH`, add it for the build session, for example:

```powershell
$env:Path = "C:\Program Files\CMake\bin;" + $env:Path
```

## Discord setup

1. Create an application and bot in the Discord Developer Portal.
2. Copy the bot token.
3. Enable only the intents Nocturne needs:
   - **Guilds**
   - **Guild Voice States**
   No privileged message-content intent is required.
4. Invite the bot to your server with an OAuth2 URL that includes:
   - Scopes: `bot`, `applications.commands`
   - Bot permissions: `View Channels`, `Connect`, `Speak`, `Send Messages` (for interaction responses in channels where applicable)

Nocturne registers global slash commands on startup. Global command propagation can take some time after the first run.

## Environment variables

| Variable | Required | Description |
| --- | --- | --- |
| `DISCORD_TOKEN` | Yes | Discord bot token. |
| `YTDLP_PATH` | No | Path to the `yt-dlp` executable. Defaults to `yt-dlp`. |
| `RUST_LOG` | No | Tracing filter (for example `info`, `debug`, `nocturne=debug`). |

Example (PowerShell):

```powershell
$env:DISCORD_TOKEN = "your-token-here"
$env:RUST_LOG = "info"
cargo run
```

Example (bash):

```bash
export DISCORD_TOKEN="your-token-here"
export RUST_LOG=info
cargo run
```

## Local run

```powershell
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run
```

## Usage

1. Join a voice channel in your Discord server.
2. Run `/join` (or `/play` will attempt to join your current channel).
3. Run `/play query:<search text or supported URL>`.
4. Run `/stop` to stop playback and clear pending tracks.
5. Run `/leave` to disconnect the bot.

Users must be in a voice channel to control playback. If the bot is already connected, the user must be in the same voice channel.

## Source resolution and safety

- Only `http://` and `https://` URLs are accepted as direct URL inputs.
- Local file paths and obvious local/private network targets are rejected.
- Search queries are passed to `yt-dlp` as `ytsearch1:<query>` (no shell interpolation).
- Stream URLs are resolved at playback start to reduce stale/expired URL issues.
- The bot token is read from environment variables and is not stored in source.

## Project layout

```text
src/
  main.rs              # startup, Discord client, command registration
  config.rs            # environment configuration
  commands/            # slash command handlers
  voice/               # voice-channel checks and guild voice context
  playback/            # per-guild queue/state and playback orchestration
  source/              # source validation and yt-dlp resolution
```

## Known limitations (N-R1)

- No persistent playlists, lyrics, filters, dashboard, or Components V2 UI.
- No Audius integration yet.
- Queue is in-memory per guild and is lost on restart.
- Global slash command registration may take time to appear in Discord.
- Stream compatibility depends on the resolved source and the runtime decoder/tooling available.
- The resolver performs basic URL/host validation; it is not a full SSRF defense against DNS rebinding.

## License

MIT (project scaffold default).
