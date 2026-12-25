use crate::encoder::{
    compute_bitrate_ceiling_bps, compute_gop_frames, compute_gop_us, fallback_chain,
    validate_dimensions, AudioMuxConfig, ChromaFormat, CodecKind, ContainerFormat, EncodeConfig,
    EncodeError, EncodeStats, EncoderBackend, GpuVendor, QualityMode, VideoEncoder,
};
use crate::ffmpeg_ffi::{
    offsets, read_field, write_field, AVBSFContext, AVBufferRef, AVChannelLayout, AVCodecContext,
    AVCodecParameters, AVDictionary, AVFormatContext, AVFrame, AVIOContext, AVOutputFormat,
    AVPacket, AVRational, AVStream, FfmpegLib, AVCOL_PRI_BT709, AVCOL_RANGE_MPEG, AVCOL_SPC_BT709,
    AVCOL_TRC_BT709, AVERROR_EAGAIN, AVERROR_EOF, AVFMT_NOFILE, AVIO_FLAG_WRITE,
    AV_CODEC_FLAG_GLOBAL_HEADER, AV_HWDEVICE_TYPE_D3D11VA, AV_PICTURE_TYPE_I, AV_PICTURE_TYPE_NONE,
    AV_PIX_FMT_D3D11, AV_PIX_FMT_NV12, AV_PIX_FMT_YUV420P, AV_PIX_FMT_YUV444P, AV_PKT_FLAG_KEY,
    AV_SAMPLE_FMT_FLT, AV_SAMPLE_FMT_FLTP,
};
use crate::video_processor::{
    create_video_d3d11_device, enumerate_hardware_adapters, find_dxgi_adapter, D3d11VideoProcessor,
};
use std::ffi::{c_int, c_void, CString};
use std::mem::ManuallyDrop;
use std::ptr;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const MICROSECOND_TIME_BASE: AVRational = AVRational {
    num: 1,
    den: 1_000_000,
};

const D3D11_HWFRAMES_POOL_SIZE: c_int = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameInputMode {
    D3d11ZeroCopyNv12,
    CpuNv12,
    CpuYuv420p,
    CpuYuv444p,
}

struct MuxAudioState {
    codec_ctx: *mut AVCodecContext,
    stream: *mut AVStream,
    stream_index: c_int,
    frame: *mut AVFrame,
    pkt: *mut AVPacket,
    ch_layout: AVChannelLayout,
    sample_fmt: c_int,
    sample_rate: u32,
    channels: u16,
    frame_size: usize,
    next_pts: i64,
    fifo: Vec<f32>,
    fifo_read_idx: usize,
}

impl MuxAudioState {
    fn available_frames(&self) -> usize {
        let ch = usize::from(self.channels);
        if ch == 0 {
            return 0;
        }
        self.fifo.len().saturating_sub(self.fifo_read_idx) / ch
    }

    fn compact_fifo_if_needed(&mut self) {
        if self.fifo_read_idx == 0 {
            return;
        }
        if self.fifo_read_idx >= self.fifo.len() {
            self.fifo.clear();
            self.fifo_read_idx = 0;
        } else if self.fifo_read_idx >= 16_384 {
            self.fifo.drain(..self.fifo_read_idx);
            self.fifo_read_idx = 0;
        }
    }
}

pub struct FfmpegVideoEncoder {
    ff: &'static FfmpegLib,
    backend: EncoderBackend,
    codec: CodecKind,
    chroma: ChromaFormat,
    input_mode: FrameInputMode,
    width: u32,
    height: u32,
    gop_us: u64,
    gop_frames: u32,
    input_time_base: AVRational,
    cfr_fps: Option<u32>,
    fragmented: bool,

    vp: D3d11VideoProcessor,
    upload_bgra_tex: Option<ID3D11Texture2D>,
    hw_device_ctx: *mut AVBufferRef,
    hw_frames_ctx: *mut AVBufferRef,
    codec_ctx: *mut AVCodecContext,
    bsf_ctx: *mut AVBSFContext,
    fmt_ctx: *mut AVFormatContext,
    stream: *mut AVStream,
    stream_index: c_int,
    frame: *mut AVFrame,
    pkt: *mut AVPacket,
    filtered_pkt: *mut AVPacket,
    audio: Option<MuxAudioState>,

    header_written: bool,
    finished: bool,
    frames_encoded: u64,
    keyframes_written: u64,
    fragments_flushed: u64,
    unflushed_packets: u64,
    bytes_written: u64,
    zero_copy_d3d11: bool,
    last_pts_us: Option<u64>,
    last_kf_pts_us: Option<u64>,
}

unsafe impl Send for FfmpegVideoEncoder {}

impl FfmpegVideoEncoder {
    pub fn open(
        config: EncodeConfig,
        capture_device: Option<(ID3D11Device, ID3D11DeviceContext)>,
    ) -> Result<Self, EncodeError> {
        validate_dimensions(config.width, config.height, config.quality_mode)?;

        let ff = FfmpegLib::load()?;
        let adapters = enumerate_hardware_adapters();
        let mut vendors: Vec<GpuVendor> = Vec::new();
        for a in &adapters {
            if !vendors.contains(&a.vendor) {
                vendors.push(a.vendor);
            }
        }

        let candidates = match config.preferred_backend {
            Some(explicit) => vec![explicit],
            None => match &config.backend_chain {
                Some(chain) if !chain.is_empty() => chain.clone(),
                _ => fallback_chain(config.quality_mode, &vendors),
            },
        };

        let mut errors = Vec::new();
        for backend in candidates {
            match Self::open_with_backend(ff, &config, backend, capture_device.clone()) {
                Ok(enc) => return Ok(enc),
                Err(err) => {
                    if config.preferred_backend.is_some() {
                        return Err(err);
                    }
                    errors.push(format!("{backend}: {err}"));
                }
            }
        }

        Err(EncodeError::NoWorkingEncoder(errors.join("; ")))
    }

    pub fn device(&self) -> &ID3D11Device {
        self.vp.device()
    }

    pub fn context(&self) -> &ID3D11DeviceContext {
        self.vp.context()
    }

    pub fn is_zero_copy_d3d11(&self) -> bool {
        self.input_mode == FrameInputMode::D3d11ZeroCopyNv12
    }

    pub fn adapter_luid(&self) -> Option<(i32, u32)> {
        let dxgi_dev = self
            .vp
            .device()
            .cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice>()
            .ok()?;
        let adapter = unsafe { dxgi_dev.GetAdapter() }.ok()?;
        let desc = unsafe { adapter.GetDesc() }.ok()?;
        Some((desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart))
    }

    pub fn encode_bgra_bytes(
        &mut self,
        bgra: &[u8],
        row_pitch: u32,
        pts_or_frame_idx: u64,
    ) -> Result<(), EncodeError> {
        let min_bytes = (row_pitch as usize).saturating_mul(self.height as usize);
        if row_pitch < self.width.saturating_mul(4) || bgra.len() < min_bytes {
            return Err(EncodeError::InvalidConfig(format!(
                "BGRA buffer too small: len={} row_pitch={} for {}x{}",
                bgra.len(),
                row_pitch,
                self.width,
                self.height
            )));
        }

        if self.upload_bgra_tex.is_none() {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.width,
                Height: self.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex = None;
            unsafe {
                self.vp
                    .device()
                    .CreateTexture2D(&desc, None, Some(&mut tex))
            }
            .map_err(|e| EncodeError::D3d11(format!("upload_bgra_tex CreateTexture2D: {e}")))?;
            self.upload_bgra_tex = tex;
        }

        let tex = self.upload_bgra_tex.as_ref().unwrap().clone();
        unsafe {
            self.vp.context().UpdateSubresource(
                &tex,
                0,
                None,
                bgra.as_ptr().cast::<c_void>(),
                row_pitch,
                0,
            );
        }
        self.encode_frame(&tex, pts_or_frame_idx)
    }

