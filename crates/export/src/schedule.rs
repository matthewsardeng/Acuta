use telemetry_format::{EditRange, SpeedSegment};

pub fn normalize_edits(edits: &[EditRange], fallback_duration_us: u64) -> Vec<EditRange> {
    let mut out: Vec<EditRange> = edits
        .iter()
        .copied()
        .filter(|e| e.src_out_us > e.src_in_us)
        .collect();
    if out.is_empty() && fallback_duration_us > 0 {
        out.push(EditRange {
            src_in_us: 0,
            src_out_us: fallback_duration_us,
        });
    }
    out.sort_by_key(|e| (e.src_in_us, e.src_out_us));
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimedEditSpan {
    pub src_in_us: u64,
    pub src_out_us: u64,
    pub rate: f64,
    pub out_duration_us: u64,
}

impl TimedEditSpan {
    pub fn unity(range: EditRange) -> Self {
        Self {
            src_in_us: range.src_in_us,
            src_out_us: range.src_out_us,
            rate: 1.0,
            out_duration_us: range.src_out_us.saturating_sub(range.src_in_us),
        }
    }
}

pub fn build_timed_spans(
    edits: &[EditRange],
    speed_segments: &[SpeedSegment],
    fallback_duration_us: u64,
) -> Vec<TimedEditSpan> {
    let normalized = normalize_edits(edits, fallback_duration_us);
    let mut valid_speeds: Vec<(u64, u64, f64)> = speed_segments
        .iter()
        .filter(|s| s.end_us > s.start_us && s.rate.is_finite() && s.rate > 0.0)
        .map(|s| (s.start_us, s.end_us, s.rate.clamp(0.25, 4.0)))
        .collect();
    valid_speeds.sort_by_key(|s| (s.0, s.1));

    let mut out = Vec::with_capacity(normalized.len());
    for edit in normalized {
        if valid_speeds.is_empty() {
            out.push(TimedEditSpan::unity(edit));
            continue;
        }
        let mut points = vec![edit.src_in_us, edit.src_out_us];
        for &(s_in, s_out, _) in &valid_speeds {
            if s_in > edit.src_in_us && s_in < edit.src_out_us {
                points.push(s_in);
            }
            if s_out > edit.src_in_us && s_out < edit.src_out_us {
                points.push(s_out);
            }
        }
        points.sort_unstable();
        points.dedup();

        for win in points.windows(2) {
            let sub_in = win[0];
            let sub_out = win[1];
            let sub_len = sub_out.saturating_sub(sub_in);
            if sub_len == 0 {
                continue;
            }
            let mid = sub_in + sub_len / 2;
            let mut rate = 1.0f64;
            for &(s_in, s_out, s_rate) in &valid_speeds {
                if mid >= s_in && mid < s_out {
                    rate = s_rate;
                }
            }
            let out_duration_us = if (rate - 1.0).abs() < 1e-6 {
                sub_len
            } else {
                ((sub_len as f64) / rate).round().max(1.0) as u64
            };
            out.push(TimedEditSpan {
                src_in_us: sub_in,
                src_out_us: sub_out,
                rate,
                out_duration_us,
            });
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct CfrExportSchedule {
    pub fps: u32,
    pub spans: Vec<EditRange>,
    pub timed_spans: Vec<TimedEditSpan>,
    pub total_duration_us: u64,
    pub total_frames: u64,
}

impl CfrExportSchedule {
    pub fn from_edits(
        edits: &[EditRange],
        fallback_duration_us: u64,
        fps: u32,
    ) -> Result<Self, String> {
        Self::from_edits_and_speed(edits, &[], fallback_duration_us, fps)
    }

    pub fn from_edits_and_speed(
        edits: &[EditRange],
        speed_segments: &[SpeedSegment],
        fallback_duration_us: u64,
        fps: u32,
    ) -> Result<Self, String> {
        if fps == 0 {
            return Err("export FPS must be greater than zero".to_string());
        }
        let spans = normalize_edits(edits, fallback_duration_us);
        if spans.is_empty() {
            return Err("export has zero kept duration after applying edits[]".to_string());
        }
        let timed_spans = build_timed_spans(&spans, speed_segments, fallback_duration_us);
        let total_duration_us: u64 = timed_spans.iter().map(|s| s.out_duration_us).sum();
        if total_duration_us == 0 {
            return Err("export total duration is zero".to_string());
        }

        let total_frames =
            ((u128::from(total_duration_us) * u128::from(fps) + 500_000) / 1_000_000).max(1) as u64;
        Ok(Self {
            fps,
            spans,
            timed_spans,
            total_duration_us,
            total_frames,
        })
    }

    pub fn output_time_us_for_frame(&self, frame_idx: u64) -> u64 {
        ((u128::from(frame_idx) * 1_000_000 + u128::from(self.fps) / 2) / u128::from(self.fps))
            as u64
    }

    pub fn source_time_us_for_frame(&self, frame_idx: u64) -> u64 {
        let mut remaining = self.output_time_us_for_frame(frame_idx);
        for (i, span) in self.timed_spans.iter().enumerate() {
            let out_len = span.out_duration_us;
            let is_last = i + 1 == self.timed_spans.len();
            if remaining < out_len || is_last {
                let src_len = span.src_out_us.saturating_sub(span.src_in_us);
                let src_offset = if (span.rate - 1.0).abs() < 1e-6 {
                    remaining
                } else {
                    ((remaining as f64) * span.rate).round() as u64
                };
                let offset = src_offset.min(src_len.saturating_sub(1));
                return span.src_in_us.saturating_add(offset);
            }
            remaining = remaining.saturating_sub(out_len);
        }
        self.timed_spans
            .last()
            .map_or(0, |s| s.src_out_us.saturating_sub(1))
    }

    pub fn max_source_time_us(&self) -> u64 {
        self.spans.last().map_or(0, |s| s.src_out_us)
    }
}

pub trait HasPtsUs {
    fn pts_us(&self) -> u64;
}

pub struct SourceFrameSelector<T> {
    current: Option<T>,
    next: Option<T>,
    eof: bool,
    emitted_any: bool,
}

impl<T> Default for SourceFrameSelector<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SourceFrameSelector<T> {
    pub fn new() -> Self {
        Self {
            current: None,
            next: None,
            eof: false,
            emitted_any: false,
        }
    }
}

impl<T: HasPtsUs> SourceFrameSelector<T> {
    pub fn select_for<E, F>(
        &mut self,
        target_src_us: u64,
        mut pull_next: F,
    ) -> Result<Option<(&T, bool)>, E>
    where
        F: FnMut() -> Result<Option<T>, E>,
    {
        let mut changed = false;

        if self.current.is_none() && !self.eof {
            match pull_next()? {
                Some(first) => {
                    self.current = Some(first);
                    changed = true;
                }
                None => {
                    self.eof = true;
                    return Ok(None);
                }
            }
        }

        while !self.eof {
            if self.next.is_none() {
                match pull_next()? {
                    Some(frame) => self.next = Some(frame),
                    None => {
                        self.eof = true;
                        break;
                    }
                }
            }

            if let Some(ref peek) = self.next {
                if peek.pts_us() <= target_src_us {
                    self.current = self.next.take();
                    changed = true;
                } else {
                    break;
                }
            }
        }

        if !self.emitted_any && self.current.is_some() {
            self.emitted_any = true;
            changed = true;
        }

        Ok(self.current.as_ref().map(|f| (f, changed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct StubFrame {
        id: u32,
        pts_us: u64,
    }

    impl HasPtsUs for StubFrame {
        fn pts_us(&self) -> u64 {
            self.pts_us
        }
    }

    #[test]
    fn cfr_schedule_maps_trimmed_and_cut_edits_cleanly() {
        let edits = vec![
            EditRange {
                src_in_us: 1_400_000,
                src_out_us: 2_200_000,
            },
            EditRange {
                src_in_us: 200_000,
                src_out_us: 900_000,
            },
        ];
        let sched = CfrExportSchedule::from_edits(&edits, 2_500_000, 60).unwrap();
        assert_eq!(sched.total_duration_us, 1_500_000);
        assert_eq!(sched.total_frames, 90);
        assert_eq!(sched.source_time_us_for_frame(0), 200_000);

        assert_eq!(sched.source_time_us_for_frame(42), 1_400_000);

        assert_eq!(sched.source_time_us_for_frame(89), 2_183_333);

        for f in 1..sched.total_frames {
            assert!(
                sched.source_time_us_for_frame(f) > sched.source_time_us_for_frame(f - 1),
                "non-monotonic source_time at frame {f}"
            );
        }
    }

    #[test]
    fn cfr_schedule_falls_back_to_full_recording_when_edits_empty() {
        let sched = CfrExportSchedule::from_edits(&[], 1_000_000, 30).unwrap();
        assert_eq!(sched.total_frames, 30);
        assert_eq!(sched.source_time_us_for_frame(0), 0);
        assert_eq!(sched.source_time_us_for_frame(15), 500_000);
    }

    #[test]
    fn source_frame_selector_holds_last_vfr_frame_and_flags_changes() {
        let mut iter = vec![
            StubFrame { id: 0, pts_us: 0 },
            StubFrame {
                id: 1,
                pts_us: 100_000,
            },
            StubFrame {
                id: 2,
                pts_us: 500_000,
            },
        ]
        .into_iter();
        let mut sel = SourceFrameSelector::new();
        let mut pull = || -> Result<Option<StubFrame>, ()> { Ok(iter.next()) };

        let (f, ch) = sel.select_for(0, &mut pull).unwrap().unwrap();
        assert_eq!((f.id, ch), (0, true));

        let (f, ch) = sel.select_for(33_333, &mut pull).unwrap().unwrap();
        assert_eq!((f.id, ch), (0, false));

        let (f, ch) = sel.select_for(100_000, &mut pull).unwrap().unwrap();
        assert_eq!((f.id, ch), (1, true));

        let (f, ch) = sel.select_for(300_000, &mut pull).unwrap().unwrap();
        assert_eq!((f.id, ch), (1, false));

        let (f, ch) = sel.select_for(750_000, &mut pull).unwrap().unwrap();
        assert_eq!((f.id, ch), (2, true));
        let (f, ch) = sel.select_for(900_000, &mut pull).unwrap().unwrap();
        assert_eq!((f.id, ch), (2, false));
    }

    #[test]
    fn cfr_schedule_applies_speed_ramps_and_mixed_cuts_monotonically() {
        let edits = vec![
            EditRange {
                src_in_us: 0,
                src_out_us: 2_000_000,
            },
            EditRange {
                src_in_us: 3_000_000,
                src_out_us: 5_000_000,
            },
        ];
        let speeds = vec![
            SpeedSegment {
                id: "fast".to_string(),
                start_us: 500_000,
                end_us: 1_500_000,
                rate: 2.0,
            },
            SpeedSegment {
                id: "slow".to_string(),
                start_us: 3_500_000,
                end_us: 4_500_000,
                rate: 0.5,
            },
        ];

        let sched = CfrExportSchedule::from_edits_and_speed(&edits, &speeds, 5_000_000, 60)
            .expect("speed schedule");
        assert_eq!(sched.total_duration_us, 4_500_000);
        assert_eq!(sched.total_frames, 270);
        assert_eq!(sched.source_time_us_for_frame(0), 0);
        assert_eq!(sched.source_time_us_for_frame(30), 500_000);
        assert_eq!(sched.source_time_us_for_frame(60), 1_500_000);

        for f in 1..sched.total_frames {
            assert!(
                sched.source_time_us_for_frame(f) > sched.source_time_us_for_frame(f - 1),
                "non-monotonic source time at frame {f}"
            );
        }
    }
}
