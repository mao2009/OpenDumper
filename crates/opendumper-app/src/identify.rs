//! Platform identification from a dumped CD image.
//!
//! Identification is read-only and best effort. It never changes the dump
//! quality state: a platform match does not make `READ_COMPLETE` into
//! `VERIFIED`, and an unidentifiable disc is still a valid dump.
//!
//! Detectors are based on documented / source-verified signatures:
//! - `PC Engine CD-ROM²`: `PC Engine CD-ROM SYSTEM` at offset 0x20 of the user
//!   data of LBA 1 of the data track (`Aaru` `PCEngine` filesystem, `FBNeo`,
//!   `rcheevos`, `RetroArch` media detection, `pce-mkcd`).
//! - `PlayStation`: ISO 9660 root directory contains `SYSTEM.CNF;1` and its
//!   content has a `BOOT` line pointing at `cdrom:` (`Rustation`, `iris`,
//!   `tonyhax`).
//! - `PS2` is reported as UNSUPPORTED when `SYSTEM.CNF` has `BOOT2` instead.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use opendumper_core::{ErrorCode, MediaKind, OpenDumperError};
use serde::Serialize;

const USER_DATA: usize = 2048;
const PVD_LBA: i64 = 16;
const MAX_DIRECTORY_SECTORS: u64 = 64;
const MAX_SYSTEM_CNF: usize = 64 * 1024;
const DETECTOR_VERSION: &str = "1";

/// Game platform detected from disc content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// Sony `PlayStation` (PS1).
    #[serde(rename = "playstation")]
    PlayStation,
    /// `PC Engine CD-ROM²` / `Super CD-ROM²` family.
    PcEngineCdRom2,
    /// Not identified.
    Unknown,
}

impl Platform {
    /// Stable string form.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PlayStation => "PLAYSTATION",
            Self::PcEngineCdRom2 => "PC_ENGINE_CD_ROM2",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// Physical/logical media type, independent of the game platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    /// CD-ROM data disc.
    CdRom,
    /// CD-DA audio disc.
    CdDa,
    /// Mixed Mode CD.
    MixedMode,
    /// CD-ROM XA.
    CdRomXa,
    /// Not determined.
    Unknown,
}

impl MediaType {
    /// Stable string form.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CdRom => "CD_ROM",
            Self::CdDa => "CD_DA",
            Self::MixedMode => "MIXED_MODE",
            Self::CdRomXa => "CD_ROM_XA",
            Self::Unknown => "UNKNOWN",
        }
    }

    /// Map the core media classification.
    #[must_use]
    pub const fn from_media_kind(kind: MediaKind) -> Self {
        match kind {
            MediaKind::CdRom => Self::CdRom,
            MediaKind::CdDa => Self::CdDa,
            MediaKind::MixedMode => Self::MixedMode,
            MediaKind::CdRomXa => Self::CdRomXa,
            MediaKind::Unknown => Self::Unknown,
        }
    }
}

/// Outcome of identification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentificationStatus {
    /// Sufficient evidence for one platform.
    Identified,
    /// No platform could be determined.
    Unknown,
    /// More than one platform matched.
    Ambiguous,
    /// Platform recognised but outside the supported target list.
    Unsupported,
}

impl IdentificationStatus {
    /// Stable string form.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Identified => "IDENTIFIED",
            Self::Unknown => "UNKNOWN",
            Self::Ambiguous => "AMBIGUOUS",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}

/// One piece of identification evidence. Contains no disc payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdentificationEvidence {
    detector: String,
    detail: String,
}

impl IdentificationEvidence {
    fn new(detector: &str, detail: impl Into<String>) -> Self {
        Self {
            detector: detector.to_string(),
            detail: detail.into(),
        }
    }

    /// Detector name.
    #[must_use]
    pub fn detector(&self) -> &str {
        &self.detector
    }

    /// Human-readable detail.
    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

/// Identification result with its evidence.
///
/// Serialize-only and accessor-only, like the other validated result types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Identification {
    platform: Platform,
    media_type: MediaType,
    status: IdentificationStatus,
    evidence: Vec<IdentificationEvidence>,
    detector_version: String,
}

impl Identification {
    /// Platform.
    #[must_use]
    pub const fn platform(&self) -> Platform {
        self.platform
    }

    /// Media type.
    #[must_use]
    pub const fn media_type(&self) -> MediaType {
        self.media_type
    }

    /// Status.
    #[must_use]
    pub const fn status(&self) -> IdentificationStatus {
        self.status
    }

    /// Evidence collected.
    #[must_use]
    pub fn evidence(&self) -> &[IdentificationEvidence] {
        &self.evidence
    }

