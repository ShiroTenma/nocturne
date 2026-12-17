use serenity::all::{CommandInteraction, Context, CreateCommand};

use crate::commands::CommandResult;
use crate::voice;

pub fn register() -> CreateCommand {
    CreateCommand::new("stop").description("Stop playback and clear the queue")
}

pub async fn run(ctx: &Context, command: &CommandInteraction) -> CommandResult {
    let vc = voice::voice_context(ctx, command).await?;
    voice::require_same_channel(&vc)?;

    let player = super::player(ctx).await?;
    let cleared = player
        .stop_and_clear(vc.guild_id)
        .await
        .map_err(|e| e.to_string())?;

    let msg = if cleared.was_playing || cleared.cleared_queue > 0 {
        format!(
            "Stopped playback and cleared {} pending track(s).",
            cleared.cleared_queue
        )
    } else {
        "Nothing was playing.".to_owned()
    };

    super::respond(ctx, command, msg).await;
    Ok(())
}
