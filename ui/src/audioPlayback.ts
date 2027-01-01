import type { AudioProjectSettings, PreviewAudioTrack } from "./ipc";

export interface AudioTrackSchedule {
  play: boolean;
  delaySec: number;
  offsetSec: number;
}

export function computeAudioTrackSchedule(
  playbackTimeUs: number,
  trackStartUs: number,
  bufferDurationSec: number,
): AudioTrackSchedule {
  if (bufferDurationSec <= 0) {
    return { play: false, delaySec: 0, offsetSec: 0 };
  }
  const safePlayUs = Math.max(0, playbackTimeUs);
  const safeStartUs = Math.max(0, trackStartUs);

  if (safePlayUs < safeStartUs) {
    return {
      play: true,
      delaySec: (safeStartUs - safePlayUs) / 1_000_000,
      offsetSec: 0,
    };
  }
  const offsetSec = (safePlayUs - safeStartUs) / 1_000_000;
  if (offsetSec >= bufferDurationSec) {
    return { play: false, delaySec: 0, offsetSec };
  }
  return { play: true, delaySec: 0, offsetSec };
}

interface LoadedAudioTrack {
  meta: PreviewAudioTrack;
  buffer: AudioBuffer;
  gain: GainNode;
  activeSource: AudioBufferSourceNode | null;
}

export class AudioPlaybackEngine {
  private ctx: AudioContext | null = null;
  private tracks: Array<LoadedAudioTrack> = [];
  private playing = false;
  private anchorCtxTimeSec = 0;
  private anchorMediaTimeUs = 0;
  private playbackRate = 1.0;
  private lastMix: AudioProjectSettings | null = null;

  async loadTracks(
    tracks: ReadonlyArray<PreviewAudioTrack>,
    mix: AudioProjectSettings | null,
  ): Promise<void> {
    this.stopSources();
    this.tracks = [];
    this.lastMix = mix;
    if (tracks.length === 0 || typeof AudioContext === "undefined") {
      return;
    }

    if (!this.ctx) {
      this.ctx = new AudioContext();
    }

    for (const meta of tracks) {
      try {
        const resp = await fetch(meta.url);
        if (!resp.ok) {
          continue;
        }
        const arr = await resp.arrayBuffer();
        const buffer = await this.ctx.decodeAudioData(arr);
        const gain = this.ctx.createGain();
        gain.connect(this.ctx.destination);
        this.tracks.push({ meta, buffer, gain, activeSource: null });
      } catch {
        /* skip undecodable optional audio track */
      }
    }

    if (mix) {
      this.applyMix(mix);
    }
  }

  hasTracks(): boolean {
    return this.tracks.length > 0;
  }

  applyMix(mix: AudioProjectSettings): void {
    this.lastMix = mix;
    for (const t of this.tracks) {
      const cfg = t.meta.kind === "system" ? mix.tracks.system : mix.tracks.mic;
      const targetGain = cfg.muted ? 0 : Math.max(0, cfg.volume);
      if (this.ctx) {
        t.gain.gain.setValueAtTime(targetGain, this.ctx.currentTime);
      } else {
        t.gain.gain.value = targetGain;
      }
    }
  }

  setPlaybackRate(rate: number): void {
    const safeRate = Number.isFinite(rate)
      ? Math.max(0.25, Math.min(4.0, rate))
      : 1.0;
    if (Math.abs(safeRate - this.playbackRate) < 1e-4) {
      return;
    }
    this.playbackRate = safeRate;
    for (const t of this.tracks) {
      if (t.activeSource && this.ctx) {
        t.activeSource.playbackRate.setValueAtTime(
          safeRate,
          this.ctx.currentTime,
        );
      }
    }
  }

  async playFrom(timeUs: number): Promise<void> {
    this.stopSources();
    this.anchorMediaTimeUs = Math.max(0, timeUs);

    if (!this.ctx || this.tracks.length === 0) {
      this.playing = false;
      return;
    }
    if (this.ctx.state === "suspended") {
      await this.ctx.resume();
    }
    if (this.lastMix) {
      this.applyMix(this.lastMix);
    }

    const startNow = this.ctx.currentTime + 0.015;
    this.anchorCtxTimeSec = startNow;
    this.playing = true;

    for (const t of this.tracks) {
      const sched = computeAudioTrackSchedule(
        this.anchorMediaTimeUs,
        t.meta.start_us,
        t.buffer.duration,
      );
      if (!sched.play) {
        continue;
      }
      const src = this.ctx.createBufferSource();
      src.buffer = t.buffer;
      src.playbackRate.value = this.playbackRate;
      src.connect(t.gain);
      src.start(startNow + sched.delaySec, sched.offsetSec);
      t.activeSource = src;
    }
  }

  pause(): void {
    this.stopSources();
    this.playing = false;
  }

  getCurrentTimeUs(): number | null {
    if (!this.playing || !this.ctx) {
      return null;
    }
    const elapsedSec = Math.max(
      0,
      this.ctx.currentTime - this.anchorCtxTimeSec,
    );
    return Math.round(this.anchorMediaTimeUs + elapsedSec * 1_000_000);
  }

  private stopSources(): void {
    for (const t of this.tracks) {
      if (t.activeSource) {
        try {
          t.activeSource.stop();
        } catch {
          /* already stopped */
        }
        t.activeSource.disconnect();
        t.activeSource = null;
      }
    }
  }

  dispose(): void {
    this.stopSources();
    this.playing = false;
    this.tracks = [];
    if (this.ctx) {
      void this.ctx.close();
      this.ctx = null;
    }
  }
}
