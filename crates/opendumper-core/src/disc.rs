//! Optical media and table-of-contents value objects.
//!
//! Range and ordering invariants live here so that every interface shares the
//! same rules. Nothing in this module talks to a device.

use serde::{Deserialize, Serialize};

use crate::error::{ErrorCode, OpenDumperError};

/// Kind of optical media currently recognised.
///
/// The list is intentionally small: it only contains categories that Phase 0
/// requirements name. More specific `PlayStation` / `PC Engine` identification is
/// a later, evidence-backed step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// CD-ROM data disc (Mode 1 or Mode 2 data).
    CdRom,
    /// CD-DA (audio only).
    CdDa,
    /// Mixed Mode CD (data track plus audio tracks).
    MixedMode,
    /// CD-ROM XA.
    ///
    /// Reserved until Mode 2 Form 1/Form 2 evidence is modelled; a TOC alone
    /// cannot classify a disc as XA (Issue #6).
    CdRomXa,
    /// Not identified.
    Unknown,
}

/// Kind of one track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    /// Audio track.
    Audio,
    /// Mode 1 data track.
    Mode1,
    /// Mode 2 data track (form details are recorded separately later).
    Mode2,
}

/// One track described by its physical address range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Track {
    number: u8,
    kind: TrackKind,
    start_lba: i64,
    length_sectors: u32,
}

impl Track {
    /// Create a track.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidArgument`] for track number zero, a
    /// negative start address or a zero length.
    pub fn new(
        number: u8,
        kind: TrackKind,
        start_lba: i64,
        length_sectors: u32,
    ) -> Result<Self, OpenDumperError> {
        if number == 0 {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "track number must be at least 1",
            ));
        }
        if start_lba < 0 {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "track start LBA must not be negative",
            ));
        }
        if length_sectors == 0 {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "track length must be at least one sector",
            ));
        }
        Ok(Self {
            number,
            kind,
            start_lba,
            length_sectors,
        })
    }

    /// Track number (1-based).
    #[must_use]
    pub const fn number(&self) -> u8 {
        self.number
    }

    /// Track kind.
    #[must_use]
    pub const fn kind(&self) -> TrackKind {
        self.kind
    }

    /// First LBA of the track.
    #[must_use]
    pub const fn start_lba(&self) -> i64 {
        self.start_lba
    }

    /// Number of sectors.
    #[must_use]
    pub const fn length_sectors(&self) -> u32 {
        self.length_sectors
    }
}

/// Table of contents for a single-session or multi-session disc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Toc {
    tracks: Vec<Track>,
    lead_out_lba: i64,
}

impl Toc {
    /// Create a TOC and validate ordering invariants.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidArgument`] when tracks are empty, not
    /// strictly ordered, overlapping, or extend past the lead-out.
    pub fn new(tracks: Vec<Track>, lead_out_lba: i64) -> Result<Self, OpenDumperError> {
        if tracks.is_empty() {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "a TOC must contain at least one track",
            ));
        }
        let mut previous_end = 0_i64;
        let mut previous_number = 0_u8;
        for track in &tracks {
            if track.number() <= previous_number {
                return Err(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    "track numbers must be strictly increasing",
                ));
            }
            if track.start_lba() < previous_end {
                return Err(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    "tracks must not overlap and must be ordered by address",
                ));
            }
            previous_end = track
                .start_lba()
                .checked_add(i64::from(track.length_sectors()))
                .ok_or_else(|| {
                    OpenDumperError::new(
                        ErrorCode::InvalidArgument,
                        "track address range overflows",
                    )
                })?;
            previous_number = track.number();
        }
        if previous_end > lead_out_lba {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "tracks extend past the lead-out",
            ));
        }
        Ok(Self {
            tracks,
            lead_out_lba,
        })
    }

    /// Tracks in address order.
    #[must_use]
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Lead-out LBA.
    #[must_use]
    pub const fn lead_out_lba(&self) -> i64 {
        self.lead_out_lba
    }

    /// Classify the disc from its track kinds.
    #[must_use]
    pub fn media_kind(&self) -> MediaKind {
        let has_audio = self.tracks.iter().any(|t| t.kind() == TrackKind::Audio);
        let has_data = self.tracks.iter().any(|t| t.kind() != TrackKind::Audio);
        match (has_audio, has_data) {
            (true, true) => MediaKind::MixedMode,
            (true, false) => MediaKind::CdDa,
            (false, true) => MediaKind::CdRom,
            (false, false) => MediaKind::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(number: u8, start: i64, length: u32) -> Track {
        Track::new(number, TrackKind::Mode1, start, length).unwrap()
    }

    #[test]
    fn rejects_zero_track_number() {
        assert!(Track::new(0, TrackKind::Audio, 0, 1).is_err());
    }

    #[test]
    fn rejects_zero_length() {
        assert!(Track::new(1, TrackKind::Audio, 0, 0).is_err());
    }

    #[test]
    fn rejects_overlapping_tracks() {
        let result = Toc::new(vec![track(1, 0, 10), track(2, 5, 10)], 100);
        assert!(result.is_err());
    }

    #[test]
    fn rejects_overflowing_track_range() {
        let result = Toc::new(vec![track(1, i64::MAX, 1)], i64::MAX);
        assert!(result.is_err());
    }

    #[test]
    fn rejects_tracks_past_lead_out() {
        let result = Toc::new(vec![track(1, 0, 10)], 5);
        assert!(result.is_err());
    }

    #[test]
    fn classifies_mixed_mode() {
        let tracks = vec![
            track(1, 0, 10),
            Track::new(2, TrackKind::Audio, 10, 10).unwrap(),
        ];
        let toc = Toc::new(tracks, 20).unwrap();
        assert_eq!(toc.media_kind(), MediaKind::MixedMode);
    }
}
