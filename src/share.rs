//! LAN media sharing: a small HTTP server that streams the library to phones,
//! tablets and other browsers on the same network. Range requests are supported
//! so seeking works in native HTML5 players.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use tiny_http::{Header, Request, Response, Server, StatusCode};

use crate::media::models::Track;
use crate::types::MediaKind;
use crate::util::{format_duration, local_ip};

#[derive(Debug, Clone)]
struct SharedTrack {
    id: u64,
    path: PathBuf,
    title: String,
    artist: String,
    album: String,
    duration: f64,
    kind: MediaKind,
    art: Option<PathBuf>,
    size: u64,
}

pub struct ShareServer {
    server: Arc<Server>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub url: String,
    pub port: u16,
    pub requests: Arc<AtomicU64>,
    pub started_at: Instant,
    pub track_count: usize,
}

impl ShareServer {
    pub fn start(tracks: &[Track], port: u16) -> Result<Self> {
        let shared: Vec<SharedTrack> = tracks
            .iter()
            .map(|track| SharedTrack {
                id: track.id,
                path: track.path.clone(),
                title: track.display_title().to_string(),
                artist: track.display_artist().to_string(),
                album: track.display_album().to_string(),
                duration: track.duration,
                kind: track.kind,
                art: track.art.clone(),
                size: track.size,
            })
            .collect();

        let server = Server::http(("0.0.0.0", port))
            .map_err(|err| anyhow!("could not start media sharing on port {port}: {err}"))?;
        let server = Arc::new(server);
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicU64::new(0));
        let ip = local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let url = format!("http://{ip}:{port}/");
        let html = Arc::new(build_page(&shared, &url));
        let m3u = Arc::new(build_m3u(&shared, &url));
        let shared = Arc::new(shared);

        let thread_stop = Arc::clone(&stop);
        let thread_server = Arc::clone(&server);
        let thread_requests = Arc::clone(&requests);
        let thread_html = Arc::clone(&html);
        let thread_m3u = Arc::clone(&m3u);
        let thread_tracks = Arc::clone(&shared);
        let thread_url = url.clone();

        let thread = thread::Builder::new()
            .name("vmp-share-server".into())
            .spawn(move || {
                log::info!("media sharing listening on {thread_url}");
                while !thread_stop.load(Ordering::Relaxed) {
                    match thread_server.recv() {
                        Ok(request) => {
                            thread_requests.fetch_add(1, Ordering::Relaxed);
                            handle_request(
                                request,
                                &thread_tracks,
                                &thread_html,
                                &thread_m3u,
                                &thread_url,
                            );
                        }
                        Err(_) => break,
                    }
                }
                log::info!("media sharing stopped");
            })
            .context("spawning sharing thread")?;

        Ok(Self {
            server,
            stop,
            thread: Some(thread),
            url,
            port,
            requests,
            started_at: Instant::now(),
            track_count: shared.len(),
        })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.server.unblock();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    pub fn request_count(&self) -> u64 {
        self.requests.load(Ordering::Relaxed)
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }
}

