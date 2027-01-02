use std::collections::BTreeMap;
use std::io::Cursor;
use telemetry_format::{
    read_recovering, ButtonAction, CaretRect, CursorShapeDef, FileHeader, FocusRect, Marker,
    MarkerKind, MarkerValue, MouseButton, ProjectFile, ReadStopReason, RecordHeader, RecordType,
    RecordingManifest, RectPxManifest, SystemCursorKind, TelemetryError, TelemetryPayload,
    TelemetryReader, TelemetryRecord, TelemetryWriter, UiaControlType, WindowBounds, WindowState,
    BUTTON_PAYLOAD_LEN, CURSOR_SHAPE_PAYLOAD_LEN, FILE_HEADER_SIZE, HEARTBEAT_PAYLOAD_LEN, MAGIC,
    MOVE_PAYLOAD_LEN, RECORD_HEADER_SIZE, SCHEMA_VERSION,
};

fn sample_records() -> Vec<TelemetryRecord> {
    let mut gap_meta = BTreeMap::new();
    gap_meta.insert("gap_ms".to_string(), MarkerValue::Int(612));
    gap_meta.insert("reinstalled".to_string(), MarkerValue::Bool(true));
    gap_meta.insert("scale".to_string(), MarkerValue::Float(1.5));
    gap_meta.insert("reason".to_string(), MarkerValue::Text("watchdog".into()));
    gap_meta.insert("big_id".to_string(), MarkerValue::Uint(u64::MAX));

    vec![
        TelemetryRecord {
            flags: 0,
            t_us: 1_000,
            payload: TelemetryPayload::Move { x: -1920, y: 540 },
        },
        TelemetryRecord {
            flags: 0x01,
            t_us: 2_000,
            payload: TelemetryPayload::Button {
                x: 640,
                y: 360,
                button: MouseButton::Left,
                action: ButtonAction::Down,
            },
        },
        TelemetryRecord {
            flags: 0,
            t_us: 2_500,
            payload: TelemetryPayload::Button {
                x: 642,
                y: 361,
                button: MouseButton::X2,
                action: ButtonAction::Up,
            },
        },
        TelemetryRecord {
            flags: 0,
            t_us: 3_000,
            payload: TelemetryPayload::CursorShapeDef(CursorShapeDef {
                id: 7,
                hash: "0123456789abcdef".to_string(),
                hotspot_x: 4,
                hotspot_y: 2,
                w: 32,
                h: 32,
                system_kind: Some(SystemCursorKind::Ibeam),
                png_file: Some("cursors/0123456789abcdef.png".to_string()),
            }),
        },
        TelemetryRecord {
            flags: 0,
            t_us: 3_100,
            payload: TelemetryPayload::CursorShape {
                shape_id: 7,
                visible: true,
            },
        },
        TelemetryRecord {
            flags: 0,
            t_us: 1_000_000,
            payload: TelemetryPayload::Heartbeat { seq: 1 },
        },
        TelemetryRecord {
            flags: 0,
            t_us: 1_005_000,
            payload: TelemetryPayload::WindowBounds(WindowBounds {
                window_id: 0x0001_0A0B,
                rect_px: RectPxManifest {
                    x: -100,
                    y: 40,
                    width: 1440,
                    height: 900,
                },
                is_foreground: true,
                state: WindowState::Maximized,
            }),
        },
        TelemetryRecord {
            flags: 0,
            t_us: 1_010_000,
            payload: TelemetryPayload::FocusRect(FocusRect {
                rect_px: RectPxManifest {
                    x: 120,
                    y: 200,
                    width: 300,
                    height: 36,
                },
                uia_control_type: UiaControlType::Edit,
            }),
        },
        TelemetryRecord {
            flags: 0,
            t_us: 1_012_000,
            payload: TelemetryPayload::CaretRect(CaretRect {
                rect_px: RectPxManifest {
                    x: 132,
                    y: 206,
                    width: 2,
                    height: 20,
                },
            }),
        },
        TelemetryRecord {
            flags: 0,
            t_us: 1_500_000,
            payload: TelemetryPayload::Marker(Marker {
                kind: MarkerKind::HookGap,
                metadata: gap_meta,
            }),
        },
        TelemetryRecord {
            flags: 0,
            t_us: 2_000_000,
            payload: TelemetryPayload::Heartbeat { seq: 2 },
        },
        TelemetryRecord {
            flags: 0,
            t_us: 2_100_000,
            payload: TelemetryPayload::CursorShape {
                shape_id: 7,
                visible: false,
            },
        },
        TelemetryRecord {
            flags: 0,
            t_us: 3_000_000,
            payload: TelemetryPayload::Heartbeat { seq: 3 },
        },
    ]
}

