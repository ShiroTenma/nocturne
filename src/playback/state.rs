use serenity::model::id::GuildId;
use std::collections::{HashMap, VecDeque};
use tokio::sync::Mutex;

use crate::source::TrackRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub requested_by: String,
    pub webpage_url: Option<String>,
}

#[derive(Debug, Default)]
pub struct GuildPlayback {
    pub queue: VecDeque<TrackRequest>,
    pub now_playing: Option<NowPlaying>,
    pub is_playing: bool,
}

#[derive(Debug, Default)]
pub struct PlaybackManager {
    guilds: Mutex<HashMap<GuildId, GuildPlayback>>,
}

impl PlaybackManager {
    pub fn new() -> Self {
        Self {
            guilds: Mutex::new(HashMap::new()),
        }
    }

    /// Enqueues a request. If nothing is currently playing, reserves the playback slot and
    /// returns `StartNow` (the caller is responsible for starting playback). Otherwise the
    /// request is appended to the pending queue.
    pub async fn enqueue(&self, guild_id: GuildId, request: TrackRequest) -> QueuePosition {
        let mut guilds = self.guilds.lock().await;
        let entry = guilds.entry(guild_id).or_default();
        if !entry.is_playing {
            entry.is_playing = true;
            QueuePosition::StartNow
        } else {
            entry.queue.push_back(request);
            QueuePosition::Queued(entry.queue.len())
        }
    }

    pub async fn pop_next(&self, guild_id: GuildId) -> Option<TrackRequest> {
        let mut guilds = self.guilds.lock().await;
        let entry = guilds.entry(guild_id).or_default();
        entry.queue.pop_front()
    }

    pub async fn set_now_playing(&self, guild_id: GuildId, now: Option<NowPlaying>) {
        let mut guilds = self.guilds.lock().await;
        let entry = guilds.entry(guild_id).or_default();
        entry.is_playing = now.is_some();
        entry.now_playing = now;
    }

    pub async fn clear(&self, guild_id: GuildId) -> ClearedState {
        let mut guilds = self.guilds.lock().await;
        let entry = guilds.entry(guild_id).or_default();
        let cleared_queue = entry.queue.len();
        entry.queue.clear();
        let was_playing = entry.is_playing;
        entry.is_playing = false;
        entry.now_playing = None;
        ClearedState {
            cleared_queue,
            was_playing,
        }
    }

    pub async fn reserve(&self, guild_id: GuildId) {
        let mut guilds = self.guilds.lock().await;
        let entry = guilds.entry(guild_id).or_default();
        entry.is_playing = true;
    }

    pub async fn mark_idle(&self, guild_id: GuildId) {
        let mut guilds = self.guilds.lock().await;
        let entry = guilds.entry(guild_id).or_default();
        entry.is_playing = false;
        entry.now_playing = None;
    }

    pub async fn snapshot(&self, guild_id: GuildId) -> GuildPlaybackSnapshot {
        let guilds = self.guilds.lock().await;
        let entry = guilds.get(&guild_id);
        GuildPlaybackSnapshot {
            pending: entry.map(|e| e.queue.len()).unwrap_or(0),
            is_playing: entry.map(|e| e.is_playing).unwrap_or(false),
            now_playing: entry.and_then(|e| e.now_playing.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueuePosition {
    StartNow,
    Queued(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClearedState {
    pub cleared_queue: usize,
    pub was_playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildPlaybackSnapshot {
    pub pending: usize,
    pub is_playing: bool,
    pub now_playing: Option<NowPlaying>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serenity::model::id::GuildId;

    fn req(name: &str) -> TrackRequest {
        TrackRequest {
            query: name.to_owned(),
            requested_by: "tester".to_owned(),
        }
    }

    #[tokio::test]
    async fn first_enqueue_starts_now() {
        let mgr = PlaybackManager::new();
        let gid = GuildId::new(1);
        let pos = mgr.enqueue(gid, req("a")).await;
        assert_eq!(pos, QueuePosition::StartNow);
    }

    #[tokio::test]
    async fn enqueue_while_playing_reports_position() {
        let mgr = PlaybackManager::new();
        let gid = GuildId::new(1);
        let pos = mgr.enqueue(gid, req("a")).await;
        assert_eq!(pos, QueuePosition::StartNow);
        // simulate now playing set
        mgr.set_now_playing(
            gid,
            Some(NowPlaying {
                title: "a".into(),
                requested_by: "tester".into(),
                webpage_url: None,
            }),
        )
        .await;
        let pos = mgr.enqueue(gid, req("b")).await;
        assert_eq!(pos, QueuePosition::Queued(1));
    }

    #[tokio::test]
    async fn clear_resets_state() {
        let mgr = PlaybackManager::new();
        let gid = GuildId::new(1);
        mgr.enqueue(gid, req("a")).await;
        mgr.set_now_playing(
            gid,
            Some(NowPlaying {
                title: "a".into(),
                requested_by: "tester".into(),
                webpage_url: None,
            }),
        )
        .await;
        mgr.enqueue(gid, req("b")).await;
        let cleared = mgr.clear(gid).await;
        assert!(cleared.was_playing);
        assert_eq!(cleared.cleared_queue, 1);
        let snap = mgr.snapshot(gid).await;
        assert!(!snap.is_playing);
        assert_eq!(snap.pending, 0);
        assert!(snap.now_playing.is_none());
    }

    #[tokio::test]
    async fn pop_next_returns_fifo() {
        let mgr = PlaybackManager::new();
        let gid = GuildId::new(1);
        // reserve/start slot for "a"
        let _ = mgr.enqueue(gid, req("a")).await;
        mgr.set_now_playing(
            gid,
            Some(NowPlaying {
                title: "a".into(),
                requested_by: "tester".into(),
                webpage_url: None,
            }),
        )
        .await;
        mgr.enqueue(gid, req("b")).await;
        mgr.enqueue(gid, req("c")).await;
        assert_eq!(mgr.pop_next(gid).await.unwrap().query, "b");
        assert_eq!(mgr.pop_next(gid).await.unwrap().query, "c");
        assert!(mgr.pop_next(gid).await.is_none());
    }
}