    /// Detector version.
    #[must_use]
    pub fn detector_version(&self) -> &str {
        &self.detector_version
    }
}

/// Data track mode as reported by the TOC/backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DataTrackMode {
    /// Mode 1 raw (2352-byte sectors, user data at +16).
    Mode1Raw,
    /// Mode 2 raw (2352-byte sectors, user data at +24).
    Mode2Raw,
    /// Cooked Mode 1 (2048-byte user data).
    Mode1,
    /// Cooked Mode 2.
    Mode2,
    /// Not determined.
    Unknown,
}

impl DataTrackMode {
    fn user_data_offset(self) -> Option<usize> {
        match self {
            Self::Mode1Raw => Some(16),
            Self::Mode2Raw => Some(24),
            Self::Mode1 | Self::Mode2 => Some(0),
            Self::Unknown => None,
        }
    }

    fn sector_size(self) -> Option<u64> {
        match self {
            Self::Mode1Raw | Self::Mode2Raw => Some(2352),
            Self::Mode1 | Self::Mode2 => Some(2048),
            Self::Unknown => None,
        }
    }
}

/// What is proven about the end of a data track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackEnd {
    /// An exclusive end offset proven by a TOC boundary or explicit length.
    Confirmed(u64),
    /// This is the last track and the end of the image is its end.
    FileEnd,
    /// A later track exists but its boundary cannot be established.
    Unknown,
}

/// First data track in the image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataTrack {
    number: u8,
    start_byte: u64,
    end: TrackEnd,
    mode: DataTrackMode,
}

impl DataTrack {
    /// Create a data-track descriptor.
    #[must_use]
    pub const fn new(number: u8, start_byte: u64, mode: DataTrackMode) -> Self {
        Self {
            number,
            start_byte,
            end: TrackEnd::Unknown,
            mode,
        }
    }

    /// Set the proven end state.
    #[must_use]
    pub const fn with_end(mut self, end: TrackEnd) -> Self {
        self.end = end;
        self
    }

    /// Track number.
    #[must_use]
    pub const fn number(&self) -> u8 {
        self.number
    }

    /// Byte offset of the track in the image.
    #[must_use]
    pub const fn start_byte(&self) -> u64 {
        self.start_byte
    }

    /// What is proven about the end of the track.
    #[must_use]
    pub const fn end(&self) -> TrackEnd {
        self.end
    }

    /// Track mode.
    #[must_use]
    pub const fn mode(&self) -> DataTrackMode {
        self.mode
    }
}

/// A read-only image source.
pub trait ImageSource {
    /// Image length in bytes.
    fn len(&self) -> u64;

    /// Read at an absolute byte offset.
    ///
    /// # Errors
    ///
    /// Returns an error for an out-of-range or failing read.
    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, OpenDumperError>;

    /// Whether the image is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// File-backed image source.
pub struct FileImage {
    file: File,
    len: u64,
}

impl FileImage {
    /// Open an image read-only.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be opened or queried.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenDumperError> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self { file, len })
    }
}

impl ImageSource for FileImage {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, OpenDumperError> {
        let end = offset
            .checked_add(u64::try_from(buffer.len()).unwrap_or(u64::MAX))
            .ok_or_else(|| invalid("image read range overflows"))?;
        if end > self.len {
            return Err(invalid("image read past the end"));
        }
        self.file.seek(SeekFrom::Start(offset))?;
        let mut read = 0_usize;
        while read < buffer.len() {
            let count = self.file.read(&mut buffer[read..])?;
            if count == 0 {
                return Err(invalid("short read from image"));
            }
            read += count;
        }
        Ok(read)
    }
}