fn encode_sample_log(records: &[TelemetryRecord]) -> Vec<u8> {
    let mut writer = TelemetryWriter::create(Vec::new(), 10_000_000, 987_654_321).expect("create");
    for rec in records {
        writer
            .write_record_with_flags(rec.flags, rec.t_us, &rec.payload)
            .expect("write record");
    }
    writer.flush().expect("flush");
    writer.into_inner()
}

#[test]
fn round_trip_all_record_types_and_wire_sizes() {
    let expected = sample_records();
    let bytes = encode_sample_log(&expected);

    assert_eq!(&bytes[0..4], &MAGIC);
    let hdr = FileHeader::from_le_bytes(bytes[0..FILE_HEADER_SIZE].try_into().unwrap()).unwrap();
    assert_eq!(hdr.version, SCHEMA_VERSION);
    assert_eq!(hdr.reserved, 0);
    assert_eq!(hdr.qpc_freq, 10_000_000);
    assert_eq!(hdr.t0_qpc, 987_654_321);

    let first_hdr = RecordHeader::from_le_bytes(
        bytes[FILE_HEADER_SIZE..FILE_HEADER_SIZE + RECORD_HEADER_SIZE]
            .try_into()
            .unwrap(),
    );
    assert_eq!(first_hdr.record_type, RecordType::Move as u8);
    assert_eq!(first_hdr.len as usize, MOVE_PAYLOAD_LEN);
    assert_eq!(first_hdr.t_us, 1_000);

    let mut reader = TelemetryReader::open(Cursor::new(&bytes)).expect("open reader");
    assert_eq!(reader.header(), hdr);
    let mut decoded = Vec::new();
    while let Some(rec) = reader.next_record().expect("read record") {
        decoded.push(rec);
    }
    assert_eq!(decoded, expected);
    assert_eq!(reader.records_read() as usize, expected.len());
    assert_eq!(reader.unknown_records_skipped(), 0);
    assert_eq!(reader.last_heartbeat(), Some((3_000_000, 3)));
    assert_eq!(reader.offset() as usize, bytes.len());
}

#[test]
fn fixed_size_payload_lengths_match_spec() {
    let cases = [
        (TelemetryPayload::Move { x: 1, y: 2 }, MOVE_PAYLOAD_LEN),
        (
            TelemetryPayload::Button {
                x: 1,
                y: 2,
                button: MouseButton::Middle,
                action: ButtonAction::Down,
            },
            BUTTON_PAYLOAD_LEN,
        ),
        (
            TelemetryPayload::CursorShape {
                shape_id: 9,
                visible: true,
            },
            CURSOR_SHAPE_PAYLOAD_LEN,
        ),
        (
            TelemetryPayload::Heartbeat { seq: 42 },
            HEARTBEAT_PAYLOAD_LEN,
        ),
    ];

    for (payload, expected_len) in cases {
        let mut w = TelemetryWriter::create(Vec::new(), 10_000_000, 1).unwrap();
        w.write_record(500, &payload).unwrap();
        let buf = w.into_inner();
        assert_eq!(
            buf.len(),
            FILE_HEADER_SIZE + RECORD_HEADER_SIZE + expected_len
        );
    }
}

