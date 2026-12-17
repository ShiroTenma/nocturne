use serenity::all::{
    CommandInteraction, CommandOptionType, Context, CreateCommand, CreateCommandOption,
    ResolvedValue,
};

use crate::commands::CommandResult;
use crate::playback::EnqueueOutcome;
use crate::source::TrackRequest;
use crate::voice;

pub fn register() -> CreateCommand {
    CreateCommand::new("play")
        .description("Play audio from a search query or supported URL")
        .add_option(
            CreateCommandOption::new(
                CommandOptionType::String,
                "query",
                "A search query or supported media URL",
            )
            .required(true)
            .max_length(500),
        )
}

pub async fn run(ctx: &Context, command: &CommandInteraction) -> CommandResult {
    let vc = voice::voice_context(ctx, command).await?;

    let query = extract_query(command)?;
    // Defer early because resolving can take time.
    super::defer(ctx, command)
        .await
        .map_err(|e| format!("Failed to defer interaction: {e}"))?;

    let manager = songbird::get(ctx)
        .await
        .ok_or_else(|| "Songbird voice manager is not initialized.".to_owned())?;

    // Join if not connected; otherwise enforce same-channel rule.
    if let Some(bot_channel) = vc.bot_channel_id {
        if bot_channel != vc.user_channel_id {
            super::edit_response(
                ctx,
                command,
                "You must be in the same voice channel as the bot.",
            )
            .await;
            return Ok(());
        }
    } else {
        let handler = manager
            .join(vc.guild_id, vc.user_channel_id)
            .await
            .map_err(|e| format!("Failed to join voice channel: {e}"))?;
        let mut call = handler.lock().await;
        if call.is_deaf() {
            let _ = call.deafen(false).await;
        }
    }

    let player = super::player(ctx).await?;
    let request = TrackRequest {
        query: query.clone(),
        requested_by: command.user.name.clone(),
    };

    match player.enqueue_and_play(vc.guild_id, request).await {
        Ok(EnqueueOutcome::Started) => {
            let snap = player.playback.snapshot(vc.guild_id).await;
            let title = snap
                .now_playing
                .map(|n| n.title)
                .unwrap_or_else(|| "track".to_owned());
            super::edit_response(
                ctx,
                command,
                format!("Now playing: **{}**", sanitize(&title)),
            )
            .await;
        }
        Ok(EnqueueOutcome::Queued(position)) => {
            super::edit_response(
                ctx,
                command,
                format!(
                    "Queued (position {}): {}",
                    position,
                    sanitize(&truncate(&query, 120))
                ),
            )
            .await;
        }
        Ok(EnqueueOutcome::Cancelled) => {
            super::edit_response(ctx, command, "Playback was cancelled.").await;
        }
        Err(e) => {
            super::edit_response(ctx, command, format!("Could not play track: {e}")).await;
        }
    }

    Ok(())
}

fn extract_query(command: &CommandInteraction) -> Result<String, String> {
    let options = command.data.options();
    for opt in &options {
        if opt.name == "query" {
            if let ResolvedValue::String(value) = &opt.value {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return Err("Query cannot be empty.".to_owned());
                }
                return Ok(trimmed.to_owned());
            }
        }
    }
    Err("Missing required `query` option.".to_owned())
}

fn sanitize(input: &str) -> String {
    input.replace('@', "@\u{200B}").replace('`', "'")
}

fn truncate(input: &str, max: usize) -> String {
    if input.chars().count() <= max {
        return input.to_owned();
    }
    let mut out: String = input.chars().take(max).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_neutralizes_mentions_and_code_ticks() {
        assert_eq!(sanitize("hi @everyone `x`"), "hi @\u{200B}everyone 'x'");
    }

    #[test]
    fn truncate_limits_length() {
        assert_eq!(truncate("hello world", 5), "hello...");
    }
}
