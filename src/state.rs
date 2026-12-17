use std::sync::Arc;

use serenity::prelude::TypeMapKey;

use crate::playback::Player;

pub struct AppState;

impl TypeMapKey for AppState {
    type Value = Arc<Player>;
}
