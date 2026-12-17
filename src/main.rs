mod commands;
mod config;
mod playback;
mod source;
mod state;
mod voice;

use std::sync::Arc;

use serenity::all::{Client, Context, EventHandler, GatewayIntents, Interaction, Ready};
use songbird::SerenityInit;
use tracing::{error, info};

use crate::config::Config;
use crate::playback::{PlaybackManager, Player};
use crate::source::ytdlp::YtDlpResolver;
use crate::state::AppState;

struct Handler;

#[serenity::async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        info!(user = %ready.user.name, "connected to Discord");

        let commands = commands::register();
        match serenity::all::Command::set_global_commands(&ctx.http, commands).await {
            Ok(registered) => {
                info!(count = registered.len(), "registered global slash commands");
            }
            Err(e) => {
                error!(error = %e, "failed to register global slash commands");
            }
        }
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        if let Interaction::Command(command) = interaction {
            commands::dispatch(&ctx, &command).await;
        }
    }
}

#[tokio::main]
async fn main() {
    init_tracing();

    if let Err(e) = run().await {
        error!(error = %e, "fatal error");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let config = Config::from_env()?;

    let http_client = reqwest::Client::builder()
        .user_agent("nocturne/0.1")
        .build()?;

    let resolver = Arc::new(YtDlpResolver::new(config.ytdlp_path.clone(), http_client));
    let playback = Arc::new(PlaybackManager::new());

    let intents = GatewayIntents::GUILDS | GatewayIntents::GUILD_VOICE_STATES;

    let mut client = Client::builder(&config.discord_token, intents)
        .event_handler(Handler)
        .register_songbird()
        .await?;

    let songbird = {
        let data = client.data.read().await;
        data.get::<songbird::SongbirdKey>()
            .cloned()
            .ok_or("Songbird voice manager was not registered")?
    };

    let player = Arc::new(Player::new(playback, resolver, songbird));
    {
        let mut data = client.data.write().await;
        data.insert::<AppState>(player);
    }

    let shard_manager = client.shard_manager.clone();
    tokio::spawn(async move {
        if let Err(e) = tokio::signal::ctrl_c().await {
            error!(error = %e, "failed to listen for ctrl-c");
            return;
        }
        info!("shutdown signal received");
        shard_manager.shutdown_all().await;
    });

    info!("starting Nocturne");
    client.start().await?;
    Ok(())
}

fn init_tracing() {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}