impl Drop for ShareServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_request(
    request: Request,
    tracks: &Arc<Vec<SharedTrack>>,
    html: &Arc<String>,
    m3u: &Arc<String>,
    base_url: &str,
) {
    let raw_url = request.url().to_string();
    let path = raw_url.split('?').next().unwrap_or("/");
    let path = path.to_string();

    if path == "/" || path == "/index.html" {
        let response = Response::from_string(html.as_str()).with_header(header(
            "Content-Type",
            "text/html; charset=utf-8",
        ));
        let _ = request.respond(response);
        return;
    }

    if path == "/playlist.m3u" || path == "/playlist.m3u8" {
        let response = Response::from_string(m3u.as_str()).with_header(header(
            "Content-Type",
            "audio/x-mpegurl; charset=utf-8",
        ));
        let _ = request.respond(response);
        return;
    }

    if path == "/api/status" {
        let json = serde_json::json!({
            "name": "VMP media sharing",
            "version": env!("CARGO_PKG_VERSION"),
            "tracks": tracks.len(),
            "url": base_url,
        });
        let response = Response::from_string(json.to_string())
            .with_header(header("Content-Type", "application/json"));
        let _ = request.respond(response);
        return;
    }

    if path == "/favicon.ico" || path == "/favicon.svg" {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#2E9BE8"/><stop offset="1" stop-color="#0E4F92"/></linearGradient></defs><rect width="64" height="64" rx="12" fill="url(#g)"/><path d="M25 18v28l23-14z" fill="#fff"/></svg>"##;
        let response = Response::from_string(svg)
            .with_header(header("Content-Type", "image/svg+xml"));
        let _ = request.respond(response);
        return;
    }

    if let Some(rest) = path.strip_prefix("/art/") {
        if let Some(track) = parse_id(rest).and_then(|id| tracks.iter().find(|t| t.id == id)) {
            if let Some(art) = &track.art {
                match File::open(art) {
                    Ok(file) => {
                        let response = Response::from_file(file)
                            .with_header(header("Content-Type", "image/jpeg"))
                            .with_header(header("Cache-Control", "public, max-age=86400"));
                        let _ = request.respond(response);
                        return;
                    }
                    Err(_) => {}
                }
            }
        }
        let _ = request.respond(Response::empty(StatusCode(404)));
        return;
    }

    if let Some(rest) = path.strip_prefix("/media/") {
        let Some(id) = parse_id(rest) else {
            let _ = request.respond(Response::empty(StatusCode(404)));
            return;
        };
        let Some(track) = tracks.iter().find(|t| t.id == id).cloned() else {
            let _ = request.respond(Response::empty(StatusCode(404)));
            return;
        };
        let range = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Range"))
            .map(|h| h.value.as_str().to_string());

        // Stream on a worker so one slow client cannot block the whole server.
        let spawned = thread::Builder::new()
            .name("vmp-share-stream".into())
            .spawn(move || {
                match media_response(&track.path, track.size, range.as_deref()) {
                    Ok(response) => {
                        let _ = request.respond(response);
                    }
                    Err(err) => {
                        log::warn!("sharing {} failed: {err}", track.path.display());
                        let _ = request.respond(Response::empty(StatusCode(500)));
                    }
                }
            });
        if spawned.is_err() {
            log::warn!("could not spawn streaming thread");
        }
        return;
    }

    let _ = request.respond(Response::from_string("Not found").with_status_code(404));
}

fn parse_id(text: &str) -> Option<u64> {
    let text = text.split(['/', '?']).next()?;
    text.parse().ok()
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes())
        .unwrap_or_else(|_| Header::from_bytes(&b"X-VMP"[..], &b"1"[..]).unwrap())
}

fn media_response(
    path: &Path,
    size_hint: u64,
    range: Option<&str>,
) -> std::io::Result<Response<Box<dyn Read + Send>>> {
    let mut file = File::open(path)?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(size_hint);
    let mime = content_type(path);

    if let Some((start, end)) = range.and_then(|value| parse_range(value, len)) {
        let length = end.saturating_sub(start) + 1;
        file.seek(SeekFrom::Start(start))?;
        let headers = vec![
            header("Content-Type", mime),
            header("Accept-Ranges", "bytes"),
            header("Cache-Control", "no-cache"),
            header(
                "Content-Range",
                &format!("bytes {start}-{end}/{len}"),
            ),
        ];
        let reader: Box<dyn Read + Send> = Box::new(file.take(length));
        Ok(Response::new(
            StatusCode(206),
            headers,
            reader,
            Some(length as usize),
            None,
        ))
    } else {
        let headers = vec![
            header("Content-Type", mime),
            header("Accept-Ranges", "bytes"),
            header("Cache-Control", "no-cache"),
        ];
        let reader: Box<dyn Read + Send> = Box::new(file);
        Ok(Response::new(
            StatusCode(200),
            headers,
            reader,
            Some(len as usize),
            None,
        ))
    }
}

