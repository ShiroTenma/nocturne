use serenity::all::{ChannelId, CommandInteraction, Context, GuildId};
use serenity::model::guild::Guild;

pub struct VoiceContext {
    pub guild_id: GuildId,
    pub user_channel_id: ChannelId,
    pub bot_channel_id: Option<ChannelId>,
}

pub fn require_guild(command: &CommandInteraction) -> Result<GuildId, String> {
    command
        .guild_id
        .ok_or_else(|| "This command can only be used in a server.".to_owned())
}

pub fn user_voice_channel(
    guild: &Guild,
    user_id: serenity::model::id::UserId,
) -> Option<ChannelId> {
    guild
        .voice_states
        .get(&user_id)
        .and_then(|vs| vs.channel_id)
}

pub fn bot_voice_channel(guild: &Guild, bot_id: serenity::model::id::UserId) -> Option<ChannelId> {
    guild.voice_states.get(&bot_id).and_then(|vs| vs.channel_id)
}

pub async fn voice_context(
    ctx: &Context,
    command: &CommandInteraction,
) -> Result<VoiceContext, String> {
    let guild_id = require_guild(command)?;
    let guild = guild_id
        .to_guild_cached(&ctx.cache)
        .ok_or_else(|| "Guild not available in cache. Try again.".to_owned())?
        .clone();

    let user_channel_id = user_voice_channel(&guild, command.user.id)
        .ok_or_else(|| "You must be in a voice channel to use this command.".to_owned())?;
    let bot_channel_id = bot_voice_channel(&guild, ctx.cache.current_user().id);

    Ok(VoiceContext {
        guild_id,
        user_channel_id,
        bot_channel_id,
    })
}

pub fn require_same_channel(vc: &VoiceContext) -> Result<(), String> {
    if let Some(bot_channel) = vc.bot_channel_id {
        if bot_channel != vc.user_channel_id {
            return Err("You must be in the same voice channel as the bot.".to_owned());
        }
    }
    Ok(())
}
