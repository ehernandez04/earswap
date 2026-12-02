//! Pauses whatever is playing (browsers, Spotify, players...) via the Windows media controls,
//! and can resume exactly those apps later.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows_core::Result;

/// Apps we paused and when, so only those are resumed (never something the user paused).
static PAUSED: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);

/// Don't resume playback paused longer ago than this: it would be a surprise.
const RESUME_WINDOW: Duration = Duration::from_secs(30 * 60);

/// Pauses every session that is currently playing. Returns the apps that were paused.
pub fn pause_all() -> Result<Vec<String>> {
    let mgr = Manager::RequestAsync()?.join()?;
    let mut paused = Vec::new();
    for s in mgr.GetSessions()? {
        if s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing && s.TryPauseAsync()?.join()? {
            paused.push(s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default());
        }
    }
    // Keep an earlier list if nothing new was playing (e.g. ear detection paused, then the AirPods left).
    if !paused.is_empty() {
        *PAUSED.lock().unwrap() = Some((Instant::now(), paused.clone()));
    }
    Ok(paused)
}

/// Resumes the apps `pause_all` paused, if that was recent and they are still paused.
pub fn resume_paused() -> Result<Vec<String>> {
    let Some((when, apps)) = PAUSED.lock().unwrap().take() else { return Ok(Vec::new()) };
    if when.elapsed() > RESUME_WINDOW {
        return Ok(Vec::new());
    }
    let mgr = Manager::RequestAsync()?.join()?;
    let mut resumed = Vec::new();
    for s in mgr.GetSessions()? {
        let id = s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default();
        if apps.contains(&id) && s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Paused && s.TryPlayAsync()?.join()? {
            resumed.push(id);
        }
    }
    Ok(resumed)
}