    pub fn encode_audio_interleaved_f32(&mut self, samples: &[f32]) -> Result<(), EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        if samples.is_empty() {
            return Ok(());
        }
        let Some(audio) = self.audio.as_mut() else {
            return Err(EncodeError::InvalidConfig(
                "audio stream was not configured on FfmpegVideoEncoder".into(),
            ));
        };
        let ch = usize::from(audio.channels);
        if ch == 0 || !samples.len().is_multiple_of(ch) {
            return Err(EncodeError::InvalidConfig(format!(
                "audio sample slice length {} is not a multiple of {} channels",
                samples.len(),
                ch
            )));
        }
        audio.fifo.extend_from_slice(samples);
        self.drain_full_audio_frames()
    }

    fn open_with_backend(
        ff: &'static FfmpegLib,
        config: &EncodeConfig,
        backend: EncoderBackend,
        capture_device: Option<(ID3D11Device, ID3D11DeviceContext)>,
    ) -> Result<Self, EncodeError> {
        if config.quality_mode == QualityMode::Pristine && !backend.supports_pristine_444() {
            return Err(EncodeError::BackendUnavailable {
                backend,
                reason: "backend does not support Pristine 4:4:4 mode".to_string(),
            });
        }

        let c_name = CString::new(backend.ffmpeg_name())
            .map_err(|e| EncodeError::InvalidConfig(e.to_string()))?;
        let av_codec = unsafe { (ff.avcodec_find_encoder_by_name)(c_name.as_ptr()) };
        if av_codec.is_null() {
            return Err(EncodeError::BackendUnavailable {
                backend,
                reason: format!(
                    "FFmpeg encoder '{}' not present in DLL",
                    backend.ffmpeg_name()
                ),
            });
        }

        let (device, context) =
            select_d3d11_device_for_backend(backend, config.adapter_luid, capture_device)?;

        let fps_u32 = config.target_fps.round().clamp(1.0, 480.0) as u32;
        let vp = D3d11VideoProcessor::new(
            device.clone(),
            context,
            config.width,
            config.height,
            fps_u32,
        )?;

        let input_mode = match config.quality_mode {
            QualityMode::Standard
                if matches!(
                    backend,
                    EncoderBackend::LibVpxVp9 | EncoderBackend::LibSvtAv1
                ) =>
            {
                FrameInputMode::CpuYuv420p
            }
            QualityMode::Standard if backend.supports_d3d11_zero_copy(config.quality_mode) => {
                FrameInputMode::D3d11ZeroCopyNv12
            }
            QualityMode::Standard => FrameInputMode::CpuNv12,
            QualityMode::Pristine => FrameInputMode::CpuYuv444p,
        };

        let cfr_fps = config.cfr_fps.filter(|&fps| fps > 0);
        let input_time_base = match cfr_fps {
            Some(fps) => AVRational {
                num: 1,
                den: fps as c_int,
            },
            None => MICROSECOND_TIME_BASE,
        };
        let gop_frames = compute_gop_frames(
            cfr_fps.map_or(config.target_fps, f64::from),
            config.gop_seconds,
        );

        let mut enc = Self {
            ff,
            backend,
            codec: backend.codec(),
            chroma: config.quality_mode.chroma(),
            input_mode,
            width: config.width,
            height: config.height,
            gop_us: compute_gop_us(config.gop_seconds),
            gop_frames,
            input_time_base,
            cfr_fps,
            fragmented: config.fragmented,
            vp,
            upload_bgra_tex: None,
            hw_device_ctx: ptr::null_mut(),
            hw_frames_ctx: ptr::null_mut(),
            codec_ctx: ptr::null_mut(),
            bsf_ctx: ptr::null_mut(),
            fmt_ctx: ptr::null_mut(),
            stream: ptr::null_mut(),
            stream_index: 0,
            frame: ptr::null_mut(),
            pkt: ptr::null_mut(),
            filtered_pkt: ptr::null_mut(),
            audio: None,
            header_written: false,
            finished: false,
            frames_encoded: 0,
            keyframes_written: 0,
            fragments_flushed: 0,
            unflushed_packets: 0,
            bytes_written: 0,
            zero_copy_d3d11: input_mode == FrameInputMode::D3d11ZeroCopyNv12,
            last_pts_us: None,
            last_kf_pts_us: None,
        };

        enc.init_pipeline(av_codec, config, &device)?;
        Ok(enc)
    }

    fn init_pipeline(
        &mut self,
        av_codec: *const crate::ffmpeg_ffi::AVCodec,
        config: &EncodeConfig,
        device: &ID3D11Device,
    ) -> Result<(), EncodeError> {
        let ff = self.ff;
        unsafe {
            self.codec_ctx = (ff.avcodec_alloc_context3)(av_codec);
            if self.codec_ctx.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "avcodec_alloc_context3",
                    code: -12,
                    message: "out of memory".into(),
                });
            }

            let ctx_ptr = self.codec_ctx.cast::<c_void>();
            let framerate = match self.cfr_fps {
                Some(fps) => AVRational {
                    num: fps as c_int,
                    den: 1,
                },
                None => AVRational {
                    num: (config.target_fps * 1000.0)
                        .round()
                        .clamp(1000.0, 480_000.0) as c_int,
                    den: 1000,
                },
            };
            let gop_frames = self.gop_frames as c_int;
            let max_rate = compute_bitrate_ceiling_bps(
                config.width,
                config.height,
                self.cfr_fps.map_or(config.target_fps, f64::from),
                config.quality_mode,
            );

            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_WIDTH, config.width as c_int);
            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_HEIGHT, config.height as c_int);
            write_field::<AVRational>(ctx_ptr, offsets::AVCODECCTX_TIME_BASE, self.input_time_base);
            write_field::<AVRational>(ctx_ptr, offsets::AVCODECCTX_FRAMERATE, framerate);
            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_GOP_SIZE, gop_frames);
            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_MAX_B_FRAMES, 0);
            write_field::<i64>(ctx_ptr, offsets::AVCODECCTX_BIT_RATE, 0);
            if self.codec != CodecKind::Vp9 {
                write_field::<i64>(ctx_ptr, offsets::AVCODECCTX_RC_MAX_RATE, max_rate);
                write_field::<c_int>(
                    ctx_ptr,
                    offsets::AVCODECCTX_RC_BUFFER_SIZE,
                    (max_rate / 2).min(i64::from(c_int::MAX)) as c_int,
                );
            }

            write_field::<c_int>(
                ctx_ptr,
                offsets::AVCODECCTX_COLOR_PRIMARIES,
                AVCOL_PRI_BT709,
            );
            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_COLOR_TRC, AVCOL_TRC_BT709);
            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_COLORSPACE, AVCOL_SPC_BT709);
            write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_COLOR_RANGE, AVCOL_RANGE_MPEG);

            let prev_flags: c_int = read_field(ctx_ptr, offsets::AVCODECCTX_FLAGS);
            write_field::<c_int>(
                ctx_ptr,
                offsets::AVCODECCTX_FLAGS,
                prev_flags | AV_CODEC_FLAG_GLOBAL_HEADER,
            );

            match self.input_mode {
                FrameInputMode::D3d11ZeroCopyNv12 => {
                    self.init_d3d11_hwframes(device)?;
                    write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_PIX_FMT, AV_PIX_FMT_D3D11);
                    let frames_ref = (ff.av_buffer_ref)(self.hw_frames_ctx);
                    let dev_ref = (ff.av_buffer_ref)(self.hw_device_ctx);
                    write_field::<*mut AVBufferRef>(
                        ctx_ptr,
                        offsets::AVCODECCTX_HW_FRAMES_CTX,
                        frames_ref,
                    );
                    write_field::<*mut AVBufferRef>(
                        ctx_ptr,
                        offsets::AVCODECCTX_HW_DEVICE_CTX,
                        dev_ref,
                    );
                }
                FrameInputMode::CpuNv12 => {
                    write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_PIX_FMT, AV_PIX_FMT_NV12);
                }
                FrameInputMode::CpuYuv420p => {
                    write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_PIX_FMT, AV_PIX_FMT_YUV420P);
                }
                FrameInputMode::CpuYuv444p => {
                    write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_PIX_FMT, AV_PIX_FMT_YUV444P);
                }
            }

            let mut codec_opts: *mut AVDictionary = ptr::null_mut();
            let cq = config.effective_cq();
            configure_backend_options(
                ff,
                &mut codec_opts,
                self.backend,
                config.quality_mode,
                cq,
                config.offline_quality,
            )?;

            let open_ret = (ff.avcodec_open2)(self.codec_ctx, av_codec, &mut codec_opts);
            (ff.av_dict_free)(&mut codec_opts);
            if open_ret < 0 {
                return Err(EncodeError::BackendUnavailable {
                    backend: self.backend,
                    reason: format!("avcodec_open2 failed: {}", ff.err_string(open_ret)),
                });
            }

            self.init_vui_bsf()?;

            if let Some(parent) = config.output_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| EncodeError::Io(format!("create_dir_all: {e}")))?;
                }
            }

            let out_path_str = config
                .output_path
                .to_str()
                .ok_or_else(|| EncodeError::InvalidConfig("non-UTF8 output path".into()))?;
            let c_path = CString::new(out_path_str)
                .map_err(|e| EncodeError::InvalidConfig(e.to_string()))?;
            let c_fmt = CString::new(config.container.as_ffmpeg_format()).unwrap();

            let ret = (ff.avformat_alloc_output_context2)(
                &mut self.fmt_ctx,
                ptr::null(),
                c_fmt.as_ptr(),
                c_path.as_ptr(),
            );
            ff.check("avformat_alloc_output_context2", ret)?;
            if self.fmt_ctx.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "avformat_alloc_output_context2",
                    code: -1,
                    message: "null AVFormatContext".into(),
                });
            }

            self.stream = (ff.avformat_new_stream)(self.fmt_ctx, ptr::null());
            if self.stream.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "avformat_new_stream",
                    code: -12,
                    message: "failed to allocate output stream".into(),
                });
            }

            let stream_ptr = self.stream.cast::<c_void>();
            self.stream_index = read_field::<c_int>(stream_ptr, offsets::AVSTREAM_INDEX);
            write_field::<AVRational>(
                stream_ptr,
                offsets::AVSTREAM_TIME_BASE,
                self.input_time_base,
            );
            write_field::<AVRational>(stream_ptr, offsets::AVSTREAM_AVG_FRAME_RATE, framerate);

            let stream_par: *mut AVCodecParameters =
                read_field(stream_ptr, offsets::AVSTREAM_CODECPAR);
            if !self.bsf_ctx.is_null() {
                let bsf_par_out: *const AVCodecParameters =
                    read_field(self.bsf_ctx.cast::<c_void>(), offsets::AVBSFCTX_PAR_OUT);
                let ret = (ff.avcodec_parameters_copy)(stream_par, bsf_par_out);
                ff.check("avcodec_parameters_copy(bsf->stream)", ret)?;
            } else {
                let ret = (ff.avcodec_parameters_from_context)(stream_par, self.codec_ctx);
                ff.check("avcodec_parameters_from_context(stream)", ret)?;
            }

            if let Some(audio_cfg) = config.audio {
                self.init_audio_stream(config.container, audio_cfg)?;
            }

            let fmt_ptr = self.fmt_ctx.cast::<c_void>();
            let oformat: *const AVOutputFormat = read_field(fmt_ptr, offsets::AVFORMATCTX_OFORMAT);
            let ofmt_flags: c_int = if oformat.is_null() {
                0
            } else {
                read_field(oformat.cast::<c_void>(), offsets::AVOUTPUTFORMAT_FLAGS)
            };
            if (ofmt_flags & AVFMT_NOFILE) == 0 {
                let pb_slot = fmt_ptr
                    .cast::<u8>()
                    .add(offsets::AVFORMATCTX_PB)
                    .cast::<*mut AVIOContext>();
                let ret = (ff.avio_open)(pb_slot, c_path.as_ptr(), AVIO_FLAG_WRITE);
                ff.check("avio_open", ret)?;
            }

            let mut mux_opts: *mut AVDictionary = ptr::null_mut();
            if config.container == ContainerFormat::Mp4 {
                let movflags = if self.fragmented {
                    "frag_keyframe+empty_moov+default_base_moof"
                } else {
                    "+faststart"
                };
                ff.dict_set(&mut mux_opts, "movflags", movflags)?;
            }
            let hdr_ret = (ff.avformat_write_header)(self.fmt_ctx, &mut mux_opts);
            (ff.av_dict_free)(&mut mux_opts);
            ff.check("avformat_write_header", hdr_ret)?;
            self.header_written = true;

            let pb: *mut AVIOContext =
                read_field(self.fmt_ctx.cast::<c_void>(), offsets::AVFORMATCTX_PB);
            if !pb.is_null() {
                (ff.avio_flush)(pb);
            }

            self.frame = (ff.av_frame_alloc)();
            self.pkt = (ff.av_packet_alloc)();
            self.filtered_pkt = (ff.av_packet_alloc)();
            if self.frame.is_null() || self.pkt.is_null() || self.filtered_pkt.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "av_frame_alloc/av_packet_alloc",
                    code: -12,
                    message: "allocation failed".into(),
                });
            }

            if self.input_mode != FrameInputMode::D3d11ZeroCopyNv12 {
                let frame_ptr = self.frame.cast::<c_void>();
                let pix_fmt = match self.input_mode {
                    FrameInputMode::CpuNv12 => AV_PIX_FMT_NV12,
                    FrameInputMode::CpuYuv420p => AV_PIX_FMT_YUV420P,
                    FrameInputMode::CpuYuv444p => AV_PIX_FMT_YUV444P,
                    FrameInputMode::D3d11ZeroCopyNv12 => unreachable!(),
                };
                write_field::<c_int>(frame_ptr, offsets::AVFRAME_FORMAT, pix_fmt);
                write_field::<c_int>(frame_ptr, offsets::AVFRAME_WIDTH, self.width as c_int);
                write_field::<c_int>(frame_ptr, offsets::AVFRAME_HEIGHT, self.height as c_int);
                let ret = (ff.av_frame_get_buffer)(self.frame, 32);
                ff.check("av_frame_get_buffer", ret)?;
            }
        }

        Ok(())
    }

    unsafe fn init_d3d11_hwframes(&mut self, device: &ID3D11Device) -> Result<(), EncodeError> {
        let ff = self.ff;
        self.hw_device_ctx = (ff.av_hwdevice_ctx_alloc)(AV_HWDEVICE_TYPE_D3D11VA);
        if self.hw_device_ctx.is_null() {
            return Err(EncodeError::Ffmpeg {
                op: "av_hwdevice_ctx_alloc",
                code: -12,
                message: "failed to allocate D3D11VA device context".into(),
            });
        }

        let dev_ctx_data: *mut c_void = read_field(
            self.hw_device_ctx.cast::<c_void>(),
            offsets::AVBUFFERREF_DATA,
        );
        let hwctx: *mut c_void = read_field(dev_ctx_data, offsets::AVHWDEVICECTX_HWCTX);

        let raw_device = device.clone().into_raw();
        write_field::<*mut c_void>(hwctx, offsets::AVD3D11VADEVICECTX_DEVICE, raw_device);

        let ret = (ff.av_hwdevice_ctx_init)(self.hw_device_ctx);
        ff.check("av_hwdevice_ctx_init", ret)?;

        self.hw_frames_ctx = (ff.av_hwframe_ctx_alloc)(self.hw_device_ctx);
        if self.hw_frames_ctx.is_null() {
            return Err(EncodeError::Ffmpeg {
                op: "av_hwframe_ctx_alloc",
                code: -12,
                message: "failed to allocate D3D11VA frames context".into(),
            });
        }

        let frames_ctx_data: *mut c_void = read_field(
            self.hw_frames_ctx.cast::<c_void>(),
            offsets::AVBUFFERREF_DATA,
        );
        write_field::<c_int>(
            frames_ctx_data,
            offsets::AVHWFRAMESCTX_FORMAT,
            AV_PIX_FMT_D3D11,
        );
        write_field::<c_int>(
            frames_ctx_data,
            offsets::AVHWFRAMESCTX_SW_FORMAT,
            AV_PIX_FMT_NV12,
        );
        write_field::<c_int>(
            frames_ctx_data,
            offsets::AVHWFRAMESCTX_WIDTH,
            self.width as c_int,
        );
        write_field::<c_int>(
            frames_ctx_data,
            offsets::AVHWFRAMESCTX_HEIGHT,
            self.height as c_int,
        );
        write_field::<c_int>(
            frames_ctx_data,
            offsets::AVHWFRAMESCTX_INITIAL_POOL_SIZE,
            D3D11_HWFRAMES_POOL_SIZE,
        );

        let d3d_frames_hwctx: *mut c_void =
            read_field(frames_ctx_data, offsets::AVHWFRAMESCTX_HWCTX);
        let bind_flags = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
        write_field::<u32>(
            d3d_frames_hwctx,
            offsets::AVD3D11VAFRAMESCTX_BIND_FLAGS,
            bind_flags,
        );

        let ret = (ff.av_hwframe_ctx_init)(self.hw_frames_ctx);
        ff.check("av_hwframe_ctx_init", ret)?;
        Ok(())
    }

    unsafe fn init_vui_bsf(&mut self) -> Result<(), EncodeError> {
        let ff = self.ff;
        let bsf_name = match self.codec {
            CodecKind::Hevc => "hevc_metadata",
            CodecKind::Av1 => "av1_metadata",
            CodecKind::H264 => "h264_metadata",
            CodecKind::Vp9 => "vp9_metadata",
        };
        let c_bsf = CString::new(bsf_name).unwrap();
        let filter = (ff.av_bsf_get_by_name)(c_bsf.as_ptr());
        if filter.is_null() {
            return Ok(());
        }

        let ret = (ff.av_bsf_alloc)(filter, &mut self.bsf_ctx);
        ff.check("av_bsf_alloc", ret)?;

        let bsf_ptr = self.bsf_ctx.cast::<c_void>();
        let par_in: *mut AVCodecParameters = read_field(bsf_ptr, offsets::AVBSFCTX_PAR_IN);
        let ret = (ff.avcodec_parameters_from_context)(par_in, self.codec_ctx);
        ff.check("avcodec_parameters_from_context(bsf)", ret)?;
        write_field::<AVRational>(
            bsf_ptr,
            offsets::AVBSFCTX_TIME_BASE_IN,
            self.input_time_base,
        );

        let priv_data: *mut c_void = read_field(bsf_ptr, offsets::AVBSFCTX_PRIV_DATA);
        match self.codec {
            CodecKind::Hevc | CodecKind::H264 => {
                ff.opt_set(priv_data, "colour_primaries", "1", 0)?;
                ff.opt_set(priv_data, "transfer_characteristics", "1", 0)?;
                ff.opt_set(priv_data, "matrix_coefficients", "1", 0)?;
                ff.opt_set(priv_data, "video_full_range_flag", "0", 0)?;
            }
            CodecKind::Av1 => {
                ff.opt_set(priv_data, "color_primaries", "1", 0)?;
                ff.opt_set(priv_data, "transfer_characteristics", "1", 0)?;
                ff.opt_set(priv_data, "matrix_coefficients", "1", 0)?;
                ff.opt_set(priv_data, "color_range", "tv", 0)?;
            }
            CodecKind::Vp9 => {
                ff.opt_set(priv_data, "color_space", "bt709", 0)?;
                ff.opt_set(priv_data, "color_range", "tv", 0)?;
            }
        }

        let ret = (ff.av_bsf_init)(self.bsf_ctx);
        ff.check("av_bsf_init", ret)?;
        Ok(())
    }

    unsafe fn init_audio_stream(
        &mut self,
        container: ContainerFormat,
        audio_cfg: AudioMuxConfig,
    ) -> Result<(), EncodeError> {
        let ff = self.ff;
        if audio_cfg.sample_rate == 0 || audio_cfg.channels == 0 || audio_cfg.channels > 2 {
            return Err(EncodeError::InvalidConfig(format!(
                "unsupported mux audio config: {} Hz / {} ch",
                audio_cfg.sample_rate, audio_cfg.channels
            )));
        }

        let (codec_name, sample_fmt, fallback_frame_size) = match container {
            ContainerFormat::Mp4 => ("aac", AV_SAMPLE_FMT_FLTP, 1024usize),
            ContainerFormat::Webm => ("libopus", AV_SAMPLE_FMT_FLT, 960usize),
        };
        let c_name = CString::new(codec_name).unwrap();
        let codec = (ff.avcodec_find_encoder_by_name)(c_name.as_ptr());
        if codec.is_null() {
            return Err(EncodeError::NoWorkingEncoder(format!(
                "FFmpeg audio encoder '{codec_name}' not found"
            )));
        }

        let codec_ctx = (ff.avcodec_alloc_context3)(codec);
        if codec_ctx.is_null() {
            return Err(EncodeError::Ffmpeg {
                op: "avcodec_alloc_context3(audio)",
                code: -12,
                message: "failed to allocate audio AVCodecContext".into(),
            });
        }

        let mut ch_layout = AVChannelLayout::default();
        (ff.av_channel_layout_default)(&mut ch_layout, c_int::from(audio_cfg.channels));

        self.audio = Some(MuxAudioState {
            codec_ctx,
            stream: ptr::null_mut(),
            stream_index: -1,
            frame: ptr::null_mut(),
            pkt: ptr::null_mut(),
            ch_layout,
            sample_fmt,
            sample_rate: audio_cfg.sample_rate,
            channels: audio_cfg.channels,
            frame_size: fallback_frame_size,
            next_pts: 0,
            fifo: Vec::new(),
            fifo_read_idx: 0,
        });

        let ctx_ptr = codec_ctx.cast::<c_void>();
        write_field::<c_int>(
            ctx_ptr,
            offsets::AVCODECCTX_SAMPLE_RATE,
            audio_cfg.sample_rate as c_int,
        );
        write_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_SAMPLE_FMT, sample_fmt);
        write_field::<i64>(
            ctx_ptr,
            offsets::AVCODECCTX_BIT_RATE,
            i64::from(audio_cfg.bitrate_bps),
        );
        write_field::<AVRational>(
            ctx_ptr,
            offsets::AVCODECCTX_TIME_BASE,
            AVRational {
                num: 1,
                den: audio_cfg.sample_rate as c_int,
            },
        );
        let prev_flags = read_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_FLAGS);
        write_field::<c_int>(
            ctx_ptr,
            offsets::AVCODECCTX_FLAGS,
            prev_flags | AV_CODEC_FLAG_GLOBAL_HEADER,
        );

        let ctx_ch_ptr = ctx_ptr
            .cast::<u8>()
            .add(offsets::AVCODECCTX_CH_LAYOUT)
            .cast::<AVChannelLayout>();
        ff.check(
            "av_channel_layout_copy(audio_codec_ctx)",
            (ff.av_channel_layout_copy)(ctx_ch_ptr, &self.audio.as_ref().unwrap().ch_layout),
        )?;

        if codec_name == "libopus" {
            let priv_data = read_field::<*mut c_void>(ctx_ptr, offsets::AVCODECCTX_PRIV_DATA);
            if !priv_data.is_null() {
                let _ = ff.opt_set(priv_data, "application", "audio", 0);
                let _ = ff.opt_set(priv_data, "vbr", "on", 0);
            }
        }

        ff.check(
            "avcodec_open2(audio)",
            (ff.avcodec_open2)(codec_ctx, codec, ptr::null_mut()),
        )?;

        let raw_frame_size = read_field::<c_int>(ctx_ptr, offsets::AVCODECCTX_FRAME_SIZE);
        let frame_size = if raw_frame_size > 0 {
            raw_frame_size as usize
        } else {
            fallback_frame_size
        };

        let stream = (ff.avformat_new_stream)(self.fmt_ctx, ptr::null());
        if stream.is_null() {
            return Err(EncodeError::Ffmpeg {
                op: "avformat_new_stream(audio)",
                code: -12,
                message: "failed to allocate audio output stream".into(),
            });
        }
        let stream_ptr = stream.cast::<c_void>();
        let stream_index = read_field::<c_int>(stream_ptr, offsets::AVSTREAM_INDEX);
        write_field::<AVRational>(
            stream_ptr,
            offsets::AVSTREAM_TIME_BASE,
            AVRational {
                num: 1,
                den: audio_cfg.sample_rate as c_int,
            },
        );
        let codecpar = read_field::<*mut AVCodecParameters>(stream_ptr, offsets::AVSTREAM_CODECPAR);
        ff.check(
            "avcodec_parameters_from_context(audio)",
            (ff.avcodec_parameters_from_context)(codecpar, codec_ctx),
        )?;

        let frame = (ff.av_frame_alloc)();
        let pkt = (ff.av_packet_alloc)();
        if frame.is_null() || pkt.is_null() {
            if !frame.is_null() {
                let mut f = frame;
                (ff.av_frame_free)(&mut f);
            }
            if !pkt.is_null() {
                let mut p = pkt;
                (ff.av_packet_free)(&mut p);
            }
            return Err(EncodeError::Ffmpeg {
                op: "av_frame_alloc/av_packet_alloc(audio)",
                code: -12,
                message: "failed to allocate audio frame or packet".into(),
            });
        }

        let audio = self.audio.as_mut().unwrap();
        audio.stream = stream;
        audio.stream_index = stream_index;
        audio.frame = frame;
        audio.pkt = pkt;
        audio.frame_size = frame_size;
        audio.fifo = Vec::with_capacity(frame_size * usize::from(audio_cfg.channels) * 4);
        Ok(())
    }

    fn drain_full_audio_frames(&mut self) -> Result<(), EncodeError> {
        loop {
            let Some(audio) = self.audio.as_ref() else {
                return Ok(());
            };
            if audio.available_frames() < audio.frame_size {
                break;
            }
            let frame_size = audio.frame_size;
            self.encode_audio_fifo_chunk(frame_size)?;
        }
        if let Some(audio) = self.audio.as_mut() {
            audio.compact_fifo_if_needed();
        }
        Ok(())
    }

    fn encode_audio_fifo_chunk(&mut self, nb_samples: usize) -> Result<(), EncodeError> {
        let ff = self.ff;
        let audio = self.audio.as_mut().unwrap();
        let ch = usize::from(audio.channels);
        let start = audio.fifo_read_idx;
        let end = start + nb_samples * ch;
        debug_assert!(end <= audio.fifo.len());

        unsafe {
            (ff.av_frame_unref)(audio.frame);
            let fptr = audio.frame.cast::<c_void>();
            write_field::<c_int>(fptr, offsets::AVFRAME_NB_SAMPLES, nb_samples as c_int);
            write_field::<c_int>(fptr, offsets::AVFRAME_FORMAT, audio.sample_fmt);
            write_field::<c_int>(
                fptr,
                offsets::AVFRAME_SAMPLE_RATE,
                audio.sample_rate as c_int,
            );
            let frame_ch_ptr = fptr
                .cast::<u8>()
                .add(offsets::AVFRAME_CH_LAYOUT)
                .cast::<AVChannelLayout>();
            ff.check(
                "av_channel_layout_copy(audio_frame)",
                (ff.av_channel_layout_copy)(frame_ch_ptr, &audio.ch_layout),
            )?;
            ff.check(
                "av_frame_get_buffer(audio)",
                (ff.av_frame_get_buffer)(audio.frame, 0),
            )?;
            ff.check(
                "av_frame_make_writable(audio)",
                (ff.av_frame_make_writable)(audio.frame),
            )?;

            let data: [*mut u8; 8] = read_field(fptr, offsets::AVFRAME_DATA);
            let src = &audio.fifo[start..end];
            if audio.sample_fmt == AV_SAMPLE_FMT_FLTP {
                for c in 0..ch {
                    let plane = std::slice::from_raw_parts_mut(data[c].cast::<f32>(), nb_samples);
                    for (i, dst_sample) in plane.iter_mut().enumerate() {
                        *dst_sample = src[i * ch + c];
                    }
                }
            } else {
                let dst = std::slice::from_raw_parts_mut(data[0].cast::<f32>(), nb_samples * ch);
                dst.copy_from_slice(src);
            }

            write_field::<i64>(fptr, offsets::AVFRAME_PTS, audio.next_pts);
            audio.next_pts += nb_samples as i64;
            ff.check(
                "avcodec_send_frame(audio)",
                (ff.avcodec_send_frame)(audio.codec_ctx, audio.frame),
            )?;
        }

        audio.fifo_read_idx = end;
        self.drain_audio_packets()
    }

    fn drain_audio_packets(&mut self) -> Result<(), EncodeError> {
        let ff = self.ff;
        let Some(audio) = self.audio.as_mut() else {
            return Ok(());
        };
        unsafe {
            let codec_tb = read_field::<AVRational>(
                audio.codec_ctx.cast::<c_void>(),
                offsets::AVCODECCTX_TIME_BASE,
            );
            let stream_tb = read_field::<AVRational>(
                audio.stream.cast::<c_void>(),
                offsets::AVSTREAM_TIME_BASE,
            );
            loop {
                let ret = (ff.avcodec_receive_packet)(audio.codec_ctx, audio.pkt);
                if ret == AVERROR_EAGAIN || ret == AVERROR_EOF {
                    break;
                }
                ff.check("avcodec_receive_packet(audio)", ret)?;
                (ff.av_packet_rescale_ts)(audio.pkt, codec_tb, stream_tb);
                let pkt_ptr = audio.pkt.cast::<c_void>();
                write_field::<c_int>(pkt_ptr, offsets::AVPACKET_STREAM_INDEX, audio.stream_index);
                let pkt_size: c_int = read_field(pkt_ptr, offsets::AVPACKET_SIZE);
                let wret = (ff.av_interleaved_write_frame)(self.fmt_ctx, audio.pkt);
                (ff.av_packet_unref)(audio.pkt);
                ff.check("av_interleaved_write_frame(audio)", wret)?;
                if pkt_size > 0 {
                    self.bytes_written = self.bytes_written.saturating_add(pkt_size as u64);
                }
            }
        }
        Ok(())
    }

    fn flush_audio(&mut self) -> Result<(), EncodeError> {
        if self.audio.is_none() {
            return Ok(());
        }
        self.drain_full_audio_frames()?;
        let tail = self
            .audio
            .as_ref()
            .map_or(0, MuxAudioState::available_frames);
        if tail > 0 {
            self.encode_audio_fifo_chunk(tail)?;
        }
        if let Some(audio) = self.audio.as_mut() {
            audio.fifo.clear();
            audio.fifo_read_idx = 0;
            let codec_ctx = audio.codec_ctx;
            unsafe {
                let ret = (self.ff.avcodec_send_frame)(codec_ctx, ptr::null());
                if ret != AVERROR_EOF {
                    self.ff.check("avcodec_send_frame(audio_flush)", ret)?;
                }
            }
        }
        self.drain_audio_packets()
    }

    unsafe fn drain_packets(&mut self, flush_bsf: bool) -> Result<(), EncodeError> {
        let ff = self.ff;
        loop {
            let ret = (ff.avcodec_receive_packet)(self.codec_ctx, self.pkt);
            if ret == AVERROR_EAGAIN || ret == AVERROR_EOF {
                break;
            }
            ff.check("avcodec_receive_packet", ret)?;

            if !self.bsf_ctx.is_null() {
                let sret = (ff.av_bsf_send_packet)(self.bsf_ctx, self.pkt);
                ff.check("av_bsf_send_packet", sret)?;
                self.drain_bsf_packets()?;
            } else {
                self.write_packet_to_muxer(self.pkt, self.input_time_base)?;
            }
        }

        if flush_bsf && !self.bsf_ctx.is_null() {
            let sret = (ff.av_bsf_send_packet)(self.bsf_ctx, ptr::null_mut());
            if sret != AVERROR_EOF {
                ff.check("av_bsf_send_packet(flush)", sret)?;
            }
            self.drain_bsf_packets()?;
        }

        Ok(())
    }

    unsafe fn drain_bsf_packets(&mut self) -> Result<(), EncodeError> {
        let ff = self.ff;
        let bsf_tb_out: AVRational = read_field(
            self.bsf_ctx.cast::<c_void>(),
            offsets::AVBSFCTX_TIME_BASE_OUT,
        );
        loop {
            let ret = (ff.av_bsf_receive_packet)(self.bsf_ctx, self.filtered_pkt);
            if ret == AVERROR_EAGAIN || ret == AVERROR_EOF {
                break;
            }
            ff.check("av_bsf_receive_packet", ret)?;
            self.write_packet_to_muxer(self.filtered_pkt, bsf_tb_out)?;
        }
        Ok(())
    }

    unsafe fn write_packet_to_muxer(
        &mut self,
        pkt: *mut AVPacket,
        src_tb: AVRational,
    ) -> Result<(), EncodeError> {
        let ff = self.ff;
        let pkt_ptr = pkt.cast::<c_void>();
        let stream_tb: AVRational =
            read_field(self.stream.cast::<c_void>(), offsets::AVSTREAM_TIME_BASE);
        let pkt_size: c_int = read_field(pkt_ptr, offsets::AVPACKET_SIZE);
        let pkt_flags: c_int = read_field(pkt_ptr, offsets::AVPACKET_FLAGS);
        let is_key = (pkt_flags & AV_PKT_FLAG_KEY) != 0;

        if self.cfr_fps.is_some() {
            let dur: i64 = read_field(pkt_ptr, offsets::AVPACKET_DURATION);
            if dur <= 0 {
                write_field::<i64>(pkt_ptr, offsets::AVPACKET_DURATION, 1);
            }
        }

        (ff.av_packet_rescale_ts)(pkt, src_tb, stream_tb);
        write_field::<c_int>(pkt_ptr, offsets::AVPACKET_STREAM_INDEX, self.stream_index);

        let ret = (ff.av_interleaved_write_frame)(self.fmt_ctx, pkt);
        (ff.av_packet_unref)(pkt);
        ff.check("av_interleaved_write_frame", ret)?;

        if pkt_size > 0 {
            self.bytes_written = self.bytes_written.saturating_add(pkt_size as u64);
        }
        if is_key {
            if self.unflushed_packets > 0 {
                self.fragments_flushed = self.fragments_flushed.saturating_add(1);
                let pb: *mut AVIOContext =
                    read_field(self.fmt_ctx.cast::<c_void>(), offsets::AVFORMATCTX_PB);
                if !pb.is_null() {
                    (ff.avio_flush)(pb);
                }
            }
            self.keyframes_written = self.keyframes_written.saturating_add(1);
            self.unflushed_packets = 1;
        } else {
            self.unflushed_packets = self.unflushed_packets.saturating_add(1);
        }
        Ok(())
    }
}