/// Identify the platform of a dumped image.
///
/// A read failure is recorded as evidence and yields `UNKNOWN`; it does not
/// panic and does not change the dump's quality state.
#[must_use]
pub fn identify(
    image: &mut dyn ImageSource,
    data_track: Option<&DataTrack>,
    media_type: MediaType,
) -> Identification {
    let mut evidence = Vec::new();
    let Some(track) = data_track else {
        evidence.push(IdentificationEvidence::new(
            "layout",
            "no data track was reported",
        ));
        return result(
            Platform::Unknown,
            media_type,
            IdentificationStatus::Unknown,
            evidence,
        );
    };
    if track.mode().user_data_offset().is_none() {
        evidence.push(IdentificationEvidence::new(
            "layout",
            "data track mode is unknown",
        ));
        return result(
            Platform::Unknown,
            media_type,
            IdentificationStatus::Unknown,
            evidence,
        );
    }

    let pce = probe_pce(image, track, &mut evidence);
    let psx = psx_probe(image, track, &mut evidence);

    match (pce, psx) {
        (true, PsxProbe::PlayStation | PsxProbe::PlayStation2 | PsxProbe::Conflict) => result(
            Platform::Unknown,
            media_type,
            IdentificationStatus::Ambiguous,
            evidence,
        ),
        (true, PsxProbe::NotPlayStation) => result(
            Platform::PcEngineCdRom2,
            media_type,
            IdentificationStatus::Identified,
            evidence,
        ),
        (false, PsxProbe::PlayStation) => result(
            Platform::PlayStation,
            media_type,
            IdentificationStatus::Identified,
            evidence,
        ),
        (false, PsxProbe::PlayStation2) => {
            evidence.push(IdentificationEvidence::new(
                "psx-system-cnf",
                "SYSTEM.CNF contains BOOT2 (PS2), which is outside the supported targets",
            ));
            result(
                Platform::Unknown,
                media_type,
                IdentificationStatus::Unsupported,
                evidence,
            )
        }
        (false, PsxProbe::Conflict) => {
            evidence.push(IdentificationEvidence::new(
                "psx-system-cnf",
                "SYSTEM.CNF contains conflicting BOOT and BOOT2 entries",
            ));
            result(
                Platform::Unknown,
                media_type,
                IdentificationStatus::Unknown,
                evidence,
            )
        }
        (false, PsxProbe::NotPlayStation) => result(
            Platform::Unknown,
            media_type,
            IdentificationStatus::Unknown,
            evidence,
        ),
    }
}

/// Result used when the layout already proves that no data track exists.
#[must_use]
pub fn unavailable(media_type: MediaType, reason: &str) -> Identification {
    result(
        Platform::Unknown,
        media_type,
        IdentificationStatus::Unknown,
        vec![IdentificationEvidence::new("layout", reason)],
    )
}

fn result(
    platform: Platform,
    media_type: MediaType,
    status: IdentificationStatus,
    evidence: Vec<IdentificationEvidence>,
) -> Identification {
    Identification {
        platform,
        media_type,
        status,
        evidence,
        detector_version: DETECTOR_VERSION.to_string(),
    }
}

fn probe_pce(
    image: &mut dyn ImageSource,
    track: &DataTrack,
    evidence: &mut Vec<IdentificationEvidence>,
) -> bool {
    let Ok(sector) = read_user_sector(image, track, 1) else {
        evidence.push(IdentificationEvidence::new(
            "pce-ipl",
            "could not read LBA 1 of the data track",
        ));
        return false;
    };
    let signature = b"PC Engine CD-ROM SYSTEM";
    let start = 0x20;
    if sector.get(start..start + signature.len()) == Some(signature) {
        evidence.push(IdentificationEvidence::new(
            "pce-ipl",
            "PC Engine CD-ROM SYSTEM signature at user-data offset 0x20 of LBA 1",
        ));
        true
    } else {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PsxProbe {
    PlayStation,
    PlayStation2,
    Conflict,
    NotPlayStation,
}

fn psx_probe(
    image: &mut dyn ImageSource,
    track: &DataTrack,
    evidence: &mut Vec<IdentificationEvidence>,
) -> PsxProbe {
    let Ok(pvd) = read_user_sector(image, track, PVD_LBA) else {
        evidence.push(IdentificationEvidence::new(
            "iso9660-pvd",
            "could not read the primary volume descriptor",
        ));
        return PsxProbe::NotPlayStation;
    };
    if pvd.first() != Some(&1) || &pvd[1..6] != b"CD001" {
        return PsxProbe::NotPlayStation;
    }
    let root = &pvd[156..156 + 34];
    let Some(root_lba) = le_u32(&root[2..6]) else {
        evidence.push(IdentificationEvidence::new(
            "iso9660-pvd",
            "invalid root directory extent",
        ));
        return PsxProbe::NotPlayStation;
    };
    let Some(root_len) = le_u32(&root[10..14]) else {
        evidence.push(IdentificationEvidence::new(
            "iso9660-pvd",
            "invalid root directory length",
        ));
        return PsxProbe::NotPlayStation;
    };
    let Ok(entries) = read_directory(image, track, i64::from(root_lba), u64::from(root_len)) else {
        evidence.push(IdentificationEvidence::new(
            "iso9660-root",
            "could not read the root directory",
        ));
        return PsxProbe::NotPlayStation;
    };
    let Some((lba, size)) = entries
        .iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(b"SYSTEM.CNF;1"))
        .map(|entry| (entry.lba, entry.size))
    else {
        return PsxProbe::NotPlayStation;
    };
    evidence.push(IdentificationEvidence::new(
        "iso9660-root",
        "SYSTEM.CNF;1 found in the root directory",
    ));
    let Ok(content) = read_file(image, track, lba, size) else {
        evidence.push(IdentificationEvidence::new(
            "psx-system-cnf",
            "SYSTEM.CNF could not be read",
        ));
        return PsxProbe::NotPlayStation;
    };
    let text = String::from_utf8_lossy(&content);
    parse_system_cnf(&text, evidence)
}

fn parse_system_cnf(text: &str, evidence: &mut Vec<IdentificationEvidence>) -> PsxProbe {
    let mut boot = false;
    let mut boot2 = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_uppercase();
        let value = value.trim().to_ascii_lowercase();
        match key.as_str() {
            "BOOT" if value.starts_with("cdrom:") => boot = true,
            "BOOT2" if value.starts_with("cdrom0:") => boot2 = true,
            _ => {}
        }
    }
    match (boot, boot2) {
        (true, false) => {
            evidence.push(IdentificationEvidence::new(
                "psx-system-cnf",
                "SYSTEM.CNF BOOT line references cdrom:",
            ));
            PsxProbe::PlayStation
        }
        (false, true) => PsxProbe::PlayStation2,
        (true, true) => PsxProbe::Conflict,
        (false, false) => PsxProbe::NotPlayStation,
    }
}