fn parse_range(value: &str, len: u64) -> Option<(u64, u64)> {
    let value = value.trim();
    let spec = value.strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start, end) = first.split_once('-')?;
    if len == 0 {
        return None;
    }
    if start.is_empty() {
        let suffix: u64 = end.parse().ok()?;
        let suffix = suffix.min(len);
        return Some((len - suffix, len - 1));
    }
    let start: u64 = start.parse().ok()?;
    let end = if end.is_empty() {
        len - 1
    } else {
        end.parse::<u64>().ok()?.min(len - 1)
    };
    if start > end || start >= len {
        return None;
    }
    Some((start, end))
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "wma" => "audio/x-ms-wma",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "ts" | "m2ts" => "video/mp2t",
        "ogv" => "video/ogg",
        _ => "application/octet-stream",
    }
}

fn build_m3u(tracks: &[SharedTrack], base_url: &str) -> String {
    let mut out = String::from("#EXTM3U\n");
    for track in tracks {
        out.push_str(&format!(
            "#EXTINF:{},{}\n{}media/{}\n",
            track.duration.round() as i64,
            format!("{} - {}", track.artist, track.title),
            base_url,
            track.id
        ));
    }
    out
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn build_page(tracks: &[SharedTrack], base_url: &str) -> String {
    let mut rows = String::new();
    for track in tracks {
        let search = escape_html(
            &format!(
                "{} {} {}",
                track.title, track.artist, track.album
            )
            .to_lowercase(),
        );
        let art = match &track.art {
            Some(_) => format!(
                r#"<img class="art" src="/art/{}" alt="" loading="lazy">"#,
                track.id
            ),
            None => r#"<div class="art art-fallback">♪</div>"#.to_string(),
        };
        let kind = if track.kind == MediaKind::Video {
            r#"<span class="badge">VIDEO</span>"#
        } else {
            ""
        };
        rows.push_str(&format!(
            r#"<div class="row" data-search="{search}" data-id="{id}">
  <button class="play" onclick="play({id})" title="Play">▶</button>
  {art}
  <div class="meta"><div class="title">{title} {kind}</div><div class="sub">{artist} <span class="dot">·</span> {album}</div></div>
  <div class="dur">{duration}</div>
</div>"#,
            search = search,
            id = track.id,
            art = art,
            title = escape_html(&track.title),
            kind = kind,
            artist = escape_html(&track.artist),
            album = escape_html(&track.album),
            duration = format_duration(track.duration),
        ));
    }

    let media_json = serde_json::json!(tracks
        .iter()
        .map(|t| serde_json::json!({
            "id": t.id,
            "title": t.title,
            "artist": t.artist,
            "album": t.album,
            "kind": if t.kind == MediaKind::Video { "video" } else { "audio" },
        }))
        .collect::<Vec<_>>());

    let audio_count = tracks
        .iter()
        .filter(|t| t.kind == MediaKind::Audio)
        .count();
    let video_count = tracks.len() - audio_count;
    let total_secs: f64 = tracks.iter().map(|t| t.duration).sum();
    let hours = (total_secs / 3600.0).round() as u64;

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>VMP · Media sharing</title>
<style>
:root {{ color-scheme: dark; --accent:#3ea6f0; --bg:#07111b; --panel:#0f1d2b; --line:#22384c; --text:#edf5fc; --muted:#93a9bd; }}
* {{ box-sizing:border-box; }}
html,body {{ margin:0; padding:0; background:radial-gradient(1200px 700px at 50% -10%, #16344f 0%, #07111b 55%, #03080d 100%); color:var(--text); font-family:"Noto Sans","Segoe UI",system-ui,sans-serif; min-height:100%; }}
body {{ padding-bottom:96px; }}
header {{ display:flex; align-items:center; gap:20px; padding:22px 28px 16px; position:sticky; top:0; backdrop-filter:blur(18px); background:rgba(6,14,23,.78); border-bottom:1px solid var(--line); z-index:10; flex-wrap:wrap; }}
.brand {{ display:flex; align-items:center; gap:12px; min-width:220px; }}
.logo {{ width:42px; height:42px; border-radius:11px; background:linear-gradient(180deg,#2e9be8,#0e4f92); display:grid; place-items:center; font-size:18px; box-shadow:0 8px 24px rgba(46,155,232,.25); }}
h1 {{ font-size:17px; margin:0; letter-spacing:.2px; }}
.brand p {{ margin:2px 0 0; font-size:11.5px; color:var(--muted); letter-spacing:.4px; text-transform:uppercase; }}
.search {{ flex:1; min-width:220px; }}
.search input {{ width:100%; height:40px; border-radius:20px; border:1px solid var(--line); background:rgba(255,255,255,.05); color:var(--text); padding:0 18px; font-size:14px; outline:none; }}
.search input:focus {{ border-color:var(--accent); box-shadow:0 0 0 3px rgba(62,166,240,.15); }}
.m3u {{ color:var(--accent); text-decoration:none; font-size:13px; border:1px solid var(--line); padding:10px 15px; border-radius:20px; white-space:nowrap; }}
.m3u:hover {{ background:rgba(62,166,240,.1); }}
main {{ max-width:1000px; margin:0 auto; padding:24px 20px 40px; }}
.hero {{ padding:20px 4px 18px; display:flex; align-items:flex-end; justify-content:space-between; gap:16px; flex-wrap:wrap; }}
.hero h2 {{ margin:0 0 4px; font-size:26px; font-weight:650; letter-spacing:-.3px; }}
.hero p {{ margin:0; color:var(--muted); font-size:13.5px; }}
.stats {{ color:var(--muted); font-size:12.5px; text-align:right; }}
.list {{ border:1px solid var(--line); border-radius:14px; overflow:hidden; background:rgba(15,29,43,.62); box-shadow:0 20px 60px rgba(0,0,0,.3); }}
.row {{ display:flex; align-items:center; gap:14px; padding:10px 16px; border-bottom:1px solid rgba(255,255,255,.05); cursor:default; transition:background .12s; }}
.row:last-child {{ border-bottom:0; }}
.row:hover {{ background:rgba(62,166,240,.08); }}
.play {{ width:34px; height:34px; flex:0 0 34px; border-radius:50%; border:1px solid var(--line); background:rgba(255,255,255,.04); color:var(--text); cursor:pointer; font-size:11px; padding-left:2px; }}
.play:hover {{ background:var(--accent); border-color:var(--accent); }}
.art {{ width:44px; height:44px; border-radius:7px; object-fit:cover; flex:0 0 44px; background:linear-gradient(145deg,#1b3d5c,#0b1926); }}
.art-fallback {{ display:grid; place-items:center; color:#6d90ad; font-size:19px; }}
.meta {{ flex:1; min-width:0; }}
.title {{ font-size:14px; font-weight:600; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
.sub {{ font-size:12px; color:var(--muted); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; margin-top:2px; }}
.dot {{ opacity:.5; }}
.dur {{ color:var(--muted); font-size:12px; font-variant-numeric:tabular-nums; }}
.badge {{ font-size:9px; background:rgba(62,166,240,.16); color:var(--accent); padding:2px 5px; border-radius:4px; vertical-align:2px; margin-left:6px; letter-spacing:.6px; }}
.player {{ position:fixed; left:0; right:0; bottom:0; display:none; gap:16px; align-items:center; padding:12px 22px; background:rgba(9,19,30,.94); border-top:1px solid var(--line); backdrop-filter:blur(20px); z-index:20; }}
.player.show {{ display:flex; }}
.player .now {{ min-width:0; width:260px; }}
.player .now .t {{ font-size:13px; font-weight:600; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
.player .now .s {{ font-size:11.5px; color:var(--muted); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
audio {{ flex:1; height:40px; min-width:200px; }}
.video-overlay {{ position:fixed; inset:0; display:none; place-items:center; background:rgba(0,0,0,.82); z-index:30; padding:30px; }}
.video-overlay.show {{ display:grid; }}
.video-overlay video {{ max-width:100%; max-height:100%; border-radius:12px; box-shadow:0 30px 80px #000; background:#000; }}
.close {{ position:absolute; top:18px; right:22px; width:40px; height:40px; border-radius:50%; border:1px solid var(--line); background:rgba(255,255,255,.08); color:#fff; font-size:18px; cursor:pointer; }}
.empty {{ padding:40px; text-align:center; color:var(--muted); }}
@media (max-width:600px) {{ .player .now {{ display:none; }} .hero h2 {{ font-size:21px; }} .row {{ padding:8px 10px; gap:10px; }} header {{ padding:16px; gap:12px; }} .m3u {{ display:none; }} }}
</style>
</head>
<body>
<header>
  <div class="brand"><div class="logo">▶</div><div><h1>VMP</h1><p>Media sharing</p></div></div>
  <div class="search"><input id="search" type="search" placeholder="Search titles, artists and albums" autocomplete="off"></div>
  <a class="m3u" href="/playlist.m3u">Download .m3u</a>
</header>
<main>
  <div class="hero">
    <div><h2>Your library, everywhere</h2><p>Streaming from VMP on this network. Tap any track to play it here.</p></div>
    <div class="stats">{songs} songs · {videos} videos<br>{hours} hours of media · {base}</div>
  </div>
  <div class="list" id="list">{rows}</div>
  <div class="empty" id="empty" style="display:none">No tracks match your search.</div>
</main>
<div class="player" id="player">
  <div class="now"><div class="t" id="npTitle">Nothing playing</div><div class="s" id="npSub"></div></div>
  <audio id="audio" controls></audio>
</div>
<div class="video-overlay" id="videoOverlay">
  <button class="close" onclick="closeVideo()">✕</button>
  <video id="video" controls></video>
</div>
<script>
const MEDIA = {json};
const audio = document.getElementById('audio');
const video = document.getElementById('video');
const player = document.getElementById('player');
const overlay = document.getElementById('videoOverlay');
const npTitle = document.getElementById('npTitle');
const npSub = document.getElementById('npSub');
function play(id) {{
  const track = MEDIA.find(t => t.id === id);
  if (!track) return;
  if (track.kind === 'video') {{
    audio.pause();
    player.classList.remove('show');
    video.src = '/media/' + id;
    overlay.classList.add('show');
    video.play().catch(() => {{}});
  }} else {{
    closeVideo();
    audio.src = '/media/' + id;
    player.classList.add('show');
    npTitle.textContent = track.title;
    npSub.textContent = track.artist + (track.album ? ' · ' + track.album : '');
    audio.play().catch(() => {{}});
  }}
}}
function closeVideo() {{
  video.pause();
  video.removeAttribute('src');
  video.load();
  overlay.classList.remove('show');
}}
overlay.addEventListener('click', (e) => {{ if (e.target === overlay) closeVideo(); }});
document.getElementById('search').addEventListener('input', (e) => {{
  const q = e.target.value.trim().toLowerCase();
  let visible = 0;
  document.querySelectorAll('.row').forEach(row => {{
    const match = !q || row.dataset.search.includes(q);
    row.style.display = match ? 'flex' : 'none';
    if (match) visible++;
  }});
  document.getElementById('empty').style.display = visible ? 'none' : 'block';
}});
document.addEventListener('keydown', (e) => {{
  if (e.code === 'Space' && document.activeElement.tagName !== 'INPUT') {{
    e.preventDefault();
    if (audio.paused) audio.play(); else audio.pause();
  }}
  if (e.key === 'Escape') closeVideo();
}});
</script>
</body>
</html>"#,
        songs = audio_count,
        videos = video_count,
        hours = hours,
        base = escape_html(base_url),
        rows = rows,
        json = media_json,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type(Path::new("a.mp3")), "audio/mpeg");
        assert_eq!(content_type(Path::new("a.mkv")), "video/x-matroska");
    }
}