impl VideoEncoder for FfmpegVideoEncoder {
    type InputFrame = ID3D11Texture2D;

    fn codec(&self) -> CodecKind {
        self.codec
    }

    fn chroma(&self) -> ChromaFormat {
        self.chroma
    }

    fn backend(&self) -> EncoderBackend {
        self.backend
    }

    fn encode_frame(&mut self, frame: &Self::InputFrame, pts_us: u64) -> Result<(), EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }

        let monotonic_pts = match self.last_pts_us {
            Some(prev) if pts_us <= prev => prev.saturating_add(1),
            _ => pts_us,
        };

        let force_keyframe = if self.cfr_fps.is_some() {
            let gop = u64::from(self.gop_frames.max(1));
            self.frames_encoded.is_multiple_of(gop)
        } else {
            match self.last_kf_pts_us {
                None => true,
                Some(last_kf) => monotonic_pts.saturating_sub(last_kf) >= self.gop_us,
            }
        };

        let ff = self.ff;
        let frame_idx = self.frames_encoded as u32;

        unsafe {
            match self.input_mode {
                FrameInputMode::D3d11ZeroCopyNv12 => {
                    (ff.av_frame_unref)(self.frame);
                    let ret = (ff.av_hwframe_get_buffer)(self.hw_frames_ctx, self.frame, 0);
                    ff.check("av_hwframe_get_buffer", ret)?;

                    let frame_ptr = self.frame.cast::<c_void>();
                    let data: [*mut c_void; 8] = read_field(frame_ptr, offsets::AVFRAME_DATA);
                    let dst_tex_raw = data[0];
                    let slice_idx = data[1] as isize as u32;
                    if dst_tex_raw.is_null() {
                        return Err(EncodeError::D3d11(
                            "AVFrame.data[0] returned null D3D11 texture".into(),
                        ));
                    }

                    let dst_tex: ManuallyDrop<ID3D11Texture2D> =
                        ManuallyDrop::new(ID3D11Texture2D::from_raw(dst_tex_raw));
                    let was_zero_copy = self
                        .vp
                        .convert_bgra_to_nv12_slice(frame, &dst_tex, slice_idx, frame_idx)?;
                    self.zero_copy_d3d11 = self.zero_copy_d3d11 && was_zero_copy;
                }
                FrameInputMode::CpuNv12 => {
                    let ret = (ff.av_frame_make_writable)(self.frame);
                    ff.check("av_frame_make_writable", ret)?;

                    let frame_ptr = self.frame.cast::<c_void>();
                    let data: [*mut u8; 8] = read_field(frame_ptr, offsets::AVFRAME_DATA);
                    let linesize: [c_int; 8] = read_field(frame_ptr, offsets::AVFRAME_LINESIZE);
                    self.vp.convert_bgra_to_nv12_cpu(
                        frame,
                        data[0],
                        linesize[0] as usize,
                        data[1],
                        linesize[1] as usize,
                        frame_idx,
                    )?;
                }
                FrameInputMode::CpuYuv420p => {
                    let ret = (ff.av_frame_make_writable)(self.frame);
                    ff.check("av_frame_make_writable", ret)?;

                    let frame_ptr = self.frame.cast::<c_void>();
                    let data: [*mut u8; 8] = read_field(frame_ptr, offsets::AVFRAME_DATA);
                    let linesize: [c_int; 8] = read_field(frame_ptr, offsets::AVFRAME_LINESIZE);
                    self.vp.convert_bgra_to_yuv420p_cpu(
                        frame,
                        data[0],
                        linesize[0] as usize,
                        data[1],
                        linesize[1] as usize,
                        data[2],
                        linesize[2] as usize,
                        frame_idx,
                    )?;
                }
                FrameInputMode::CpuYuv444p => {
                    let ret = (ff.av_frame_make_writable)(self.frame);
                    ff.check("av_frame_make_writable", ret)?;

                    let frame_ptr = self.frame.cast::<c_void>();
                    let data: [*mut u8; 8] = read_field(frame_ptr, offsets::AVFRAME_DATA);
                    let linesize: [c_int; 8] = read_field(frame_ptr, offsets::AVFRAME_LINESIZE);
                    self.vp.convert_bgra_to_yuv444p_cpu(
                        frame,
                        data[0],
                        linesize[0] as usize,
                        data[1],
                        linesize[1] as usize,
                        data[2],
                        linesize[2] as usize,
                    )?;
                }
            }

            let frame_ptr = self.frame.cast::<c_void>();
            write_field::<i64>(frame_ptr, offsets::AVFRAME_PTS, monotonic_pts as i64);
            write_field::<c_int>(
                frame_ptr,
                offsets::AVFRAME_PICT_TYPE,
                if force_keyframe {
                    AV_PICTURE_TYPE_I
                } else {
                    AV_PICTURE_TYPE_NONE
                },
            );
            write_field::<c_int>(frame_ptr, offsets::AVFRAME_COLOR_RANGE, AVCOL_RANGE_MPEG);
            write_field::<c_int>(frame_ptr, offsets::AVFRAME_COLOR_PRIMARIES, AVCOL_PRI_BT709);
            write_field::<c_int>(frame_ptr, offsets::AVFRAME_COLOR_TRC, AVCOL_TRC_BT709);
            write_field::<c_int>(frame_ptr, offsets::AVFRAME_COLORSPACE, AVCOL_SPC_BT709);

            let ret = (ff.avcodec_send_frame)(self.codec_ctx, self.frame);
            ff.check("avcodec_send_frame", ret)?;
            self.drain_packets(false)?;
        }

        self.frames_encoded += 1;
        self.last_pts_us = Some(monotonic_pts);
        if force_keyframe {
            self.last_kf_pts_us = Some(monotonic_pts);
        }
        Ok(())
    }

    fn flush_fragment(&mut self) -> Result<(), EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        unsafe {
            if self.header_written && !self.fmt_ctx.is_null() {
                if self.unflushed_packets > 0 {
                    let iret = (self.ff.av_interleaved_write_frame)(self.fmt_ctx, ptr::null_mut());
                    self.ff.check("av_interleaved_write_frame(flush)", iret)?;

                    let wret = (self.ff.av_write_frame)(self.fmt_ctx, ptr::null_mut());
                    self.ff.check("av_write_frame(flush)", wret)?;
                    self.unflushed_packets = 0;
                    self.fragments_flushed = self.fragments_flushed.saturating_add(1);
                }
                let pb: *mut AVIOContext =
                    read_field(self.fmt_ctx.cast::<c_void>(), offsets::AVFORMATCTX_PB);
                if !pb.is_null() {
                    (self.ff.avio_flush)(pb);
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<EncodeStats, EncodeError> {
        if self.finished {
            return Ok(self.stats());
        }
        self.finished = true;

        let ff = self.ff;
        unsafe {
            if !self.codec_ctx.is_null() {
                let ret = (ff.avcodec_send_frame)(self.codec_ctx, ptr::null());
                if ret != AVERROR_EOF {
                    ff.check("avcodec_send_frame(flush)", ret)?;
                }
                self.drain_packets(true)?;
            }

            self.flush_audio()?;

            if self.header_written && !self.fmt_ctx.is_null() {
                if self.unflushed_packets > 0 {
                    self.fragments_flushed = self.fragments_flushed.saturating_add(1);
                    self.unflushed_packets = 0;
                }
                let ret = (ff.av_write_trailer)(self.fmt_ctx);
                ff.check("av_write_trailer", ret)?;
                let pb_slot = self
                    .fmt_ctx
                    .cast::<u8>()
                    .add(offsets::AVFORMATCTX_PB)
                    .cast::<*mut AVIOContext>();
                if !(*pb_slot).is_null() {
                    (ff.avio_flush)(*pb_slot);
                    let _ = (ff.avio_closep)(pb_slot);
                }
            }
        }

        Ok(self.stats())
    }

    fn stats(&self) -> EncodeStats {
        EncodeStats {
            frames_encoded: self.frames_encoded,
            keyframes_written: self.keyframes_written,
            fragments_flushed: self.fragments_flushed,
            bytes_written: self.bytes_written,
            backend: self.backend,
            codec: self.codec,
            chroma: self.chroma,
            zero_copy_d3d11: self.zero_copy_d3d11,
        }
    }
}

impl Drop for FfmpegVideoEncoder {
    fn drop(&mut self) {
        let ff = self.ff;
        unsafe {
            if !self.finished && self.header_written && !self.fmt_ctx.is_null() {
                let _ = (ff.av_write_trailer)(self.fmt_ctx);
            }
            if !self.fmt_ctx.is_null() {
                let pb_slot = self
                    .fmt_ctx
                    .cast::<u8>()
                    .add(offsets::AVFORMATCTX_PB)
                    .cast::<*mut AVIOContext>();
                if !(*pb_slot).is_null() {
                    let _ = (ff.avio_closep)(pb_slot);
                }
                (ff.avformat_free_context)(self.fmt_ctx);
                self.fmt_ctx = ptr::null_mut();
            }
            if let Some(mut audio) = self.audio.take() {
                if !audio.pkt.is_null() {
                    (ff.av_packet_free)(&mut audio.pkt);
                }
                if !audio.frame.is_null() {
                    (ff.av_frame_free)(&mut audio.frame);
                }
                if !audio.codec_ctx.is_null() {
                    (ff.avcodec_free_context)(&mut audio.codec_ctx);
                }
                (ff.av_channel_layout_uninit)(&mut audio.ch_layout);
            }
            if !self.bsf_ctx.is_null() {
                (ff.av_bsf_free)(&mut self.bsf_ctx);
            }
            if !self.filtered_pkt.is_null() {
                (ff.av_packet_free)(&mut self.filtered_pkt);
            }
            if !self.pkt.is_null() {
                (ff.av_packet_free)(&mut self.pkt);
            }
            if !self.frame.is_null() {
                (ff.av_frame_free)(&mut self.frame);
            }
            if !self.codec_ctx.is_null() {
                (ff.avcodec_free_context)(&mut self.codec_ctx);
            }
            if !self.hw_frames_ctx.is_null() {
                (ff.av_buffer_unref)(&mut self.hw_frames_ctx);
            }
            if !self.hw_device_ctx.is_null() {
                (ff.av_buffer_unref)(&mut self.hw_device_ctx);
            }
        }
    }
}

fn select_d3d11_device_for_backend(
    backend: EncoderBackend,
    adapter_luid: Option<(i32, u32)>,
    capture_device: Option<(ID3D11Device, ID3D11DeviceContext)>,
) -> Result<(ID3D11Device, ID3D11DeviceContext), EncodeError> {
    let required_vendor = match backend.vendor() {
        GpuVendor::Software => None,
        v => Some(v),
    };

    if let Some((dev, ctx)) = capture_device {
        let vendor_matches = match required_vendor {
            None => true,
            Some(req) => {
                dev.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice>()
                    .ok()
                    .and_then(|d| unsafe { d.GetAdapter() }.ok())
                    .and_then(|a| unsafe { a.GetDesc() }.ok())
                    .and_then(|desc| GpuVendor::from_pci_vendor_id(desc.VendorId))
                    == Some(req)
            }
        };
        if vendor_matches {
            return Ok((dev, ctx));
        }
    }

    let adapter = find_dxgi_adapter(adapter_luid, required_vendor);
    if required_vendor.is_some() && adapter.is_none() {
        return Err(EncodeError::BackendUnavailable {
            backend,
            reason: format!("no {:?} DXGI adapter found", backend.vendor()),
        });
    }
    create_video_d3d11_device(adapter.as_ref())
}

unsafe fn configure_backend_options(
    ff: &FfmpegLib,
    opts: &mut *mut AVDictionary,
    backend: EncoderBackend,
    mode: QualityMode,
    cq: u32,
    offline_quality: bool,
) -> Result<(), EncodeError> {
    let cq_str = cq.to_string();
    match backend {
        EncoderBackend::HevcNvenc | EncoderBackend::Av1Nvenc | EncoderBackend::H264Nvenc => {
            if offline_quality {
                ff.dict_set(opts, "preset", "p6")?;
                ff.dict_set(opts, "rc", "vbr")?;
                ff.dict_set(opts, "cq", &cq_str)?;
                ff.dict_set(opts, "multipass", "fullres")?;
                ff.dict_set(opts, "rc-lookahead", "20")?;
                ff.dict_set(opts, "forced-idr", "1")?;
                if backend == EncoderBackend::H264Nvenc && mode == QualityMode::Standard {
                    ff.dict_set(opts, "profile", "high")?;
                }
            } else {
                ff.dict_set(opts, "preset", "p4")?;
                ff.dict_set(opts, "rc", "constqp")?;
                ff.dict_set(opts, "qp", &cq_str)?;
                ff.dict_set(opts, "forced-idr", "1")?;
            }
            if backend == EncoderBackend::HevcNvenc && mode == QualityMode::Pristine {
                ff.dict_set(opts, "profile", "rext")?;
            }
        }
        EncoderBackend::HevcAmf | EncoderBackend::Av1Amf | EncoderBackend::H264Amf => {
            ff.dict_set(opts, "rc", "cqp")?;
            ff.dict_set(opts, "qp_i", &cq_str)?;
            ff.dict_set(opts, "qp_p", &cq_str)?;
            ff.dict_set(
                opts,
                "quality",
                if offline_quality {
                    "quality"
                } else {
                    "balanced"
                },
            )?;
        }
        EncoderBackend::HevcQsv | EncoderBackend::Av1Qsv | EncoderBackend::H264Qsv => {
            ff.dict_set(opts, "global_quality", &cq_str)?;
            ff.dict_set(
                opts,
                "preset",
                if offline_quality {
                    "veryslow"
                } else {
                    "medium"
                },
            )?;
        }
        EncoderBackend::LibX264 => {
            if offline_quality {
                ff.dict_set(opts, "preset", "slow")?;
                ff.dict_set(opts, "crf", &cq_str)?;
                ff.dict_set(
                    opts,
                    "profile",
                    if mode == QualityMode::Pristine {
                        "high444"
                    } else {
                        "high"
                    },
                )?;
                ff.dict_set(
                    opts,
                    "x264-params",
                    "rc-lookahead=40:colorprim=bt709:transfer=bt709:colormatrix=bt709:fullrange=off",
                )?;
            } else {
                ff.dict_set(opts, "preset", "veryfast")?;
                ff.dict_set(opts, "crf", &cq_str)?;
                ff.dict_set(opts, "tune", "zerolatency")?;
                ff.dict_set(
                    opts,
                    "x264-params",
                    "colorprim=bt709:transfer=bt709:colormatrix=bt709:fullrange=off",
                )?;
            }
        }
        EncoderBackend::LibX265 => {
            ff.dict_set(
                opts,
                "preset",
                if offline_quality { "slow" } else { "fast" },
            )?;
            ff.dict_set(opts, "crf", &cq_str)?;
            ff.dict_set(
                opts,
                "x265-params",
                if offline_quality {
                    "rc-lookahead=40:colorprim=bt709:transfer=bt709:colormatrix=bt709:range=limited"
                } else {
                    "colorprim=bt709:transfer=bt709:colormatrix=bt709:range=limited"
                },
            )?;
        }
        EncoderBackend::LibVpxVp9 => {
            ff.dict_set(opts, "crf", &cq_str)?;
            ff.dict_set(opts, "deadline", "good")?;
            ff.dict_set(opts, "cpu-used", "2")?;
            ff.dict_set(opts, "row-mt", "1")?;
            ff.dict_set(opts, "lag-in-frames", "25")?;
            ff.dict_set(opts, "auto-alt-ref", "1")?;
        }
        EncoderBackend::LibSvtAv1 => {
            ff.dict_set(opts, "preset", "6")?;
            ff.dict_set(opts, "crf", &cq_str)?;
            ff.dict_set(
                opts,
                "svtav1-params",
                "lookahead=33:color-primaries=1:transfer-characteristics=1:matrix-coefficients=1:color-range=0",
            )?;
        }
        other => {
            return Err(EncodeError::BackendUnavailable {
                backend: other,
                reason: format!("{other:?} is not supported on Windows"),
            });
        }
    }
    Ok(())
}
