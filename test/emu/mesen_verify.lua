-- ricohlm Fail-Closed Independent Mesen / MesenCE Verification Script (#5)
--
-- Usage (MesenCE 2.2.1+ or Mesen 2 headless testrunner):
--   Mesen --testrunner build/ricohlm_sxrom.nes test/emu/mesen_verify.lua
--
-- Environment variables (all optional; defaults verify BOS-only stock baseline):
--   RICOHLM_EXPECT_FILE    Path to expected tuple file: lines of "pos token_id crc16_hex"
--   RICOHLM_INPUT_FILE     Path to scripted pad replay: lines of "frame button_mask_hex"
--   RICOHLM_MAX_FRAMES     Hard frame-budget timeout (default: 42000 = ~700s NTSC)
--   RICOHLM_TRACE_BOOT     "1" to log reset/warmup/mapper/selftest/first-NMI/first-token
--   RICOHLM_CAPTURE_DIR    Optional directory for PNG framebuffer captures
--
-- Fail-closed rules:
--   - Every emitted (pos, token_id, crc16) MUST match the expected tuple sequence.
--   - Premature end ($FF) before all expected tuples arrive FAILS (emu.stop(1)).
--   - Wrong self-test (!= 1) or non-zero residual saturation FAILS (emu.stop(1)).
--   - Exhausting RICOHLM_MAX_FRAMES before completing expected tuples FAILS (emu.stop(1)).

local expect_path = os.getenv("RICOHLM_EXPECT_FILE") or "build/mesen_expected.txt"
local input_path  = os.getenv("RICOHLM_INPUT_FILE") or ""
local max_frames  = tonumber(os.getenv("RICOHLM_MAX_FRAMES") or "42000")
local trace_boot  = (os.getenv("RICOHLM_TRACE_BOOT") == "1")
local capture_dir = os.getenv("RICOHLM_CAPTURE_DIR") or ""

local expected = {}
do
    local f = io.open(expect_path, "r")
    if not f then
        emu.log("FAIL: cannot open RICOHLM_EXPECT_FILE: " .. expect_path)
        emu.stop(1)
        return
    end
    for line in f:lines() do
        local p, tid, crc = line:match("^%s*(%d+)%s+(%d+)%s+0x([0-9A-Fa-f]+)%s*$")
        if p then
            table.insert(expected, {
                pos = tonumber(p),
                id  = tonumber(tid),
                crc = tonumber(crc, 16),
            })
        end
    end
    f:close()
    if #expected == 0 then
        emu.log("FAIL: expected tuple file contains 0 rows: " .. expect_path)
        emu.stop(1)
        return
    end
end

-- Optional frame-timed controller script (bitmask: A=80 B=40 Sel=20 St=10 U=08 D=04 L=02 R=01)
local pad_script = {}
if input_path ~= "" then
    local f = io.open(input_path, "r")
    if f then
        for line in f:lines() do
            local fr, mask = line:match("^%s*(%d+)%s+0x([0-9A-Fa-f]+)%s*$")
            if fr then
                pad_script[tonumber(fr)] = tonumber(mask, 16)
            end
        end
        f:close()
    end
end

local frame_count = 0
local matched = 0
local saw_nmi = false
local saw_selftest = false
local failed = false

local function fail(msg)
    if failed then return end
    failed = true
    emu.log("MESEN_VERIFY FAIL [frame=" .. frame_count .. "]: " .. msg)
    emu.stop(1)
end

local function on_diag_write(addr, value)
    if failed then return end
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

        if selftest ~= 1 then
            fail(string.format("cold-boot self-test failed (selftest=%d)", selftest))
            return
        end
        if sat ~= 0 then
            fail(string.format("non-zero residual saturation (%d) at pos=%d", sat, pos))
            return
        end

        matched = matched + 1
        local exp = expected[matched]
        if not exp then
            fail(string.format("unexpected extra token #%d (pos=%d id=%d)", matched, pos, tok_id))
            return
        end
        emu.log(string.format(
            "MESEN_VERIFY TOK #%d/%d frame=%d pos=%d id=%d crc=0x%04X (exp pos=%d id=%d crc=0x%04X)",
            matched, #expected, frame_count, pos, tok_id, crc16, exp.pos, exp.id, exp.crc
        ))
        if pos ~= exp.pos or tok_id ~= exp.id or crc16 ~= exp.crc then
            fail(string.format(
                "tuple mismatch at row #%d: got (pos=%d id=%d crc=0x%04X) != exp (pos=%d id=%d crc=0x%04X)",
                matched, pos, tok_id, crc16, exp.pos, exp.id, exp.crc
            ))
            return
        end

        if matched == #expected then
            emu.log(string.format("MESEN_VERIFY PASS: matched all %d/%d tuples in %d NTSC frames",
                matched, #expected, frame_count))
            emu.stop(0)
        end
    elseif value == 0xFF then
        if matched < #expected then
            fail(string.format("premature end marker ($FF) after %d/%d tuples", matched, #expected))
        else
            emu.stop(0)
        end
    end
end

local function on_end_frame()
    if failed then return end
    frame_count = frame_count + 1
    if trace_boot and not saw_selftest then
        local st = emu.read(0x0051, emu.memType.nesMemory)
        if st ~= 0 then
            saw_selftest = true
            emu.log(string.format("BOOT_TRACE frame=%d selftest=%d mapper=%d",
                frame_count, st, emu.read(0x005E, emu.memType.nesMemory)))
            if st ~= 1 then
                fail("boot self-test reported FAIL (" .. st .. ")")
                return
            end
        end
    end
    local mask = pad_script[frame_count]
    if mask then
        emu.setInput({
            a      = (mask & 0x80) ~= 0,
            b      = (mask & 0x40) ~= 0,
            select = (mask & 0x20) ~= 0,
            start  = (mask & 0x10) ~= 0,
            up     = (mask & 0x08) ~= 0,
            down   = (mask & 0x04) ~= 0,
            left   = (mask & 0x02) ~= 0,
            right  = (mask & 0x01) ~= 0,
        }, 0)
    end
    if frame_count >= max_frames then
        fail(string.format("timeout after %d frames (matched %d/%d tuples)", frame_count, matched, #expected))
    end
end

emu.addMemoryCallback(on_diag_write, emu.callbackType.write, 0x004F)
emu.addEventCallback(on_end_frame, emu.eventType.endFrame)