#[test]
fn focus_rect_cbor_contains_only_rect_and_control_type() {
    let mut w = TelemetryWriter::create(Vec::new(), 10_000_000, 1).unwrap();
    w.write_record(
        10,
        &TelemetryPayload::FocusRect(FocusRect {
            rect_px: RectPxManifest {
                x: 1,
                y: 2,
                width: 30,
                height: 40,
            },
            uia_control_type: UiaControlType::Button,
        }),
    )
    .unwrap();
    let buf = w.into_inner();
    let cbor_payload = &buf[FILE_HEADER_SIZE + RECORD_HEADER_SIZE..];
    let val: ciborium::Value = ciborium::from_reader(cbor_payload).expect("valid cbor");
    let map = val.as_map().expect("FocusRect must encode as CBOR map");
    let keys: Vec<&str> = map
        .iter()
        .map(|(k, _)| k.as_text().expect("text key"))
        .collect();
    assert_eq!(keys, vec!["rect_px", "uia_control_type"]);
}

#[test]
fn forward_compat_skips_unknown_record_types_and_unknown_cbor_fields() {
    let mut w = TelemetryWriter::create(Vec::new(), 10_000_000, 42).unwrap();
    w.write_record(100, &TelemetryPayload::Move { x: 10, y: 20 })
        .unwrap();

    w.write_raw_record(0, 0, 150, &[]).unwrap();
    w.write_raw_record(99, 0x0f, 200, b"future-scroll-record-v2")
        .unwrap();
    w.write_raw_record(255, 0, 250, &vec![0xab; 512]).unwrap();

    let mut future_cbor = Vec::new();
    let future_map = ciborium::Value::Map(vec![
        (
            ciborium::Value::Text("kind".into()),
            ciborium::Value::Text("future_marker_v2".into()),
        ),
        (
            ciborium::Value::Text("future_extra_field".into()),
            ciborium::Value::Integer(12345.into()),
        ),
    ]);
    ciborium::into_writer(&future_map, &mut future_cbor).unwrap();
    w.write_raw_record(RecordType::Marker as u8, 0, 300, &future_cbor)
        .unwrap();

    w.write_heartbeat(1_000_000, 1).unwrap();
    let buf = w.into_inner();

    let recovered = read_recovering(Cursor::new(&buf)).expect("recover");
    assert_eq!(recovered.stop_reason, ReadStopReason::Eof);
    assert_eq!(recovered.unknown_records_skipped, 3);
    assert_eq!(recovered.records.len(), 3);
    assert_eq!(
        recovered.records[0].payload,
        TelemetryPayload::Move { x: 10, y: 20 }
    );
    assert_eq!(
        recovered.records[1].payload,
        TelemetryPayload::Marker(Marker {
            kind: MarkerKind::Unknown,
            metadata: BTreeMap::new(),
        })
    );
    assert_eq!(
        recovered.records[2].payload,
        TelemetryPayload::Heartbeat { seq: 1 }
    );
}

#[test]
fn writer_rejects_payload_exceeding_u16_max() {
    let mut w = TelemetryWriter::create(Vec::new(), 10_000_000, 1).unwrap();
    let oversized = vec![0u8; usize::from(u16::MAX) + 1];
    let err = w
        .write_raw_record(42, 0, 100, &oversized)
        .expect_err("must reject > u16::MAX");
    assert!(matches!(err, TelemetryError::PayloadTooLarge { .. }));
}

