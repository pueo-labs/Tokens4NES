-- ricohlm Mesen 2 Headless Test-Runner Verification Script
-- Usage:
--   Mesen --testrunner build/ricohlm_sxrom.nes test/emu/mesen_verify.lua
--
-- Traps writes to ZP_DIAG_SIG ($004F) to log T1 layer digests and T2 emitted
-- token IDs + running CRC-16, exiting via emu.stop(0) after target tokens.

local MAX_TOKENS = 8
local emitted = 0

local function on_diag_write(addr, value)
    if value == 0x80 then
        local tok_lo = emu.read(0x004E, emu.memType.nesMemory)
        local tok_hi = emu.read(0x0050, emu.memType.nesMemory)
        local tok_id = tok_lo + tok_hi * 256
        local crc_lo = emu.read(0x0035, emu.memType.nesMemory)
        local crc_hi = emu.read(0x0036, emu.memType.nesMemory)
        local crc16  = crc_lo + crc_hi * 256
        local sat_lo = emu.read(0x0039, emu.memType.nesMemory)
        local sat_hi = emu.read(0x003A, emu.memType.nesMemory)
        local sat    = sat_lo + sat_hi * 256
        local selftest = emu.read(0x0051, emu.memType.nesMemory)
        local pos    = emu.read(0x0042, emu.memType.nesMemory)
        emitted = emitted + 1
        emu.log(string.format(
            "MESEN TOK pos=%d id=%d crc=0x%04X sat=%d selftest=%d",
            pos, tok_id, crc16, sat, selftest
        ))
        if selftest ~= 1 or sat ~= 0 then
            emu.log("FAIL: selftest or saturation check failed")
            emu.stop(1)
        end
        if emitted >= MAX_TOKENS then
            emu.log("PASS: Mesen 2 verification complete")
            emu.stop(0)
        end
    elseif value == 0xFF then
        emu.stop(0)
    end
end

emu.addMemoryCallback(on_diag_write, emu.callbackType.write, 0x004F)
