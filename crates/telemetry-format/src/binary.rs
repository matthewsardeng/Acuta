use crate::manifest::RectPxManifest;
use crate::{RecordHeader, MAGIC, RECORD_HEADER_SIZE, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read, Write};

pub const FILE_HEADER_SIZE: usize = 24;

const MAX_CBOR_DEPTH: usize = 32;

pub const MAX_RECORD_PAYLOAD_LEN: usize = u16::MAX as usize;

pub const MOVE_PAYLOAD_LEN: usize = 8;
pub const BUTTON_PAYLOAD_LEN: usize = 10;
pub const CURSOR_SHAPE_PAYLOAD_LEN: usize = 5;
pub const HEARTBEAT_PAYLOAD_LEN: usize = 4;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecordType {
    Move = 1,
    Button = 2,
    CursorShape = 3,
    CursorShapeDef = 4,
    WindowBounds = 5,
    FocusRect = 6,
    CaretRect = 7,
    Marker = 8,
    Heartbeat = 9,
}

impl RecordType {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Move),
            2 => Some(Self::Button),
            3 => Some(Self::CursorShape),
            4 => Some(Self::CursorShapeDef),
            5 => Some(Self::WindowBounds),
            6 => Some(Self::FocusRect),
            7 => Some(Self::CaretRect),
            8 => Some(Self::Marker),
            9 => Some(Self::Heartbeat),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileHeader {
    pub version: u16,
    pub reserved: u16,
    pub qpc_freq: u64,
    pub t0_qpc: u64,
}

impl FileHeader {
    pub fn new(qpc_freq: u64, t0_qpc: u64) -> Self {
        Self {
            version: SCHEMA_VERSION,
            reserved: 0,
            qpc_freq,
            t0_qpc,
        }
    }

    pub fn to_le_bytes(self) -> [u8; FILE_HEADER_SIZE] {
        let mut out = [0u8; FILE_HEADER_SIZE];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&self.version.to_le_bytes());
        out[6..8].copy_from_slice(&self.reserved.to_le_bytes());
        out[8..16].copy_from_slice(&self.qpc_freq.to_le_bytes());
        out[16..24].copy_from_slice(&self.t0_qpc.to_le_bytes());
        out
    }

    pub fn from_le_bytes(bytes: [u8; FILE_HEADER_SIZE]) -> Result<Self, TelemetryError> {
        let magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if magic != MAGIC {
            return Err(TelemetryError::InvalidMagic(magic));
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version == 0 || version > SCHEMA_VERSION {
            return Err(TelemetryError::UnsupportedVersion(version));
        }
        let reserved = u16::from_le_bytes([bytes[6], bytes[7]]);
        let qpc_freq = u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        let t0_qpc = u64::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
        ]);
        Ok(Self {
            version,
            reserved,
            qpc_freq,
            t0_qpc,
        })
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left = 0,
    Right = 1,
    Middle = 2,
    X1 = 3,
    X2 = 4,
}

impl MouseButton {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Left),
            1 => Some(Self::Right),
            2 => Some(Self::Middle),
            3 => Some(Self::X1),
            4 => Some(Self::X2),
            _ => None,
        }
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonAction {
    Down = 0,
    Up = 1,
}

impl ButtonAction {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Down),
            1 => Some(Self::Up),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemCursorKind {
    Arrow,
    Ibeam,
    Hand,
    Wait,
    ResizeNs,
    ResizeEw,
    ResizeNesw,
    ResizeNwse,
    Crosshair,
    NotAllowed,
    Move,
    #[serde(other)]
    Unknown,
}

impl SystemCursorKind {
    pub const STANDARD_KINDS: [Self; 11] = [
        Self::Arrow,
        Self::Ibeam,
        Self::Hand,
        Self::Wait,
        Self::ResizeNs,
        Self::ResizeEw,
        Self::ResizeNesw,
        Self::ResizeNwse,
        Self::Crosshair,
        Self::NotAllowed,
        Self::Move,
    ];