#[test]
fn exhaustive_byte_by_byte_truncation_recovers_cleanly_through_last_complete_record_and_heartbeat()
{
    let expected = sample_records();
    let mut writer = TelemetryWriter::create(Vec::new(), 10_000_000, 555).unwrap();
    let mut record_end_offsets = Vec::new();
    for rec in &expected {
        writer
            .write_record_with_flags(rec.flags, rec.t_us, &rec.payload)
            .unwrap();
        record_end_offsets.push(writer.bytes_written() as usize);
    }
    let full = writer.into_inner();

    for cut in 0..FILE_HEADER_SIZE {
        let err = read_recovering(Cursor::new(&full[..cut])).expect_err("truncated header");
        assert!(matches!(err, TelemetryError::TruncatedHeader { .. }));
    }

    for cut in FILE_HEADER_SIZE..=full.len() {
        let recovered = read_recovering(Cursor::new(&full[..cut])).expect("recover from cut");
        let expected_count = record_end_offsets.iter().filter(|&&end| end <= cut).count();
        assert_eq!(
            recovered.records.len(),
            expected_count,
            "mismatch at truncation byte {cut}"
        );
        assert_eq!(recovered.records.as_slice(), &expected[..expected_count]);

        let expected_valid_bytes = if expected_count == 0 {
            FILE_HEADER_SIZE as u64
        } else {
            record_end_offsets[expected_count - 1] as u64
        };
        assert_eq!(recovered.valid_bytes, expected_valid_bytes);

        if cut as u64 == expected_valid_bytes {
            assert_eq!(recovered.stop_reason, ReadStopReason::Eof);
        } else {
            assert_eq!(
                recovered.stop_reason,
                ReadStopReason::Truncated {
                    offset: expected_valid_bytes
                }
            );
        }

        let expected_hb_idx = expected[..expected_count]
            .iter()
            .rposition(|r| matches!(r.payload, TelemetryPayload::Heartbeat { .. }));
        match expected_hb_idx {
            Some(idx) => {
                let hb = recovered.last_heartbeat.expect("expected heartbeat");
                assert_eq!(hb.record_index, idx);
                assert_eq!(
                    recovered.records_through_last_heartbeat(),
                    &expected[..=idx]
                );
            }
            None => {
                assert!(recovered.last_heartbeat.is_none());
                assert!(recovered.records_through_last_heartbeat().is_empty());
            }
        }
    }
}

