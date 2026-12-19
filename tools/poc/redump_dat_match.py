#!/usr/bin/env python3
"""Synthetic demonstration of track-level DAT matching mechanics.

This is a Phase 0 research PoC, not production code and not a claim of Redump
compatibility. It uses a simplified XML shape and a synthetic two-track image;
a real Redump DAT and real media have not been checked.

Run: python3 tools/poc/redump_dat_match.py
"""

from __future__ import annotations

import hashlib
import xml.etree.ElementTree as ET
import zlib

SECTOR = 2352
DATA_SECTORS = 300
PREGAP_SECTORS = 150
AUDIO_SECTORS = 150


def build_synthetic_image() -> tuple[bytes, dict[int, bytes]]:
    data = bytes((i + j) % 256 for i in range(DATA_SECTORS) for j in range(SECTOR))
    pregap = bytes(PREGAP_SECTORS * SECTOR)
    audio = bytes((i * 7 + j) % 256 for i in range(AUDIO_SECTORS) for j in range(SECTOR))
    image = data + pregap + audio
    tracks = {1: data, 2: audio}
    return image, tracks


def hashes(payload: bytes) -> dict[str, str]:
    return {
        "crc": f"{zlib.crc32(payload):08x}",
        "md5": hashlib.md5(payload).hexdigest(),
        "sha1": hashlib.sha1(payload).hexdigest(),
    }


def make_dat(tracks: dict[int, bytes], include: set[int] | None = None) -> bytes:
    root = ET.Element("datafile")
    game = ET.SubElement(root, "game", name="Synthetic (not a Redump entry)")
    for number, payload in tracks.items():
        if include is not None and number not in include:
            continue
        digest = hashes(payload)
        ET.SubElement(
            game,
            "rom",
            name=f"track{number}.bin",
            size=str(len(payload)),
            crc=digest["crc"],
            md5=digest["md5"],
            sha1=digest["sha1"],
        )
    return ET.tostring(root)


def match(dat: bytes, observed: dict[int, bytes]) -> dict[int, str]:
    root = ET.fromstring(dat)
    game = root.find("game")
    if game is None:
        return {}
    result: dict[int, str] = {}
    for rom in game.findall("rom"):
        name = rom.get("name", "")
        number = int(name.removeprefix("track").removesuffix(".bin"))
        if number not in observed:
            result[number] = "MISSING_DATA"
            continue
        digest = hashes(observed[number])
        result[number] = (
            "MATCH"
            if all(rom.get(key) == digest[key] for key in ("crc", "md5", "sha1"))
            else "MISMATCH"
        )
    return result


def overall(result: dict[int, str], expected_tracks: int) -> str:
    """A media-wide verdict requires every expected track to match."""
    if not result:
        return "UNREGISTERED"
    if len(result) < expected_tracks:
        return "PARTIAL"
    if all(value == "MATCH" for value in result.values()):
        return "ALL_TRACKS_MATCH"
    return "NOT_VERIFIED"


def main() -> int:
    _image, tracks = build_synthetic_image()
    full_dat = make_dat(tracks)
    print("full DAT              :", match(full_dat, tracks), overall(match(full_dat, tracks), 2))

    tampered = dict(tracks)
    changed = bytearray(tampered[2])
    changed[100] ^= 0xFF
    tampered[2] = bytes(changed)
    result = match(full_dat, tampered)
    print("one audio byte changed:", result, overall(result, 2))

    partial_dat = make_dat(tracks, include={1})
    result = match(partial_dat, tracks)
    print("DAT without track 2   :", result, overall(result, 2))

    empty_dat = ET.tostring(ET.Element("datafile"))
    result = match(empty_dat, tracks)
    print("not registered        :", result, overall(result, 2))

    # Demonstrate that a matching first track alone is never media-wide success.
    assert overall({1: "MATCH"}, 2) == "PARTIAL"
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
