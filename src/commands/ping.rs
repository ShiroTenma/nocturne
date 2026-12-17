use serenity::all::{CommandInteraction, Context, CreateCommand};

use super::CommandResult;

pub fn register() -> CreateCommand {
    CreateCommand::new("ping").description("Check if Nocturne is responsive")
}

pub async fn run(ctx: &Context, command: &CommandInteraction) -> CommandResult {
    super::respond(ctx, command, "Pong!").await;
    Ok(())
}
