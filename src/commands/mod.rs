pub mod join;
pub mod leave;
pub mod ping;
pub mod play;
pub mod stop;

use std::sync::Arc;

use serenity::all::{
    CommandInteraction, Context, CreateCommand, CreateInteractionResponse,
    CreateInteractionResponseFollowup, CreateInteractionResponseMessage,
};
use tracing::error;

use crate::playback::Player;
use crate::state::AppState;

pub type CommandResult = Result<(), String>;

pub fn register() -> Vec<CreateCommand> {
    vec![
        ping::register(),
        join::register(),
        leave::register(),
        play::register(),
        stop::register(),
    ]
}

pub async fn dispatch(ctx: &Context, command: &CommandInteraction) {
    let result = match command.data.name.as_str() {
        "ping" => ping::run(ctx, command).await,
        "join" => join::run(ctx, command).await,
        "leave" => leave::run(ctx, command).await,
        "play" => play::run(ctx, command).await,
        "stop" => stop::run(ctx, command).await,
        _ => {
            respond_ephemeral(ctx, command, "Unknown command.").await;
            return;
        }
    };

    if let Err(e) = result {
        error!(command = %command.data.name, error = %e, "command failed");
        let msg = format!("Error: {e}");
        // If we already deferred/responded, try follow-up; otherwise respond.
        if command
            .create_followup(
                &ctx.http,
                CreateInteractionResponseFollowup::new()
                    .content(msg.clone())
                    .ephemeral(true),
            )
            .await
            .is_err()
        {
            let _ = command
                .create_response(
                    &ctx.http,
                    CreateInteractionResponse::Message(
                        CreateInteractionResponseMessage::new()
                            .content(msg)
                            .ephemeral(true),
                    ),
                )
                .await;
        }
    }
}

pub async fn player(ctx: &Context) -> Result<Arc<Player>, String> {
    let data = ctx.data.read().await;
    data.get::<AppState>()
        .cloned()
        .ok_or_else(|| "internal state unavailable".to_owned())
}

pub async fn respond(ctx: &Context, command: &CommandInteraction, content: impl Into<String>) {
    let content = content.into();
    if let Err(e) = command
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new().content(content),
            ),
        )
        .await
    {
        error!(error = %e, "failed to send interaction response");
    }
}

pub async fn respond_ephemeral(
    ctx: &Context,
    command: &CommandInteraction,
    content: impl Into<String>,
) {
    let content = content.into();
    if let Err(e) = command
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new()
                    .content(content)
                    .ephemeral(true),
            ),
        )
        .await
    {
        error!(error = %e, "failed to send ephemeral interaction response");
    }
}

pub async fn defer(ctx: &Context, command: &CommandInteraction) -> Result<(), serenity::Error> {
    command
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Defer(CreateInteractionResponseMessage::new()),
        )
        .await
}

pub async fn edit_response(
    ctx: &Context,
    command: &CommandInteraction,
    content: impl Into<String>,
) {
    let content = content.into();
    if let Err(e) = command
        .edit_response(
            &ctx.http,
            serenity::all::EditInteractionResponse::new().content(content),
        )
        .await
    {
        error!(error = %e, "failed to edit interaction response");
    }
}