struct DirectoryEntry {
    name: Vec<u8>,
    lba: u32,
    size: u32,
}

fn read_directory(
    image: &mut dyn ImageSource,
    track: &DataTrack,
    start_lba: i64,
    length: u64,
) -> Result<Vec<DirectoryEntry>, OpenDumperError> {
    if start_lba < 0 {
        return Err(invalid("negative directory extent"));
    }
    let sectors = length.div_ceil(USER_DATA as u64).min(MAX_DIRECTORY_SECTORS);
    let mut entries = Vec::new();
    for sector in 0..sectors {
        let lba = start_lba
            .checked_add(i64::try_from(sector).map_err(|_| invalid("directory extent overflows"))?)
            .ok_or_else(|| invalid("directory extent overflows"))?;
        let data = read_user_sector(image, track, lba)?;
        let mut offset = 0_usize;
        while offset < data.len() {
            let record_len = usize::from(data[offset]);
            if record_len == 0 {
                break;
            }
            if offset + record_len > data.len() || record_len < 34 {
                return Err(invalid("invalid directory record"));
            }
            let record = &data[offset..offset + record_len];
            let name_len = usize::from(record[32]);
            if 33 + name_len > record.len() {
                return Err(invalid("invalid directory name length"));
            }
            if name_len > 1 {
                let flags = record[25];
                if flags & 0x02 == 0 && flags & 0x80 == 0 {
                    let name = record[33..33 + name_len].to_vec();
                    let lba = le_u32(&record[2..6]).ok_or_else(|| invalid("invalid extent"))?;
                    let size = le_u32(&record[10..14]).ok_or_else(|| invalid("invalid size"))?;
                    entries.push(DirectoryEntry { name, lba, size });
                }
            }
            offset += record_len;
        }
    }
    Ok(entries)
}

fn read_file(
    image: &mut dyn ImageSource,
    track: &DataTrack,
    start_lba: u32,
    size: u32,
) -> Result<Vec<u8>, OpenDumperError> {
    let size = usize::try_from(size).map_err(|_| invalid("file size overflows"))?;
    if size > MAX_SYSTEM_CNF {
        return Err(invalid("file is too large to identify safely"));
    }
    let sectors = size.div_ceil(USER_DATA);
    let mut content = Vec::with_capacity(sectors * USER_DATA);
    for sector in 0..sectors {
        let lba = i64::from(start_lba)
            .checked_add(i64::try_from(sector).map_err(|_| invalid("file extent overflows"))?)
            .ok_or_else(|| invalid("file extent overflows"))?;
        content.extend_from_slice(&read_user_sector(image, track, lba)?);
    }
    content.truncate(size);
    Ok(content)
}