    pub const fn asset_filename(self) -> Option<&'static str> {
        match self {
            Self::Arrow => Some("arrow.svg"),
            Self::Ibeam => Some("ibeam.svg"),
            Self::Hand => Some("hand.svg"),
            Self::Wait => Some("wait.svg"),
            Self::ResizeNs => Some("resize_ns.svg"),
            Self::ResizeEw => Some("resize_ew.svg"),
            Self::ResizeNesw => Some("resize_nesw.svg"),
            Self::ResizeNwse => Some("resize_nwse.svg"),
            Self::Crosshair => Some("crosshair.svg"),
            Self::NotAllowed => Some("not_allowed.svg"),
            Self::Move => Some("move.svg"),
            Self::Unknown => None,
        }
    }

    pub const fn vector_hotspot_32(self) -> Option<(f32, f32)> {
        match self {
            Self::Arrow => Some((6.0, 4.0)),
            Self::Ibeam => Some((16.0, 16.0)),
            Self::Hand => Some((13.0, 4.0)),
            Self::Wait => Some((16.0, 16.0)),
            Self::ResizeNs => Some((16.0, 16.0)),
            Self::ResizeEw => Some((16.0, 16.0)),
            Self::ResizeNesw => Some((16.0, 16.0)),
            Self::ResizeNwse => Some((16.0, 16.0)),
            Self::Crosshair => Some((16.0, 16.0)),
            Self::NotAllowed => Some((16.0, 16.0)),
            Self::Move => Some((16.0, 16.0)),
            Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorShapeDef {
    pub id: u32,
    pub hash: String,
    pub hotspot_x: i32,
    pub hotspot_y: i32,
    pub w: u32,
    pub h: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_kind: Option<SystemCursorKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub png_file: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowState {
    Normal,
    Minimized,
    Maximized,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub window_id: u64,
    pub rect_px: RectPxManifest,
    pub is_foreground: bool,
    pub state: WindowState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiaControlType {
    Button,
    CheckBox,
    ComboBox,
    Custom,
    DataGrid,
    DataItem,
    Document,
    Edit,
    Group,
    Header,
    HeaderItem,
    Hyperlink,
    Image,
    List,
    ListItem,
    Menu,
    MenuBar,
    MenuItem,
    Pane,
    ProgressBar,
    RadioButton,
    ScrollBar,
    Separator,
    Slider,
    Spinner,
    SplitButton,
    StatusBar,
    Tab,
    TabItem,
    Table,
    Text,
    Thumb,
    TitleBar,
    ToolBar,
    ToolTip,
    Tree,
    TreeItem,
    Window,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusRect {
    pub rect_px: RectPxManifest,
    pub uia_control_type: UiaControlType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaretRect {
    pub rect_px: RectPxManifest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    Pause,
    Resume,
    DpiChange,
    MonitorChange,
    HookGap,
    UipiElevated,
    DrmProtected,
    ZoomMark,
    ShortcutCap,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MarkerValue {
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub kind: MarkerKind,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, MarkerValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TelemetryPayload {
    Move {
        x: i32,
        y: i32,
    },
    Button {
        x: i32,
        y: i32,
        button: MouseButton,
        action: ButtonAction,
    },
    CursorShape {
        shape_id: u32,
        visible: bool,
    },
    CursorShapeDef(CursorShapeDef),
    WindowBounds(WindowBounds),
    FocusRect(FocusRect),
    CaretRect(CaretRect),
    Marker(Marker),
    Heartbeat {
        seq: u32,
    },
}

impl TelemetryPayload {
    pub fn record_type(&self) -> RecordType {
        match self {
            Self::Move { .. } => RecordType::Move,
            Self::Button { .. } => RecordType::Button,
            Self::CursorShape { .. } => RecordType::CursorShape,
            Self::CursorShapeDef(_) => RecordType::CursorShapeDef,
            Self::WindowBounds(_) => RecordType::WindowBounds,
            Self::FocusRect(_) => RecordType::FocusRect,
            Self::CaretRect(_) => RecordType::CaretRect,
            Self::Marker(_) => RecordType::Marker,
            Self::Heartbeat { .. } => RecordType::Heartbeat,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TelemetryRecord {
    pub flags: u8,
    pub t_us: u64,
    pub payload: TelemetryPayload,
}

#[derive(Debug)]
pub enum TelemetryError {
    Io(io::Error),
    InvalidMagic([u8; 4]),
    UnsupportedVersion(u16),
    TruncatedHeader {
        offset: u64,
        bytes_available: usize,
    },
    TruncatedRecord {
        offset: u64,
        expected: usize,
        available: usize,
    },
    CorruptPayload {
        offset: u64,
        record_type: u8,
        reason: String,
    },
    PayloadTooLarge {
        len: usize,
    },
    CborEncode(String),
}

impl fmt::Display for TelemetryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidMagic(m) => write!(f, "invalid CTLM magic bytes: {m:?}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported CTLM version: {v}"),
            Self::TruncatedHeader {
                offset,
                bytes_available,
            } => write!(
                f,
                "truncated header at byte offset {offset} ({bytes_available} bytes available)"
            ),
            Self::TruncatedRecord {
                offset,
                expected,
                available,
            } => write!(
                f,
                "truncated record payload at byte offset {offset} (expected {expected} bytes, got {available})"
            ),
            Self::CorruptPayload {
                offset,
                record_type,
                reason,
            } => write!(
                f,
                "corrupt payload for record type {record_type} at byte offset {offset}: {reason}"
            ),
            Self::PayloadTooLarge { len } => write!(
                f,
                "record payload size {len} exceeds u16::MAX ({MAX_RECORD_PAYLOAD_LEN})"
            ),
            Self::CborEncode(msg) => write!(f, "CBOR encode error: {msg}"),
        }
    }
}

impl std::error::Error for TelemetryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for TelemetryError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub struct TelemetryWriter<W: Write> {
    writer: W,
    header: FileHeader,
    scratch: Vec<u8>,
    bytes_written: u64,
    records_written: u64,
}

impl<W: Write> TelemetryWriter<W> {
    pub fn create(mut writer: W, qpc_freq: u64, t0_qpc: u64) -> Result<Self, TelemetryError> {
        let header = FileHeader::new(qpc_freq, t0_qpc);
        writer.write_all(&header.to_le_bytes())?;
        Ok(Self {
            writer,
            header,
            scratch: Vec::with_capacity(256),
            bytes_written: FILE_HEADER_SIZE as u64,
            records_written: 0,
        })
    }

    pub fn header(&self) -> FileHeader {
        self.header
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written
    }

    pub fn records_written(&self) -> u64 {
        self.records_written
    }

    pub fn write_record(
        &mut self,
        t_us: u64,
        payload: &TelemetryPayload,
    ) -> Result<(), TelemetryError> {
        self.write_record_with_flags(0, t_us, payload)
    }

    pub fn write_record_with_flags(
        &mut self,
        flags: u8,
        t_us: u64,
        payload: &TelemetryPayload,
    ) -> Result<(), TelemetryError> {
        self.scratch.clear();
        encode_payload(payload, &mut self.scratch)?;
        let len =
            u16::try_from(self.scratch.len()).map_err(|_| TelemetryError::PayloadTooLarge {
                len: self.scratch.len(),
            })?;
        let hdr = RecordHeader {
            record_type: payload.record_type() as u8,
            flags,
            len,
            t_us,
        };
        self.writer.write_all(&hdr.to_le_bytes())?;
        self.writer.write_all(&self.scratch)?;
        self.bytes_written += (RECORD_HEADER_SIZE + self.scratch.len()) as u64;
        self.records_written += 1;
        Ok(())
    }

    pub fn write_heartbeat(&mut self, t_us: u64, seq: u32) -> Result<(), TelemetryError> {
        self.write_record(t_us, &TelemetryPayload::Heartbeat { seq })?;
        self.flush()
    }

    pub fn write_raw_record(
        &mut self,
        record_type: u8,
        flags: u8,
        t_us: u64,
        payload: &[u8],
    ) -> Result<(), TelemetryError> {
        let len = u16::try_from(payload.len())
            .map_err(|_| TelemetryError::PayloadTooLarge { len: payload.len() })?;
        let hdr = RecordHeader {
            record_type,
            flags,
            len,
            t_us,
        };
        self.writer.write_all(&hdr.to_le_bytes())?;
        self.writer.write_all(payload)?;
        self.bytes_written += (RECORD_HEADER_SIZE + payload.len()) as u64;
        self.records_written += 1;
        Ok(())
    }

    pub fn flush(&mut self) -> Result<(), TelemetryError> {
        self.writer.flush()?;
        Ok(())
    }

    pub fn into_inner(self) -> W {
        self.writer
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadStopReason {
    Eof,

    Truncated { offset: u64 },

    Corrupt { offset: u64, reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeartbeatCheckpoint {
    pub seq: u32,
    pub t_us: u64,

    pub record_index: usize,

    pub end_offset: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecoveredTelemetryLog {
    pub header: FileHeader,
    pub records: Vec<TelemetryRecord>,
    pub unknown_records_skipped: u64,
    pub last_heartbeat: Option<HeartbeatCheckpoint>,
    pub valid_bytes: u64,
    pub stop_reason: ReadStopReason,
}

impl RecoveredTelemetryLog {
    pub fn records_through_last_heartbeat(&self) -> &[TelemetryRecord] {
        match self.last_heartbeat {
            Some(hb) => &self.records[..=hb.record_index],
            None => &[],
        }
    }
}

pub struct TelemetryReader<R: Read> {
    reader: R,
    header: FileHeader,
    payload_buf: Vec<u8>,
    offset: u64,
    records_read: u64,
    unknown_records_skipped: u64,
    last_heartbeat: Option<(u64, u32)>,
}

impl<R: Read> TelemetryReader<R> {
    pub fn open(mut reader: R) -> Result<Self, TelemetryError> {
        let mut hdr_bytes = [0u8; FILE_HEADER_SIZE];
        let n = read_exact_or_eof(&mut reader, &mut hdr_bytes)?;
        if n < FILE_HEADER_SIZE {
            return Err(TelemetryError::TruncatedHeader {
                offset: 0,
                bytes_available: n,
            });
        }
        let header = FileHeader::from_le_bytes(hdr_bytes)?;
        Ok(Self {
            reader,
            header,
            payload_buf: Vec::with_capacity(256),
            offset: FILE_HEADER_SIZE as u64,
            records_read: 0,
            unknown_records_skipped: 0,
            last_heartbeat: None,
        })
    }

    pub fn header(&self) -> FileHeader {
        self.header
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn records_read(&self) -> u64 {
        self.records_read
    }

    pub fn unknown_records_skipped(&self) -> u64 {
        self.unknown_records_skipped
    }

    pub fn last_heartbeat(&self) -> Option<(u64, u32)> {
        self.last_heartbeat
    }

    pub fn next_record(&mut self) -> Result<Option<TelemetryRecord>, TelemetryError> {
        loop {
            let record_offset = self.offset;
            let mut hdr_bytes = [0u8; RECORD_HEADER_SIZE];
            let n = read_exact_or_eof(&mut self.reader, &mut hdr_bytes)?;
            if n == 0 {
                return Ok(None);
            }
            if n < RECORD_HEADER_SIZE {
                return Err(TelemetryError::TruncatedHeader {
                    offset: record_offset,
                    bytes_available: n,
                });
            }

            let hdr = RecordHeader::from_le_bytes(hdr_bytes);
            let payload_len = usize::from(hdr.len);
            self.payload_buf.resize(payload_len, 0);
            let got = read_exact_or_eof(&mut self.reader, &mut self.payload_buf)?;
            if got < payload_len {
                return Err(TelemetryError::TruncatedRecord {
                    offset: record_offset,
                    expected: payload_len,
                    available: got,
                });
            }

            let next_offset = record_offset + (RECORD_HEADER_SIZE + payload_len) as u64;
            let Some(kind) = RecordType::from_u8(hdr.record_type) else {
                self.offset = next_offset;
                self.unknown_records_skipped += 1;
                continue;
            };

            let payload = decode_payload(kind, &self.payload_buf, record_offset)?;
            self.offset = next_offset;
            self.records_read += 1;
            if let TelemetryPayload::Heartbeat { seq } = payload {
                self.last_heartbeat = Some((hdr.t_us, seq));
            }
            return Ok(Some(TelemetryRecord {
                flags: hdr.flags,
                t_us: hdr.t_us,
                payload,
            }));
        }
    }

    pub fn collect_recovering(mut self) -> RecoveredTelemetryLog {
        let mut records = Vec::new();
        let mut last_heartbeat = None;

        let stop_reason = loop {
            match self.next_record() {
                Ok(Some(rec)) => {
                    let idx = records.len();
                    if let TelemetryPayload::Heartbeat { seq } = rec.payload {
                        last_heartbeat = Some(HeartbeatCheckpoint {
                            seq,
                            t_us: rec.t_us,
                            record_index: idx,
                            end_offset: self.offset,
                        });
                    }
                    records.push(rec);
                }
                Ok(None) => break ReadStopReason::Eof,
                Err(
                    TelemetryError::TruncatedHeader { offset, .. }
                    | TelemetryError::TruncatedRecord { offset, .. },
                ) => break ReadStopReason::Truncated { offset },
                Err(TelemetryError::CorruptPayload { offset, reason, .. }) => {
                    break ReadStopReason::Corrupt { offset, reason };
                }
                Err(other) => {
                    break ReadStopReason::Corrupt {
                        offset: self.offset,
                        reason: other.to_string(),
                    };
                }
            }
        };

        RecoveredTelemetryLog {
            header: self.header,
            records,
            unknown_records_skipped: self.unknown_records_skipped,
            last_heartbeat,
            valid_bytes: self.offset,
            stop_reason,
        }
    }
}

pub fn read_recovering<R: Read>(reader: R) -> Result<RecoveredTelemetryLog, TelemetryError> {
    let reader = TelemetryReader::open(reader)?;
    Ok(reader.collect_recovering())
}

fn read_exact_or_eof<R: Read>(reader: &mut R, mut buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0;
    while !buf.is_empty() {
        match reader.read(buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                buf = &mut buf[n..];
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

fn encode_payload(payload: &TelemetryPayload, out: &mut Vec<u8>) -> Result<(), TelemetryError> {
    match payload {
        TelemetryPayload::Move { x, y } => {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
        }
        TelemetryPayload::Button {
            x,
            y,
            button,
            action,
        } => {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.push(*button as u8);
            out.push(*action as u8);
        }
        TelemetryPayload::CursorShape { shape_id, visible } => {
            out.extend_from_slice(&shape_id.to_le_bytes());
            out.push(u8::from(*visible));
        }
        TelemetryPayload::Heartbeat { seq } => {
            out.extend_from_slice(&seq.to_le_bytes());
        }
        TelemetryPayload::CursorShapeDef(v) => encode_cbor(v, out)?,
        TelemetryPayload::WindowBounds(v) => encode_cbor(v, out)?,
        TelemetryPayload::FocusRect(v) => encode_cbor(v, out)?,
        TelemetryPayload::CaretRect(v) => encode_cbor(v, out)?,
        TelemetryPayload::Marker(v) => encode_cbor(v, out)?,
    }
    Ok(())
}

fn encode_cbor<T: Serialize>(value: &T, out: &mut Vec<u8>) -> Result<(), TelemetryError> {
    ciborium::into_writer(value, out).map_err(|e| TelemetryError::CborEncode(e.to_string()))
}

fn decode_payload(
    kind: RecordType,
    bytes: &[u8],
    offset: u64,
) -> Result<TelemetryPayload, TelemetryError> {
    let rt = kind as u8;
    let corrupt = |reason: String| TelemetryError::CorruptPayload {
        offset,
        record_type: rt,
        reason,
    };

    match kind {
        RecordType::Move => {
            let arr: [u8; MOVE_PAYLOAD_LEN] = bytes.try_into().map_err(|_| {
                corrupt(format!(
                    "expected {MOVE_PAYLOAD_LEN} bytes for Move, got {}",
                    bytes.len()
                ))
            })?;
            let x = i32::from_le_bytes([arr[0], arr[1], arr[2], arr[3]]);
            let y = i32::from_le_bytes([arr[4], arr[5], arr[6], arr[7]]);
            Ok(TelemetryPayload::Move { x, y })
        }
        RecordType::Button => {
            let arr: [u8; BUTTON_PAYLOAD_LEN] = bytes.try_into().map_err(|_| {
                corrupt(format!(
                    "expected {BUTTON_PAYLOAD_LEN} bytes for Button, got {}",
                    bytes.len()
                ))
            })?;
            let x = i32::from_le_bytes([arr[0], arr[1], arr[2], arr[3]]);
            let y = i32::from_le_bytes([arr[4], arr[5], arr[6], arr[7]]);
            let button = MouseButton::from_u8(arr[8])
                .ok_or_else(|| corrupt(format!("invalid mouse button code {}", arr[8])))?;
            let action = ButtonAction::from_u8(arr[9])
                .ok_or_else(|| corrupt(format!("invalid button action code {}", arr[9])))?;
            Ok(TelemetryPayload::Button {
                x,
                y,
                button,
                action,
            })
        }
        RecordType::CursorShape => {
            let arr: [u8; CURSOR_SHAPE_PAYLOAD_LEN] = bytes.try_into().map_err(|_| {
                corrupt(format!(
                    "expected {CURSOR_SHAPE_PAYLOAD_LEN} bytes for CursorShape, got {}",
                    bytes.len()
                ))
            })?;
            let shape_id = u32::from_le_bytes([arr[0], arr[1], arr[2], arr[3]]);
            let visible = match arr[4] {
                0 => false,
                1 => true,
                other => return Err(corrupt(format!("invalid cursor visibility flag {other}"))),
            };
            Ok(TelemetryPayload::CursorShape { shape_id, visible })
        }
        RecordType::Heartbeat => {
            let arr: [u8; HEARTBEAT_PAYLOAD_LEN] = bytes.try_into().map_err(|_| {
                corrupt(format!(
                    "expected {HEARTBEAT_PAYLOAD_LEN} bytes for Heartbeat, got {}",
                    bytes.len()
                ))
            })?;
            let seq = u32::from_le_bytes(arr);
            Ok(TelemetryPayload::Heartbeat { seq })
        }
        RecordType::CursorShapeDef => {
            decode_cbor(bytes, offset, rt).map(TelemetryPayload::CursorShapeDef)
        }
        RecordType::WindowBounds => {
            decode_cbor(bytes, offset, rt).map(TelemetryPayload::WindowBounds)
        }
        RecordType::FocusRect => decode_cbor(bytes, offset, rt).map(TelemetryPayload::FocusRect),
        RecordType::CaretRect => decode_cbor(bytes, offset, rt).map(TelemetryPayload::CaretRect),
        RecordType::Marker => decode_cbor(bytes, offset, rt).map(TelemetryPayload::Marker),
    }
}

fn decode_cbor<T: for<'de> Deserialize<'de>>(
    bytes: &[u8],
    offset: u64,
    record_type: u8,
) -> Result<T, TelemetryError> {
    validate_cbor_item(bytes, MAX_CBOR_DEPTH).map_err(|reason| TelemetryError::CorruptPayload {
        offset,
        record_type,
        reason,
    })?;
    let mut slice = bytes;
    let value: T =
        ciborium::from_reader(&mut slice).map_err(|e| TelemetryError::CorruptPayload {
            offset,
            record_type,
            reason: e.to_string(),
        })?;
    if !slice.is_empty() {
        return Err(TelemetryError::CorruptPayload {
            offset,
            record_type,
            reason: format!("{} trailing byte(s) after CBOR item", slice.len()),
        });
    }
    Ok(value)
}

fn validate_cbor_item(bytes: &[u8], max_depth: usize) -> Result<(), String> {
    #[derive(Clone, Copy)]
    enum Container {
        Definite(u64),
        Indefinite,
        IndefiniteString(u8),
        Tag,
    }

    let mut pos: usize = 0;
    let mut consecutive_tags: usize = 0;
    let mut stack: Vec<Container> = Vec::with_capacity(8);
    stack.push(Container::Definite(1));

    while let Some(top) = stack.last_mut() {
        match *top {
            Container::Definite(0) => {
                stack.pop();
                continue;
            }
            Container::Definite(ref mut rem) => {
                *rem -= 1;
            }
            Container::Tag => {
                stack.pop();
            }
            Container::Indefinite => {
                let b = *bytes.get(pos).ok_or("unexpected EOF in CBOR container")?;
                if b == 0xff {
                    pos += 1;
                    consecutive_tags = 0;
                    stack.pop();
                    continue;
                }
            }
            Container::IndefiniteString(expected_major) => {
                let b = *bytes
                    .get(pos)
                    .ok_or("unexpected EOF in indefinite CBOR string")?;
                if b == 0xff {
                    pos += 1;
                    consecutive_tags = 0;
                    stack.pop();
                    continue;
                }
                let major = b >> 5;
                let ai = b & 0x1f;
                if major != expected_major || ai == 31 {
                    return Err("invalid chunk inside indefinite CBOR string".to_string());
                }
                pos += 1;
                let len = read_cbor_arg(bytes, &mut pos, ai)?;
                let len_usize = usize::try_from(len).map_err(|_| "CBOR chunk length overflow")?;
                if bytes.len().saturating_sub(pos) < len_usize {
                    return Err("truncated CBOR string chunk".to_string());
                }
                pos += len_usize;
                continue;
            }
        }

        let initial = *bytes.get(pos).ok_or("unexpected EOF in CBOR item")?;
        pos += 1;
        let major = initial >> 5;
        let ai = initial & 0x1f;

        if major == 6 {
            consecutive_tags += 1;
            if consecutive_tags > max_depth {
                return Err(format!("CBOR tag nesting exceeds limit ({max_depth})"));
            }
        } else {
            consecutive_tags = 0;
        }

        match major {
            0 | 1 => {
                let _ = read_cbor_arg(bytes, &mut pos, ai)?;
            }
            2 | 3 => {
                if ai == 31 {
                    push_depth(&mut stack, Container::IndefiniteString(major), max_depth)?;
                } else {
                    let len = read_cbor_arg(bytes, &mut pos, ai)?;
                    let len_usize =
                        usize::try_from(len).map_err(|_| "CBOR string length overflow")?;
                    if bytes.len().saturating_sub(pos) < len_usize {
                        return Err("truncated CBOR byte/text string".to_string());
                    }
                    pos += len_usize;
                }
            }
            4 => {
                if ai == 31 {
                    push_depth(&mut stack, Container::Indefinite, max_depth)?;
                } else {
                    let count = read_cbor_arg(bytes, &mut pos, ai)?;
                    if count > (bytes.len() - pos) as u64 {
                        return Err("CBOR array length exceeds remaining bytes".to_string());
                    }
                    if count > 0 {
                        push_depth(&mut stack, Container::Definite(count), max_depth)?;
                    }
                }
            }
            5 => {
                if ai == 31 {
                    push_depth(&mut stack, Container::Indefinite, max_depth)?;
                } else {
                    let pairs = read_cbor_arg(bytes, &mut pos, ai)?;
                    let items = pairs.checked_mul(2).ok_or("CBOR map length overflow")?;
                    if items > (bytes.len() - pos) as u64 {
                        return Err("CBOR map length exceeds remaining bytes".to_string());
                    }
                    if items > 0 {
                        push_depth(&mut stack, Container::Definite(items), max_depth)?;
                    }
                }
            }
            6 => {
                let _ = read_cbor_arg(bytes, &mut pos, ai)?;
                push_depth(&mut stack, Container::Tag, max_depth)?;
            }
            7 => {
                if ai == 31 {
                    return Err("unexpected CBOR break byte".to_string());
                }
                read_cbor_simple_arg(bytes, &mut pos, ai)?;
            }
            _ => unreachable!("major type is 3 bits"),
        }
    }

    if pos != bytes.len() {
        return Err(format!(
            "{} trailing byte(s) after CBOR item",
            bytes.len() - pos
        ));
    }
    Ok(())
}

fn push_depth<T>(stack: &mut Vec<T>, item: T, max_depth: usize) -> Result<(), String> {
    if stack.len() > max_depth {
        return Err(format!("CBOR nesting depth exceeds limit ({max_depth})"));
    }
    stack.push(item);
    Ok(())
}

fn read_cbor_arg(bytes: &[u8], pos: &mut usize, ai: u8) -> Result<u64, String> {
    match ai {
        0..=23 => Ok(u64::from(ai)),
        24 => {
            let b = *bytes.get(*pos).ok_or("truncated 1-byte CBOR arg")?;
            *pos += 1;
            Ok(u64::from(b))
        }
        25 => {
            let s = bytes
                .get(*pos..*pos + 2)
                .ok_or("truncated 2-byte CBOR arg")?;
            *pos += 2;
            Ok(u64::from(u16::from_be_bytes([s[0], s[1]])))
        }
        26 => {
            let s = bytes
                .get(*pos..*pos + 4)
                .ok_or("truncated 4-byte CBOR arg")?;
            *pos += 4;
            Ok(u64::from(u32::from_be_bytes([s[0], s[1], s[2], s[3]])))
        }
        27 => {
            let s = bytes
                .get(*pos..*pos + 8)
                .ok_or("truncated 8-byte CBOR arg")?;
            *pos += 8;
            Ok(u64::from_be_bytes([
                s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
            ]))
        }
        _ => Err(format!("invalid CBOR additional info {ai}")),
    }
}

fn read_cbor_simple_arg(bytes: &[u8], pos: &mut usize, ai: u8) -> Result<(), String> {
    let extra = match ai {
        0..=23 => 0,
        24 => 1,
        25 => 2,
        26 => 4,
        27 => 8,
        _ => return Err(format!("invalid CBOR simple/float additional info {ai}")),
    };
    if bytes.len().saturating_sub(*pos) < extra {
        return Err("truncated CBOR simple/float value".to_string());
    }
    *pos += extra;
    Ok(())
}