#[test]
fn adversarial_cbor_and_corrupt_records_never_panic_or_overflow() {
    let adversarial_payloads: Vec<Vec<u8>> = vec![
        vec![],
        vec![0x81; 65_535],
        vec![0x9f; 65_535],
        vec![0xc0; 65_535],
        vec![0xa1; 65_535],
        vec![0x5b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        vec![0x7b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        vec![0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        vec![0xbb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        vec![0x62, 0xff, 0xfe],
        vec![0x7f, 0x41, 0x00, 0xff],
        vec![0xa0, 0x00],
        vec![0xff],
    ];

    for cbor_record_type in [
        RecordType::CursorShapeDef as u8,
        RecordType::WindowBounds as u8,
        RecordType::FocusRect as u8,
        RecordType::CaretRect as u8,
        RecordType::Marker as u8,
    ] {
        for payload in &adversarial_payloads {
            let mut w = TelemetryWriter::create(Vec::new(), 10_000_000, 1).unwrap();
            w.write_heartbeat(1_000, 1).unwrap();
            w.write_raw_record(cbor_record_type, 0, 2_000, payload)
                .unwrap();
            let bytes = w.into_inner();

            let recovered = read_recovering(Cursor::new(&bytes)).expect("header valid");
            assert_eq!(recovered.records.len(), 1);
            assert!(
                matches!(recovered.stop_reason, ReadStopReason::Corrupt { .. }),
                "expected Corrupt for type {cbor_record_type}, got {:?}",
                recovered.stop_reason
            );
        }
    }

    let bad_fixed: &[(u8, &[u8])] = &[
        (RecordType::Move as u8, &[0u8; 7]),
        (RecordType::Move as u8, &[0u8; 9]),
        (RecordType::Button as u8, &[0, 0, 0, 0, 0, 0, 0, 0, 99, 0]),
        (RecordType::Button as u8, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 2]),
        (RecordType::CursorShape as u8, &[1, 0, 0, 0, 2]),
        (RecordType::Heartbeat as u8, &[0u8; 3]),
    ];
    for &(rt, payload) in bad_fixed {
        let mut w = TelemetryWriter::create(Vec::new(), 10_000_000, 1).unwrap();
        w.write_raw_record(rt, 0, 100, payload).unwrap();
        let recovered = read_recovering(Cursor::new(w.into_inner())).expect("header valid");
        assert!(matches!(
            recovered.stop_reason,
            ReadStopReason::Corrupt { .. }
        ));
    }

    let mut bad_magic = FileHeader::new(10_000_000, 1).to_le_bytes();
    bad_magic[0] = b'X';
    assert!(matches!(
        TelemetryReader::open(Cursor::new(bad_magic)),
        Err(TelemetryError::InvalidMagic(_))
    ));

    let mut ver0 = FileHeader::new(10_000_000, 1).to_le_bytes();
    ver0[4..6].copy_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        TelemetryReader::open(Cursor::new(ver0)),
        Err(TelemetryError::UnsupportedVersion(0))
    ));

    let mut ver_future = FileHeader::new(10_000_000, 1).to_le_bytes();
    ver_future[4..6].copy_from_slice(&(SCHEMA_VERSION + 1).to_le_bytes());
    assert!(matches!(
        TelemetryReader::open(Cursor::new(ver_future)),
        Err(TelemetryError::UnsupportedVersion(2))
    ));
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }

    fn fill_bytes(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let v = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
}

#[test]
fn fuzz_corrupt_and_truncated_logs_zero_panics() {
    let iterations: usize = std::env::var("RECORDER_FUZZ_ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(15_000);

    let seed_log = encode_sample_log(&sample_records());
    let valid_header = FileHeader::new(10_000_000, 1).to_le_bytes();
    let mut rng = SplitMix64(0xC0DE_5EED_2026_1205);
    let mut buf = Vec::with_capacity(1024);

    for i in 0..iterations {
        buf.clear();
        match i % 4 {
            0 => {
                let len = rng.next_usize(512);
                buf.resize(len, 0);
                rng.fill_bytes(&mut buf);
            }
            1 => {
                buf.extend_from_slice(&valid_header);
                let body_len = rng.next_usize(512);
                let start = buf.len();
                buf.resize(start + body_len, 0);
                rng.fill_bytes(&mut buf[start..]);
            }
            2 => {
                buf.extend_from_slice(&seed_log);
                let mutations = 1 + rng.next_usize(6);
                for _ in 0..mutations {
                    if !buf.is_empty() {
                        let idx = rng.next_usize(buf.len());
                        buf[idx] ^= 1u8 << rng.next_usize(8);
                    }
                }
                if rng.next_usize(2) == 0 && !buf.is_empty() {
                    let cut = rng.next_usize(buf.len());
                    buf.truncate(cut);
                }
            }
            _ => {
                buf.extend_from_slice(&valid_header);
                let count = 1 + rng.next_usize(5);
                for _ in 0..count {
                    let rt = (rng.next_u64() % 16) as u8;
                    let flags = rng.next_u64() as u8;
                    let plen = rng.next_usize(96) as u16;
                    let t_us = rng.next_u64();
                    let hdr = RecordHeader {
                        record_type: rt,
                        flags,
                        len: plen,
                        t_us,
                    };
                    buf.extend_from_slice(&hdr.to_le_bytes());
                    let start = buf.len();
                    buf.resize(start + usize::from(plen), 0);
                    rng.fill_bytes(&mut buf[start..]);
                }
                if rng.next_usize(3) == 0 && !buf.is_empty() {
                    let cut = rng.next_usize(buf.len());
                    buf.truncate(cut);
                }
            }
        }

        if let Ok(recovered) = read_recovering(Cursor::new(&buf)) {
            assert!(recovered.valid_bytes as usize <= buf.len());
            if let Some(hb) = recovered.last_heartbeat {
                assert!(hb.record_index < recovered.records.len());
                assert!(hb.end_offset <= recovered.valid_bytes);
            }
        }

        if i % 16 == 0 {
            let _ = serde_json::from_slice::<RecordingManifest>(&buf);
            let _ = serde_json::from_slice::<ProjectFile>(&buf);
        }
    }
}

#[test]
fn zoom_mark_marker_round_trips_with_coordinates() {
    let mut meta = BTreeMap::new();
    meta.insert("x".to_string(), MarkerValue::Float(1280.5));
    meta.insert("y".to_string(), MarkerValue::Float(720.25));
    let record = TelemetryRecord {
        flags: 0,
        t_us: 4_250_000,
        payload: TelemetryPayload::Marker(Marker {
            kind: MarkerKind::ZoomMark,
            metadata: meta,
        }),
    };
    let bytes = encode_sample_log(std::slice::from_ref(&record));
    let mut reader = TelemetryReader::open(Cursor::new(&bytes)).expect("open");
    let decoded = reader.next_record().expect("read").expect("record");
    assert_eq!(decoded, record);
}