fn read_user_sector(
    image: &mut dyn ImageSource,
    track: &DataTrack,
    lba: i64,
) -> Result<[u8; USER_DATA], OpenDumperError> {
    if lba < 0 {
        return Err(invalid("negative LBA"));
    }
    let sector_size = track
        .mode()
        .sector_size()
        .ok_or_else(|| invalid("unknown sector size"))?;
    let user_offset = track
        .mode()
        .user_data_offset()
        .ok_or_else(|| invalid("unknown user-data offset"))?;
    let track_end = match track.end() {
        TrackEnd::Confirmed(end) => end,
        TrackEnd::FileEnd => image.len(),
        TrackEnd::Unknown => return Err(invalid("track boundary is unknown")),
    };
    if track_end <= track.start_byte() {
        return Err(invalid("track has no readable range"));
    }
    let lba = u64::try_from(lba).map_err(|_| invalid("invalid LBA"))?;
    let sector_start = track
        .start_byte()
        .checked_add(
            lba.checked_mul(sector_size)
                .ok_or_else(|| invalid("LBA overflows"))?,
        )
        .ok_or_else(|| invalid("sector start overflows"))?;
    let sector_end = sector_start
        .checked_add(sector_size)
        .ok_or_else(|| invalid("sector end overflows"))?;
    let user_start = sector_start
        .checked_add(u64::try_from(user_offset).map_err(|_| invalid("user offset overflows"))?)
        .ok_or_else(|| invalid("user-data start overflows"))?;
    let user_end = user_start
        .checked_add(u64::try_from(USER_DATA).map_err(|_| invalid("user size overflows"))?)
        .ok_or_else(|| invalid("user-data end overflows"))?;

    if sector_end > track_end {
        return Err(invalid("sector crosses the track boundary"));
    }
    if sector_end > image.len() {
        return Err(invalid("sector crosses the image boundary"));
    }
    if user_end > sector_end {
        return Err(invalid("user data is outside the sector"));
    }

    let mut sector = vec![0_u8; USER_DATA];
    image.read_at(user_start, &mut sector)?;
    let mut data = [0_u8; USER_DATA];
    data.copy_from_slice(&sector);
    Ok(data)
}

