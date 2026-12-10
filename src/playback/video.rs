//! Video playback via an ffmpeg subprocess. Video is decoded to raw RGBA and
//! uploaded to an egui texture; audio is handled by the normal audio engine.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use egui::{ColorImage, TextureHandle, TextureOptions};

use crate::media::models::VideoInfo;

pub struct VideoSession {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub duration: f64,
    pub start: f64,
    pub has_audio: bool,
    pub eof: bool,
    child: Arc<Mutex<Child>>,
    receiver: Receiver<Vec<u8>>,
    reader: Option<JoinHandle<()>>,
    texture: Option<TextureHandle>,
    texture_name: String,
    frames_received: u64,
}

impl VideoSession {
    pub fn open(
        ctx: &egui::Context,
        path: &Path,
        info: &VideoInfo,
        duration: f64,
        start: f64,
        unique_id: u64,
    ) -> Result<Self, String> {
        let (width, height) = target_size(info.width, info.height);
        let fps = if info.fps.is_finite() && info.fps > 1.0 {
            info.fps.clamp(12.0, 30.0)
        } else {
            30.0
        };

        let mut command = Command::new("ffmpeg");
        command
            .arg("-nostdin")
            .arg("-loglevel")
            .arg("error")
            .arg("-hide_banner");
        if start > 0.05 {
            command.arg("-ss").arg(format!("{start:.3}"));
        }
        command
            .arg("-re")
            .arg("-i")
            .arg(path)
            .arg("-an")
            .arg("-vf")
            .arg(format!(
                "fps={fps:.3},scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:black,setsar=1"
            ))
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-f")
            .arg("rawvideo")
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = command
            .spawn()
            .map_err(|e| format!("could not start ffmpeg: {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg produced no video output".to_string())?;

        let frame_bytes = width as usize * height as usize * 4;
        let (tx, rx): (SyncSender<Vec<u8>>, Receiver<Vec<u8>>) = sync_channel(2);
        let repaint_ctx = ctx.clone();
        let reader = thread::Builder::new()
            .name("vmp-video-reader".into())
            .spawn(move || {
                let mut frame = vec![0u8; frame_bytes];
                loop {
                    match stdout.read_exact(&mut frame) {
                        Ok(()) => {
                            if tx.send(frame.clone()).is_err() {
                                break;
                            }
                            repaint_ctx.request_repaint();
                        }
                        Err(_) => {
                            let _ = tx.send(Vec::new());
                            repaint_ctx.request_repaint();
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("video reader thread: {e}"))?;

        Ok(Self {
            path: path.to_path_buf(),
            width,
            height,
            fps,
            duration,
            start,
            has_audio: info.has_audio,
            eof: false,
            child: Arc::new(Mutex::new(child)),
            receiver: rx,
            reader: Some(reader),
            texture: None,
            texture_name: format!("video-frame-{unique_id}"),
            frames_received: 0,
        })
    }

    /// Pulls the newest frame from the decoder and updates the texture.
    /// Returns true when a new texture is available.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        if self.eof {
            return false;
        }
        let mut newest: Option<Vec<u8>> = None;
        loop {
            match self.receiver.try_recv() {
                Ok(frame) => {
                    if frame.is_empty() {
                        self.eof = true;
                        break;
                    }
                    newest = Some(frame);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.eof = true;
                    break;
                }
            }
        }

        if let Some(frame) = newest {
            let image = ColorImage::from_rgba_unmultiplied(
                [self.width as usize, self.height as usize],
                &frame,
            );
            match &mut self.texture {
                Some(texture) => {
                    texture.set(image, TextureOptions::LINEAR);
                }
                None => {
                    self.texture = Some(ctx.load_texture(
                        self.texture_name.clone(),
                        image,
                        TextureOptions::LINEAR,
                    ));
                }
            }
            self.frames_received += 1;
            true
        } else {
            false
        }
    }

    pub fn texture(&self) -> Option<&TextureHandle> {
        self.texture.as_ref()
    }

    pub fn aspect(&self) -> f32 {
        if self.height == 0 {
            16.0 / 9.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    pub fn frames_received(&self) -> u64 {
        self.frames_received
    }

    pub fn kill(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for VideoSession {
    fn drop(&mut self) {
        self.kill();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn target_size(source_w: u32, source_h: u32) -> (u32, u32) {
    const MAX_W: f32 = 1280.0;
    const MAX_H: f32 = 720.0;
    let (w, h) = if source_w == 0 || source_h == 0 {
        (1280.0, 720.0)
    } else {
        (source_w as f32, source_h as f32)
    };
    let scale = (MAX_W / w).min(MAX_H / h).min(1.0);
    let mut out_w = (w * scale).round().max(2.0) as u32;
    let mut out_h = (h * scale).round().max(2.0) as u32;
    if out_w % 2 == 1 {
        out_w -= 1;
    }
    if out_h % 2 == 1 {
        out_h -= 1;
    }
    (out_w, out_h)
}
