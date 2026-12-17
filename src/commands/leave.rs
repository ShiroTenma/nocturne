use serenity::all::{CommandInteraction, Context, CreateCommand};

use crate::commands::CommandResult;
use crate::voice;

pub fn register() -> CreateCommand {
    CreateCommand::new("leave").description("Disconnect from the voice channel")
}

pub async fn run(ctx: &Context, command: &CommandInteraction) -> CommandResult {
    let vc = voice::voice_context(ctx, command).await?;
    voice::require_same_channel(&vc)?;

    let guild_id = vc.guild_id;
    let manager = songbird::get(ctx)
        .await
        .ok_or_else(|| "Songbird voice manager is not initialized.".to_owned())?;

    if manager.get(guild_id).is_none() {
        super::respond_ephemeral(ctx, command, "I'm not connected to a voice channel.").await;
        return Ok(());
    }

    // Clear playback state before leaving.
    let player = super::player(ctx).await?;
    let _ = player.stop_and_clear(guild_id).await;

    manager
        .remove(guild_id)
        .await
        .map_err(|e| format!("Failed to leave voice channel: {e}"))?;

    super::respond(ctx, command, "Disconnected.").await;
    Ok(())
}