fn le_u32(bytes: &[u8]) -> Option<u32> {
    let bytes: [u8; 4] = bytes.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn invalid(message: &str) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::InvalidArgument, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK_START: u64 = 0;

    struct MemoryImage(Vec<u8>);

    impl MemoryImage {
        fn new(len: usize) -> Self {
            Self(vec![0; len])
        }

        fn write_at(&mut self, offset: usize, bytes: &[u8]) {
            self.0[offset..offset + bytes.len()].copy_from_slice(bytes);
        }
    }

    impl ImageSource for MemoryImage {
        fn len(&self) -> u64 {
            u64::try_from(self.0.len()).unwrap_or(u64::MAX)
        }

        fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, OpenDumperError> {
            let offset = usize::try_from(offset).map_err(|_| invalid("offset too large"))?;
            let end = offset
                .checked_add(buffer.len())
                .ok_or_else(|| invalid("range overflows"))?;
            if end > self.0.len() {
                return Err(invalid("read past end"));
            }
            buffer.copy_from_slice(&self.0[offset..end]);
            Ok(buffer.len())
        }
    }

    fn raw_track(mode: DataTrackMode) -> DataTrack {
        DataTrack::new(1, TRACK_START, mode).with_end(TrackEnd::FileEnd)
    }

    fn write_user_sector_at(
        image: &mut MemoryImage,
        mode: DataTrackMode,
        track_start: u64,
        lba: u64,
        data: &[u8],
    ) {
        let sector_size = mode.sector_size().unwrap();
        let user_offset = mode.user_data_offset().unwrap();
        let offset =
            usize::try_from(track_start + lba * sector_size + u64::try_from(user_offset).unwrap())
                .unwrap();
        image.write_at(offset, data);
    }

    fn write_user_sector(image: &mut MemoryImage, mode: DataTrackMode, lba: u64, data: &[u8]) {
        write_user_sector_at(image, mode, 0, lba, data);
    }

    fn write_ps1_at(image: &mut MemoryImage, track_start: u64) {
        let mode = DataTrackMode::Mode2Raw;
        let mut pvd = [0_u8; USER_DATA];
        pvd[0] = 1;
        pvd[1..6].copy_from_slice(b"CD001");
        pvd[6] = 1;
        pvd[156] = 34;
        pvd[158..162].copy_from_slice(&20_u32.to_le_bytes());
        pvd[166..170].copy_from_slice(&2048_u32.to_le_bytes());
        write_user_sector_at(image, mode, track_start, 16, &pvd);

        let mut root = [0_u8; USER_DATA];
        let name = b"SYSTEM.CNF;1";
        let record_len = 33 + name.len() + 1;
        root[0] = u8::try_from(record_len).unwrap();
        root[2..6].copy_from_slice(&21_u32.to_le_bytes());
        root[10..14].copy_from_slice(&64_u32.to_le_bytes());
        root[32] = u8::try_from(name.len()).unwrap();
        root[33..33 + name.len()].copy_from_slice(name);
        write_user_sector_at(image, mode, track_start, 20, &root);

        let cnf = b"BOOT = cdrom:\\SLUS_000.00;1\n";
        write_user_sector_at(image, mode, track_start, 21, cnf);
    }

    fn ps1_image(truncate: bool) -> MemoryImage {
        let mut image = MemoryImage::new(32 * 2352);
        let mode = DataTrackMode::Mode2Raw;
        let mut pvd = [0_u8; USER_DATA];
        pvd[0] = 1;
        pvd[1..6].copy_from_slice(b"CD001");
        pvd[6] = 1;
        pvd[156] = 34;
        pvd[158..162].copy_from_slice(&20_u32.to_le_bytes());
        pvd[166..170].copy_from_slice(&2048_u32.to_le_bytes());
        write_user_sector(&mut image, mode, 16, &pvd);

        let mut root = [0_u8; USER_DATA];
        let name = b"SYSTEM.CNF;1";
        let record_len = 33 + name.len() + 1;
        root[0] = u8::try_from(record_len).unwrap();
        root[2..6].copy_from_slice(&21_u32.to_le_bytes());
        root[10..14].copy_from_slice(&64_u32.to_le_bytes());
        root[32] = u8::try_from(name.len()).unwrap();
        root[33..33 + name.len()].copy_from_slice(name);
        write_user_sector(&mut image, mode, 20, &root);

        let cnf = b"BOOT = cdrom:\\SLUS_000.00;1\n";
        write_user_sector(&mut image, mode, 21, cnf);
        if truncate {
            image.0.truncate(17 * 2352);
        }
        image
    }

    fn pce_image() -> MemoryImage {
        let mut image = MemoryImage::new(4 * 2352);
        let mut sector = [0_u8; USER_DATA];
        sector[0x20..0x20 + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
        write_user_sector(&mut image, DataTrackMode::Mode1Raw, 1, &sector);
        image
    }

    #[test]
    fn identifies_playstation() {
        let mut image = ps1_image(false);
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode2Raw)),
            MediaType::MixedMode,
        );
        assert_eq!(result.platform(), Platform::PlayStation);
        assert_eq!(result.status(), IdentificationStatus::Identified);
        assert_eq!(result.media_type(), MediaType::MixedMode);
        assert!(
            result
                .evidence()
                .iter()
                .any(|item| item.detector() == "psx-system-cnf")
        );
    }

    #[test]
    fn identifies_pc_engine() {
        let mut image = pce_image();
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode1Raw)),
            MediaType::MixedMode,
        );
        assert_eq!(result.platform(), Platform::PcEngineCdRom2);
        assert_eq!(result.status(), IdentificationStatus::Identified);
    }

    #[test]
    fn handles_data_track_after_an_audio_track() {
        let mut image = MemoryImage::new(16 * 2352 + 32 * 2352);
        let track = DataTrack::new(2, 16 * 2352, DataTrackMode::Mode2Raw);
        let mut pvd = [0_u8; USER_DATA];
        pvd[0] = 1;
        pvd[1..6].copy_from_slice(b"CD001");
        pvd[6] = 1;
        pvd[156] = 34;
        pvd[158..162].copy_from_slice(&16_u32.to_le_bytes());
        pvd[166..170].copy_from_slice(&2048_u32.to_le_bytes());
        let absolute =
            usize::try_from(track.start_byte()).unwrap() + usize::try_from(16 * 2352 + 24).unwrap();
        image.write_at(absolute, &pvd);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
        assert_eq!(result.platform(), Platform::Unknown);
    }

    #[test]
    fn unknown_image_is_not_guessed() {
        let mut image = MemoryImage::new(32 * 2352);
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode1Raw)),
            MediaType::MixedMode,
        );
        assert_eq!(result.status(), IdentificationStatus::Unknown);
        assert_eq!(result.platform(), Platform::Unknown);
    }

    #[test]
    fn ambiguous_when_both_signatures_match() {
        let mut image = ps1_image(false);
        let mut pce = [0_u8; USER_DATA];
        pce[0x20..0x20 + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
        write_user_sector(&mut image, DataTrackMode::Mode2Raw, 1, &pce);
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode2Raw)),
            MediaType::MixedMode,
        );
        assert_eq!(result.status(), IdentificationStatus::Ambiguous);
        assert_eq!(result.platform(), Platform::Unknown);
    }

    #[test]
    fn corrupt_pvd_is_unknown() {
        let mut image = ps1_image(false);
        write_user_sector(&mut image, DataTrackMode::Mode2Raw, 16, b"NOTISO");
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode2Raw)),
            MediaType::MixedMode,
        );
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn truncated_image_is_unknown_not_a_panic() {
        let mut image = ps1_image(true);
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode2Raw)),
            MediaType::MixedMode,
        );
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn invalid_track_offset_is_unknown() {
        let mut image = pce_image();
        let track = DataTrack::new(1, u64::MAX, DataTrackMode::Mode1Raw);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn past_end_read_is_rejected() {
        let mut image = MemoryImage::new(1);
        let error = image.read_at(1, &mut [0_u8; 4]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn audio_only_disc_has_no_platform() {
        let mut image = MemoryImage::new(0);
        let result = identify(&mut image, None, MediaType::CdDa);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
        assert_eq!(result.media_type(), MediaType::CdDa);
    }

    #[test]
    fn identification_does_not_carry_a_quality_state() {
        // The result type has no quality field and never sets one.
        let mut image = pce_image();
        let result = identify(
            &mut image,
            Some(&raw_track(DataTrackMode::Mode1Raw)),
            MediaType::MixedMode,
        );
        let json = format!("{result:?}");
        assert!(!json.contains("VERIFIED"));
        assert!(!json.contains("READ_COMPLETE"));
    }

    #[test]
    fn identifies_playstation_after_an_audio_track() {
        let audio = 10_u64;
        let mut image = MemoryImage::new(usize::try_from((audio + 32) * 2352).unwrap());
        let track = DataTrack::new(2, audio * 2352, DataTrackMode::Mode2Raw)
            .with_end(TrackEnd::Confirmed((audio + 32) * 2352));
        write_ps1_at(&mut image, audio * 2352);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.platform(), Platform::PlayStation);
        assert_eq!(result.status(), IdentificationStatus::Identified);
    }

    #[test]
    fn identifies_pc_engine_after_an_audio_track() {
        let audio = 10_u64;
        let mut image = MemoryImage::new(usize::try_from((audio + 4) * 2352).unwrap());
        let track = DataTrack::new(2, audio * 2352, DataTrackMode::Mode1Raw)
            .with_end(TrackEnd::Confirmed((audio + 4) * 2352));
        let mut sector = [0_u8; USER_DATA];
        sector[0x20..0x20 + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
        write_user_sector_at(
            &mut image,
            DataTrackMode::Mode1Raw,
            audio * 2352,
            1,
            &sector,
        );
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.platform(), Platform::PcEngineCdRom2);
        assert_eq!(result.status(), IdentificationStatus::Identified);
    }

    #[test]
    fn does_not_read_past_the_track_end() {
        let mut image = MemoryImage::new(20 * 2352);
        let track =
            DataTrack::new(1, 0, DataTrackMode::Mode1Raw).with_end(TrackEnd::Confirmed(10 * 2352));
        let mut sector = [0_u8; USER_DATA];
        sector[0x20..0x20 + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
        write_user_sector(&mut image, DataTrackMode::Mode1Raw, 10, &sector);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn root_extent_past_track_end_is_unknown() {
        let mut image = ps1_image(false);
        let track =
            DataTrack::new(1, 0, DataTrackMode::Mode2Raw).with_end(TrackEnd::Confirmed(18 * 2352));
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn system_cnf_parsing_is_strict() {
        let mut evidence = Vec::new();
        assert_eq!(
            parse_system_cnf("BOOT = cdrom:\\SLUS_000.00;1\n", &mut evidence),
            PsxProbe::PlayStation
        );
        assert_eq!(
            parse_system_cnf("BOOT2 = cdrom0:\\SLUS_000.00;1\n", &mut evidence),
            PsxProbe::PlayStation2
        );
        assert_eq!(
            parse_system_cnf("  bOoT   =   CDROM:\\X\n", &mut evidence),
            PsxProbe::PlayStation
        );
        assert_eq!(
            parse_system_cnf("BOOT = cdrom0:\\X\n", &mut evidence),
            PsxProbe::NotPlayStation
        );
        assert_eq!(
            parse_system_cnf("BOOT2 = cdrom:\\X\n", &mut evidence),
            PsxProbe::NotPlayStation
        );
        assert_eq!(
            parse_system_cnf(
                "BOOT_INVALID = cdrom:\\X\nBOOTXYZ = cdrom:\\Y\n",
                &mut evidence
            ),
            PsxProbe::NotPlayStation
        );
        assert_eq!(
            parse_system_cnf("# BOOT = cdrom:\\X\n", &mut evidence),
            PsxProbe::NotPlayStation
        );
        assert_eq!(
            parse_system_cnf("BOOT = cdrom:\\X\nBOOT2 = cdrom0:\\Y\n", &mut evidence),
            PsxProbe::Conflict
        );
    }

    #[test]
    fn machine_tokens_are_stable() {
        assert_eq!(
            serde_json::to_string(&Platform::PlayStation).unwrap(),
            "\"playstation\""
        );
        assert_eq!(
            serde_json::to_string(&Platform::PcEngineCdRom2).unwrap(),
            "\"pc_engine_cd_rom2\""
        );
        assert_eq!(
            serde_json::to_string(&MediaType::MixedMode).unwrap(),
            "\"mixed_mode\""
        );
        assert_eq!(
            serde_json::to_string(&IdentificationStatus::Unknown).unwrap(),
            "\"unknown\""
        );
    }

    #[test]
    fn unknown_track_end_is_not_read() {
        let mut image = pce_image();
        let track = DataTrack::new(1, 0, DataTrackMode::Mode1Raw).with_end(TrackEnd::Unknown);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn file_end_uses_the_image_length() {
        let mut image = pce_image();
        let track = DataTrack::new(1, 0, DataTrackMode::Mode1Raw).with_end(TrackEnd::FileEnd);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.platform(), Platform::PcEngineCdRom2);
    }

    #[test]
    fn final_mode1_sector_at_exact_boundary_is_readable() {
        let mut image = pce_image();
        let track =
            DataTrack::new(1, 0, DataTrackMode::Mode1Raw).with_end(TrackEnd::Confirmed(4 * 2352));
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.platform(), Platform::PcEngineCdRom2);
    }

    #[test]
    fn final_mode2_sector_at_exact_boundary_is_readable() {
        let mut image = MemoryImage::new(4 * 2352);
        let mut sector = [0_u8; USER_DATA];
        sector[0x20..0x20 + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
        write_user_sector(&mut image, DataTrackMode::Mode2Raw, 1, &sector);
        let track =
            DataTrack::new(1, 0, DataTrackMode::Mode2Raw).with_end(TrackEnd::Confirmed(4 * 2352));
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.platform(), Platform::PcEngineCdRom2);
    }

    #[test]
    fn one_byte_past_the_track_end_is_rejected() {
        let mut image = pce_image();
        let track = DataTrack::new(1, 0, DataTrackMode::Mode1Raw)
            .with_end(TrackEnd::Confirmed(2 * 2352 - 1));
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn one_byte_past_the_image_end_is_rejected() {
        let mut image = pce_image();
        image.0.truncate(2 * 2352 - 1);
        let track = DataTrack::new(1, 0, DataTrackMode::Mode1Raw).with_end(TrackEnd::FileEnd);
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn sector_offset_overflow_is_rejected() {
        let mut image = pce_image();
        let track = DataTrack::new(1, u64::MAX, DataTrackMode::Mode1Raw)
            .with_end(TrackEnd::Confirmed(u64::MAX));
        let result = identify(&mut image, Some(&track), MediaType::MixedMode);
        assert_eq!(result.status(), IdentificationStatus::Unknown);
    }

    use super::*;
    use crate::dump::DumpResult;
    use opendumper_core::QualityState;
    use std::path::PathBuf;

    fn result(toc: Option<PathBuf>, cue: Option<PathBuf>) -> DumpResult {
        DumpResult {
            backend: "cdrdao".to_string(),
            backend_version: "1.2.4".to_string(),
            toc_path: toc,
            cue_path: cue,
            data_path: PathBuf::from("/out/disc.bin"),
            track_count: 2,
            data_bytes: 4704,
            data_sha256: "00".to_string(),
            quality: QualityState::ReadComplete,
            limitations: Vec::new(),
            identification: unavailable(MediaType::MixedMode, "test"),
        }
    }

    #[test]
    fn toc_output_keeps_toc_path_and_omits_cue_path() {
        let value =
            serde_json::to_value(result(Some(PathBuf::from("/out/disc.toc")), None)).expect("json");
        assert_eq!(value["toc_path"], "/out/disc.toc");
        assert!(value.get("cue_path").is_none(), "cue_path must be omitted");
    }

    #[test]
    fn cue_output_omits_toc_path_and_keeps_cue_path() {
        let value =
            serde_json::to_value(result(None, Some(PathBuf::from("/out/disc.cue")))).expect("json");
        assert!(value.get("toc_path").is_none(), "toc_path must be omitted");
        assert_eq!(value["cue_path"], "/out/disc.cue");
        assert_eq!(value["data_path"], "/out/disc.bin");
    }
}
