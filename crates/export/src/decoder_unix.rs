use crate::schedule::HasPtsUs;
use encode::{resolve_ffmpeg_executable, resolve_ffprobe_executable, EncodeError};
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceChroma {
    Nv12,
    Yuv444,
}

#[derive(Debug, Clone)]
pub struct DecodedSourceFrame {
    pub pts_us: u64,
    pub width: u32,
    pub height: u32,
    pub chroma: SourceChroma,
    pub y_plane: Vec<u8>,
    pub uv_plane: Vec<u8>,
}

impl HasPtsUs for DecodedSourceFrame {
    fn pts_us(&self) -> u64 {
        self.pts_us
    }
}

pub(crate) enum DecodedFrameItem {
    Cpu(DecodedSourceFrame),
}

impl HasPtsUs for DecodedFrameItem {
    fn pts_us(&self) -> u64 {
        match self {
            Self::Cpu(f) => f.pts_us,
        }
    }
}

pub struct FfmpegVideoDecoder {
    child: Option<Child>,
    stdout: Option<ChildStdout>,
    width: u32,
    height: u32,
    chroma: SourceChroma,
    fps_fallback: f64,
    pts_us_list: Vec<u64>,
    frame_idx: usize,
    y_bytes: usize,
    u_bytes: usize,
    uv_scratch_u: Vec<u8>,
    uv_scratch_v: Vec<u8>,
}

impl FfmpegVideoDecoder {
    pub fn open(video_path: &Path) -> Result<Self, EncodeError> {
        Self::open_with_adapter(video_path, None)
    }

    pub fn open_with_adapter(
        video_path: &Path,
        _adapter_luid: Option<(i32, u32)>,
    ) -> Result<Self, EncodeError> {
        if !video_path.is_file() {
            return Err(EncodeError::InvalidConfig(format!(
                "source video not found: {}",
                video_path.display()
            )));
        }

        let probe_out = Command::new(resolve_ffprobe_executable())
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height,pix_fmt,r_frame_rate",
                "-of",
                "default=noprint_wrappers=1",
                &video_path.to_string_lossy(),
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| EncodeError::Io(format!("failed to launch ffprobe: {e}")))?;

        if !probe_out.status.success() {
            return Err(EncodeError::Ffmpeg {
                op: "ffprobe_video_stream",
                code: probe_out.status.code().unwrap_or(-1),
                message: String::from_utf8_lossy(&probe_out.stderr)
                    .trim()
                    .to_string(),
            });
        }

        let mut width = 0u32;
        let mut height = 0u32;
        let mut pix_fmt = String::new();
        let mut fps_fallback = 30.0f64;

        for line in String::from_utf8_lossy(&probe_out.stdout).lines() {
            if let Some(v) = line.strip_prefix("width=") {
                width = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("height=") {
                height = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("pix_fmt=") {
                pix_fmt = v.trim().to_lowercase();
            } else if let Some(v) = line.strip_prefix("r_frame_rate=") {
                if let Some((n, d)) = v.trim().split_once('/') {
                    if let (Ok(nf), Ok(df)) = (n.parse::<f64>(), d.parse::<f64>()) {
                        if df > 0.0 && nf > 0.0 {
                            fps_fallback = (nf / df).clamp(1.0, 240.0);
                        }
                    }
                }
            }
        }

        if width == 0 || height == 0 {
            return Err(EncodeError::InvalidConfig(
                "ffprobe reported invalid video dimensions".to_string(),
            ));
        }

        let chroma = if pix_fmt.contains("444") {
            SourceChroma::Yuv444
        } else {
            SourceChroma::Nv12
        };

        let pts_out = Command::new(resolve_ffprobe_executable())
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "packet=pts_time",
                "-of",
                "csv=p=0",
                &video_path.to_string_lossy(),
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let mut pts_us_list = Vec::new();
        if let Ok(po) = pts_out {
            if po.status.success() {
                for line in String::from_utf8_lossy(&po.stdout).lines() {
                    let trimmed = line.trim();
                    if let Ok(secs) = trimmed.parse::<f64>() {
                        if secs.is_finite() && secs >= 0.0 {
                            pts_us_list.push((secs * 1_000_000.0).round() as u64);
                        }
                    }
                }
                pts_us_list.sort_unstable();
            }
        }

        let ffmpeg_pix_fmt = match chroma {
            SourceChroma::Nv12 => "nv12",
            SourceChroma::Yuv444 => "yuv444p",
        };
        let mut child = Command::new(resolve_ffmpeg_executable())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                &video_path.to_string_lossy(),
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-f",
                "rawvideo",
                "-pix_fmt",
                ffmpeg_pix_fmt,
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| EncodeError::Io(format!("failed to launch ffmpeg decoder: {e}")))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| EncodeError::Io("missing ffmpeg decoder stdout".to_string()))?;

        let w = width as usize;
        let h = height as usize;
        let y_bytes = w * h;
        let u_bytes = match chroma {
            SourceChroma::Nv12 => (w / 2) * (h / 2),
            SourceChroma::Yuv444 => w * h,
        };

        Ok(Self {
            child: Some(child),
            stdout: Some(stdout),
            width,
            height,
            chroma,
            fps_fallback,
            pts_us_list,
            frame_idx: 0,
            y_bytes,
            u_bytes,
            uv_scratch_u: vec![0u8; u_bytes],
            uv_scratch_v: vec![0u8; u_bytes],
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn using_d3d11va(&self) -> bool {
        false
    }

    pub fn next_frame(&mut self) -> Result<Option<DecodedSourceFrame>, EncodeError> {
        let Some(ref mut stdout) = self.stdout else {
            return Ok(None);
        };
        let mut y_plane = vec![0u8; self.y_bytes];
        match stdout.read_exact(&mut y_plane) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(EncodeError::Io(format!("decoder read failed: {e}"))),
        }

        let uv_plane = match self.chroma {
            SourceChroma::Nv12 => {
                let mut uv = vec![0u8; self.u_bytes * 2];
                stdout
                    .read_exact(&mut uv)
                    .map_err(|e| EncodeError::Io(format!("decoder uv read failed: {e}")))?;
                uv
            }
            SourceChroma::Yuv444 => {
                stdout
                    .read_exact(&mut self.uv_scratch_u)
                    .map_err(|e| EncodeError::Io(format!("decoder u read failed: {e}")))?;
                stdout
                    .read_exact(&mut self.uv_scratch_v)
                    .map_err(|e| EncodeError::Io(format!("decoder v read failed: {e}")))?;
                let mut uv = Vec::with_capacity(self.u_bytes * 2);
                for (&u, &v) in self.uv_scratch_u.iter().zip(self.uv_scratch_v.iter()) {
                    uv.push(u);
                    uv.push(v);
                }
                uv
            }
        };

        let pts_us = self
            .pts_us_list
            .get(self.frame_idx)
            .copied()
            .unwrap_or_else(|| {
                ((self.frame_idx as f64) * (1_000_000.0 / self.fps_fallback)).round() as u64
            });
        self.frame_idx += 1;

        Ok(Some(DecodedSourceFrame {
            pts_us,
            width: self.width,
            height: self.height,
            chroma: self.chroma,
            y_plane,
            uv_plane,
        }))
    }
}

impl Drop for FfmpegVideoDecoder {
    fn drop(&mut self) {
        let _ = self.stdout.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
