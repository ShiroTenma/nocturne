pub mod state;

use std::sync::Arc;

use serenity::model::id::GuildId;
use songbird::input::Input;
use songbird::tracks::TrackHandle;
use songbird::{Event, EventContext, EventHandler as VoiceEventHandler, TrackEvent};
use tracing::{error, info, warn};

use crate::source::ytdlp::YtDlpResolver;
use crate::source::{ResolvedTrack, SourceError, TrackRequest, validate_query};

pub use state::{ClearedState, NowPlaying, PlaybackManager, QueuePosition};

#[derive(Clone)]
pub struct Player {
    pub playback: Arc<PlaybackManager>,
    pub resolver: Arc<YtDlpResolver>,
    pub songbird: Arc<songbird::Songbird>,
}

impl Player {
    pub fn new(
        playback: Arc<PlaybackManager>,
        resolver: Arc<YtDlpResolver>,
        songbird: Arc<songbird::Songbird>,
    ) -> Self {
        Self {
            playback,
            resolver,
            songbird,
        }
    }

    pub async fn enqueue_and_play(
        &self,
        guild_id: GuildId,
        request: TrackRequest,
    ) -> Result<EnqueueOutcome, PlayError> {
        let position = self.playback.enqueue(guild_id, request.clone()).await;
        match position {
            QueuePosition::StartNow => {
                let resolved = match self.resolve_request(&request).await {
                    Ok(r) => r,
                    Err(e) => {
                        self.playback.mark_idle(guild_id).await;
                        // If anything was queued meanwhile (unlikely), try to continue.
                        self.advance_if_possible(guild_id).await;
                        return Err(e);
                    }
                };

                match self
                    .start_resolved(guild_id, request.requested_by, resolved)
                    .await
                {
                    Ok(()) => Ok(EnqueueOutcome::Started),
                    Err(PlayError::Cancelled) => {
                        // Stop/clear happened while resolving; do not treat as user-facing failure.
                        Ok(EnqueueOutcome::Cancelled)
                    }
                    Err(e) => {
                        self.playback.mark_idle(guild_id).await;
                        self.advance_if_possible(guild_id).await;
                        Err(e)
                    }
                }
            }
            QueuePosition::Queued(n) => Ok(EnqueueOutcome::Queued(n)),
        }
    }

    pub async fn stop_and_clear(&self, guild_id: GuildId) -> Result<ClearedState, PlayError> {
        let cleared = self.playback.clear(guild_id).await;
        if let Some(call) = self.songbird.get(guild_id) {
            let mut handler = call.lock().await;
            // stop() ends current playback; queue().stop() clears songbird's own queue if used.
            handler.stop();
            handler.queue().stop();
        }
        Ok(cleared)
    }

    async fn resolve_request(&self, request: &TrackRequest) -> Result<ResolvedTrack, PlayError> {
        let validated = validate_query(&request.query).map_err(PlayError::Source)?;
        let resolved = self
            .resolver
            .resolve(&validated)
            .await
            .map_err(PlayError::Source)?;
        Ok(resolved)
    }

    async fn start_resolved(
        &self,
        guild_id: GuildId,
        requested_by: String,
        resolved: ResolvedTrack,
    ) -> Result<(), PlayError> {
        // If playback was stopped/cleared while resolving, do not resurrect it.
        let snap = self.playback.snapshot(guild_id).await;
        if !snap.is_playing {
            return Err(PlayError::Cancelled);
        }

        let call = self.songbird.get(guild_id).ok_or(PlayError::NotConnected)?;

        self.playback
            .set_now_playing(
                guild_id,
                Some(NowPlaying {
                    title: resolved.title.clone(),
                    requested_by,
                    webpage_url: resolved.webpage_url.clone(),
                }),
            )
            .await;

        let input = Input::from(songbird::input::HttpRequest::new(
            self.resolver.http_client().clone(),
            resolved.stream_url.clone(),
        ));

        let mut handler = call.lock().await;
        handler.stop();
        let handle = handler.play_input(input);
        drop(handler);

        self.attach_end_handler(guild_id, handle).await;
        info!(guild_id = %guild_id, title = %resolved.title, "started playback");
        Ok(())
    }

    async fn attach_end_handler(&self, guild_id: GuildId, handle: TrackHandle) {
        let notifier = TrackEndNotifier {
            guild_id,
            player: self.clone(),
        };
        if let Err(e) = handle.add_event(Event::Track(TrackEvent::End), notifier) {
            warn!(guild_id = %guild_id, error = ?e, "failed to attach track end handler");
        }
    }

    pub async fn advance_if_possible(&self, guild_id: GuildId) {
        loop {
            let Some(next) = self.playback.pop_next(guild_id).await else {
                self.playback.mark_idle(guild_id).await;
                return;
            };

            // Reserve the playing slot for this next track.
            self.playback.reserve(guild_id).await;

            match self.resolve_request(&next).await {
                Ok(resolved) => {
                    match self
                        .start_resolved(guild_id, next.requested_by.clone(), resolved)
                        .await
                    {
                        Ok(()) => return,
                        Err(PlayError::Cancelled) => return,
                        Err(PlayError::NotConnected) => {
                            error!(guild_id = %guild_id, "not connected during advance; marking idle");
                            self.playback.mark_idle(guild_id).await;
                            return;
                        }
                        Err(e) => {
                            error!(guild_id = %guild_id, error = %e, "failed to start resolved track; skipping");
                            continue;
                        }
                    }
                }
                Err(e) => {
                    warn!(guild_id = %guild_id, error = %e, query = %next.query, "skipping unresolvable track");
                    continue;
                }
            }
        }
    }
}

#[derive(Debug)]
pub enum EnqueueOutcome {
    Started,
    Queued(usize),
    Cancelled,
}

#[derive(Debug, thiserror::Error)]
pub enum PlayError {
    #[error("not connected to a voice channel")]
    NotConnected,
    #[error("{0}")]
    Source(#[from] SourceError),
    #[error("playback was cancelled")]
    Cancelled,
}

struct TrackEndNotifier {
    guild_id: GuildId,
    player: Player,
}

#[serenity::async_trait]
impl VoiceEventHandler for TrackEndNotifier {
    async fn act(&self, _ctx: &EventContext<'_>) -> Option<Event> {
        self.player.advance_if_possible(self.guild_id).await;
        None
    }
}
