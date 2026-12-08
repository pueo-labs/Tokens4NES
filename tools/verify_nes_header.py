#!/usr/bin/env python3
"""Validate an assembled NES 2.0 ROM image for ricohlm hardware rules."""

from __future__ import annotations

import sys
from pathlib import Path


def verify_rom(path: Path, expected_mapper: int) -> None:
    data = path.read_bytes()
    if len(data) < 16:
        raise ValueError(f"{path}: file too short ({len(data)} bytes)")
    hdr = data[:16]
    if hdr[0:4] != b"NES\x1a":
        raise ValueError(f"{path}: bad magic {hdr[0:4]!r}")

    # NES 2.0 identifier: bits 2..3 of byte 7 == 0b10
    if (hdr[7] & 0x0C) != 0x08:
        raise ValueError(f"{path}: not an NES 2.0 header (byte7=0x{hdr[7]:02X})")

    prg_banks_16k = hdr[4] | ((hdr[9] & 0x0F) << 8)
    chr_banks_8k = hdr[5] | ((hdr[9] & 0xF0) << 4)
    mapper = ((hdr[6] >> 4) & 0x0F) | (hdr[7] & 0xF0) | ((hdr[8] & 0x0F) << 8)
    battery = bool(hdr[6] & 0x02)

    prg_nvram_shift = (hdr[10] >> 4) & 0x0F
    prg_nvram_bytes = (64 << prg_nvram_shift) if prg_nvram_shift else 0
    chr_ram_shift = hdr[11] & 0x0F
    chr_ram_bytes = (64 << chr_ram_shift) if chr_ram_shift else 0

    expected_size = 16 + prg_banks_16k * 16384 + chr_banks_8k * 8192
    if len(data) != expected_size:
        raise ValueError(f"{path}: size mismatch {len(data)} != expected {expected_size}")
    if mapper != expected_mapper:
        raise ValueError(f"{path}: mapper {mapper} != expected {expected_mapper}")
    if prg_banks_16k != 32:
        raise ValueError(f"{path}: PRG-ROM must be 512 KiB (32 banks), got {prg_banks_16k}")
    if not battery or prg_nvram_bytes != 32768:
        raise ValueError(
            f"{path}: expected 32 KiB battery-backed PRG-RAM, got battery={battery} size={prg_nvram_bytes}"
        )

    if expected_mapper == 1:
        # SXROM: 8 KiB CHR-RAM and Bank 15 == Bank 31 fixed-bank mirror!
        if chr_banks_8k != 0 or chr_ram_bytes != 8192:
            raise ValueError(
                f"{path}: SXROM requires 0 CHR-ROM and 8 KiB CHR-RAM, got {chr_banks_8k} / {chr_ram_bytes}"
            )
        bank15 = data[16 + 15 * 16384 : 16 + 16 * 16384]
        bank31 = data[16 + 31 * 16384 : 16 + 32 * 16384]
        if bank15 != bank31:
            raise ValueError(f"{path}: SXROM fixed-bank mirror mismatch (Bank 15 != Bank 31)!")
        mirror_note = "Bank15==Bank31 mirror OK"
    elif expected_mapper == 5:
        if chr_banks_8k != 1 or chr_ram_bytes != 0:
            raise ValueError(
                f"{path}: EWROM requires 8 KiB CHR-ROM (1 bank) and 0 CHR-RAM, got {chr_banks_8k} / {chr_ram_bytes}"
            )
        mirror_note = "EWROM 8 KiB CHR-ROM OK"
    else:
        raise ValueError(f"Unsupported mapper {expected_mapper}")

    print(
        f"NES 2.0 OK: {path.name} | Mapper {mapper} | PRG {prg_banks_16k*16} KiB | "
        f"PRG-NVRAM {prg_nvram_bytes//1024} KiB | CHR-ROM {chr_banks_8k*8} KiB / "
        f"CHR-RAM {chr_ram_bytes//1024} KiB | {mirror_note}"
    )


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: verify_nes_header.py <rom.nes> <mapper_id>", file=sys.stderr)
        return 1
    verify_rom(Path(sys.argv[1]), int(sys.argv[2]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
