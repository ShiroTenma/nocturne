use serenity::all::{CommandInteraction, Context, CreateCommand};

use crate::commands::CommandResult;
use crate::voice;

pub fn register() -> CreateCommand {
    CreateCommand::new("join").description("Join your current voice channel")
}

pub async fn run(ctx: &Context, command: &CommandInteraction) -> CommandResult {
    let vc = voice::voice_context(ctx, command).await?;

    let manager = songbird::get(ctx)
        .await
        .ok_or_else(|| "Songbird voice manager is not initialized.".to_owned())?;

    // If already connected to a different channel, require the user to be in that channel.
    if let Some(bot_channel) = vc.bot_channel_id {
        if bot_channel != vc.user_channel_id {
            return Err("You must be in the same voice channel as the bot.".to_owned());
        }
        super::respond(
            ctx,
            command,
            format!("Already connected to <#{}>.", bot_channel),
        )
        .await;
        return Ok(());
    }

    let handler = manager.join(vc.guild_id, vc.user_channel_id).await;
    match handler {
        Ok(call_lock) => {
            // Ensure we are not deafened/muted unexpectedly; keep defaults.
            let mut call = call_lock.lock().await;
            if call.is_deaf() {
                let _ = call.deafen(false).await;
            }
            drop(call);
            super::respond(ctx, command, format!("Joined <#{}>.", vc.user_channel_id)).await;
            Ok(())
        }
        Err(e) => Err(format!("Failed to join voice channel: {e}")),
    }
}
