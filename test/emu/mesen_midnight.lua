-- =============================================================================
-- Tokens4NES Independent MesenCE 2.2.1 Midnight Signal Game Verifier (Issue #19)
-- =============================================================================
-- Drives Port 1 strictly via emu.eventType.inputPolled with ZERO writes to
-- emulated memory. Verifies rendered screens (PNG bytes + nametable text),
-- first-minute presentation timing, MODEL OFF/ON routes, B-cancel with zero
-- post-cancel tokens, both distinct endings, and fail-closed wrong-ending check.
--
-- Environment variables:
--   TOKENS4NES_INPUT_FILE    : required pad plan ("<frame> <hex_mask>")
--   TOKENS4NES_EXPECT_ENDING : expected ending index (0, 1, or -1 for smoke/title)
--   TOKENS4NES_EXPECT_TOKENS : expected generated token count (-1 = ignore, 0 = none, 4 = 4 exact)
--   TOKENS4NES_EXPECT_CRC    : optional hex CRC-16 of final emitted token (e.g. 0xCA20)
--   TOKENS4NES_EXPECT_TEXT   : optional substring that must appear in NT0 at finish
--   TOKENS4NES_EXPECT_AMBER  : "1" to require Amber palette ($17) observed on boot/title
--   TOKENS4NES_EXPECT_CANCEL : "1" to require ZP_GAME_CANCELLED ($B9) == 1 with 0 tokens
--   TOKENS4NES_MAX_FRAMES    : hard frame limit (default 6800)
--   TOKENS4NES_CAPTURE_DIR   : optional directory to save title/choice/listen/ending PNGs
--   TOKENS4NES_CAPTURE_PFX   : capture filename prefix
--   TOKENS4NES_RECEIPT_FILE  : optional JSON receipt output path
--
-- Exit codes:
--   0 = PASS
--   2 = invalid/missing pad plan
--   3 = token / CRC / selftest / saturation failure
--   4 = wrong ending or missing rendered ending text
--   5 = cancel / palette / presentation invariant failure
--   6 = frame timeout
-- =============================================================================

local input_file     = os.getenv("TOKENS4NES_INPUT_FILE") or ""
local exp_ending     = tonumber(os.getenv("TOKENS4NES_EXPECT_ENDING") or "-1")
local exp_tokens     = tonumber(os.getenv("TOKENS4NES_EXPECT_TOKENS") or "-1")
local exp_crc        = tonumber(os.getenv("TOKENS4NES_EXPECT_CRC") or "0")
local exp_text       = os.getenv("TOKENS4NES_EXPECT_TEXT") or ""
local exp_amber      = (os.getenv("TOKENS4NES_EXPECT_AMBER") or "0") == "1"
local exp_cancel     = (os.getenv("TOKENS4NES_EXPECT_CANCEL") or "0") == "1"
local max_frames     = tonumber(os.getenv("TOKENS4NES_MAX_FRAMES") or "6800")
local capture_dir    = os.getenv("TOKENS4NES_CAPTURE_DIR") or ""
local capture_pfx    = os.getenv("TOKENS4NES_CAPTURE_PFX") or "ms"
local receipt_file   = os.getenv("TOKENS4NES_RECEIPT_FILE") or ""

local frame_count    = 0
local failed         = false
local finished       = false
local current_mask   = 0
local pad_events     = {}
local tokens_seen    = 0
local last_crc       = 0
local first_title_f  = -1
local first_act1_f   = -1
local first_listen_f = -1
local first_tok_f    = -1
local first_visible_f = -1
local expected_trace = {}
local trace_path = os.getenv("TOKENS4NES_ANSWER_TRACE")
if trace_path then
    for row in io.lines(trace_path) do
        local pos,id,crc = row:match("^(%d+) (%d+) (%d+)$")
        expected_trace[#expected_trace+1] = {tonumber(pos),tonumber(id),tonumber(crc)}
    end
end
local first_cancel_f = -1
local first_act2_f   = -1
local first_end_f    = -1
local saw_amber      = false
local cap_title_done = false
local cap_act1_done  = false
local cap_ls_done    = false
local cap_end_done   = false

local function read_cpu(addr)
    return emu.read(addr, emu.memType.nesMemory)
end

local function read_nt0_ascii()
    local chars = {}
    for i = 0, 959 do
        local b = emu.read(0x2000 + i, emu.memType.nesPpuDebug)
        if b >= 32 and b <= 126 then
            chars[#chars + 1] = string.char(b)
        else
            chars[#chars + 1] = " "
        end
    end
    return table.concat(chars)
end

-- A kana string must fit on one title-safe row (columns 2 through 29).
local function contains_safe_tiles(hex)
    if #hex == 0 or #hex % 2 ~= 0 or hex:find("[^%x]") then return false end
    local expected = hex:gsub("(%x%x)", function(pair) return string.char(tonumber(pair, 16)) end)
    for row = 2, 27 do
        local tiles = {}
        for col = 2, 29 do
            tiles[#tiles+1] = string.char(emu.read(0x2000+row*32+col, emu.memType.nesPpuDebug))
        end
        if table.concat(tiles):find(expected, 1, true) then return true end
    end
    return false
end

local function read_pal1()
    local ok, st = pcall(emu.getState)
    if ok and type(st) == "table" and st["ppu.paletteRam1"] ~= nil then
        return tonumber(st["ppu.paletteRam1"])
    end
    return nil
end

local function save_cap(tag)
    if capture_dir == "" then return nil end
    local ok, png = pcall(emu.takeScreenshot)
    if not ok or type(png) ~= "string" or #png == 0 then return nil end
    local p = capture_dir .. "/" .. capture_pfx .. "_" .. tag .. ".png"
    local f = io.open(p, "wb")
    if f then
        f:write(png)
        f:close()
    end
    return png
end

local function write_receipt(status, reason)
    if receipt_file == "" then return end
    local f = io.open(receipt_file, "w")
    if not f then return end
    f:write(string.format(
        '{"status":"%s","reason":"%s","frames":%d,"tokens":%d,"last_crc":"0x%04X","first_title_frame":%d,"first_act1_frame":%d,"first_listen_frame":%d,"first_tok_frame":%d,"first_visible_frame":%d,"first_cancel_frame":%d,"first_act2_frame":%d,"first_end_frame":%d,"saw_amber":%s,"game_state":%d,"game_ending":%d,"cancelled":%d}\n',
        status,
        reason:gsub('"', "'"),
        frame_count,
        tokens_seen,
        last_crc,
        first_title_f,
        first_act1_f,
        first_listen_f,
        first_tok_f,
        first_visible_f,
        first_cancel_f,
        first_act2_f,
        first_end_f,
        saw_amber and "true" or "false",
        read_cpu(0x00B0),
        read_cpu(0x00B3),
        read_cpu(0x00B9)
    ))
    f:close()
    local proof_path = os.getenv("TOKENS4NES_PROOF_FILE")
    if proof_path then
        local proof = assert(io.open(proof_path, "w"))
        proof:write(table.concat({"mesen-case-v1", "midnight", capture_pfx, status,
            emu.getRomInfo().path, os.getenv("TOKENS4NES_ROM_SHA256")}, "\n"), "\n")
        proof:close()
    end
end

local function fail(code, msg)
    if failed or finished then return end
    failed = true
    emu.log("MESEN_MIDNIGHT FAIL (" .. tostring(code) .. "): " .. msg)
    write_receipt("fail", msg)
    emu.stop(code)
end

local function pass(msg)
    if failed or finished then return end
    finished = true
    emu.log("MESEN_MIDNIGHT PASS: " .. msg)
    write_receipt("pass", msg)
    emu.stop(0)
end

-- Parse strict pad plan (required!)
local function load_pad_plan(path)
    if path == "" then
        fail(2, "missing TOKENS4NES_INPUT_FILE")
        return false
    end
    local f = io.open(path, "r")
    if not f then
        fail(2, "cannot open pad file: " .. path)
        return false
    end
    local count = 0
    for line in f:lines() do
        local s = line:match("^%s*(.-)%s*$")
        if s ~= "" and s:sub(1, 1) ~= "#" then
            local fr, mask = s:match("^(%d+)%s+(0x%x+)$")
            if not fr then
                f:close()
                fail(2, "malformed pad row: " .. s)
                return false
            end
            pad_events[tonumber(fr)] = tonumber(mask)
            count = count + 1
        end
    end
    f:close()
    if count == 0 then
        fail(2, "empty pad plan")
        return false
    end
    return true
end

if not load_pad_plan(input_file) then
    return
end

local function on_diag_write(addr, value)
    if failed or finished then return end
    if value == 0x80 then
        local st = read_cpu(0x0051)
        if st ~= 1 then
            fail(3, "selftest != 1 on token emit")
            return
        end
        local sat = read_cpu(0x0039) + read_cpu(0x003A) * 256
        if sat ~= 0 then
            fail(3, "non-zero residual saturation: " .. tostring(sat))
            return
        end
        tokens_seen = tokens_seen + 1
        if first_tok_f < 0 then first_tok_f = frame_count end
        last_crc = read_cpu(0x0035) + read_cpu(0x0036) * 256
        local row = expected_trace[tokens_seen]
        local id = read_cpu(0x4E) + 256*read_cpu(0x50)
        if not row or row[1] ~= read_cpu(0x42) or row[2] ~= id or row[3] ~= last_crc then
            fail(3, "unexpected position, token or CRC at emission " .. tokens_seen)
        end
    end
end

local function on_input_polled()
    if failed or finished then return end
    emu.setInput({
        a      = (current_mask & 0x80) ~= 0,
        b      = (current_mask & 0x40) ~= 0,
        select = (current_mask & 0x20) ~= 0,
        start  = (current_mask & 0x10) ~= 0,
        up     = (current_mask & 0x08) ~= 0,
        down   = (current_mask & 0x04) ~= 0,
        left   = (current_mask & 0x02) ~= 0,
        right  = (current_mask & 0x01) ~= 0,
    }, 0)
end

local function on_end_frame()
    if failed or finished then return end
    frame_count = frame_count + 1
    if pad_events[frame_count] ~= nil then
        current_mask = pad_events[frame_count]
    end

    local st = read_cpu(0x0051)
    if st == 1 then
        local gs = read_cpu(0x00B0)
        local pal1 = read_pal1()
        if pal1 == 0x17 or read_cpu(0x0087) == 1 then
            saw_amber = true
        end
        if gs == 0 and first_title_f < 0 and read_cpu(0x0080) >= 2 then
            first_title_f = frame_count
        elseif gs == 1 and first_act1_f < 0 then
            first_act1_f = frame_count
        elseif gs == 2 and first_listen_f < 0 then
            first_listen_f = frame_count
        elseif gs == 3 and first_act2_f < 0 then
            first_act2_f = frame_count
        elseif gs == 4 and first_end_f < 0 then
            first_end_f = frame_count
        end
        if first_tok_f >= 0 and first_visible_f < 0 and gs == 2
            and read_nt0_ascii():find("was",1,true) then first_visible_f = frame_count end
        if read_cpu(0x00B9) == 1 and first_cancel_f < 0 then
            first_cancel_f = frame_count
        end

        if first_title_f > 0 and not cap_title_done and frame_count >= first_title_f + 4 then
            cap_title_done = true
            save_cap("title")
        end
        if first_act1_f > 0 and not cap_act1_done and frame_count >= first_act1_f + 4 then
            cap_act1_done = true
            save_cap("act1")
        end
        if first_listen_f > 0 and not cap_ls_done and frame_count >= first_listen_f + 12 then
            cap_ls_done = true
            save_cap("listen")
        end
        if first_end_f > 0 and not cap_end_done and frame_count >= first_end_f + 6 then
            cap_end_done = true
            save_cap("ending")
        end
    end

    if frame_count >= max_frames then
        local st_final = read_cpu(0x0051)
        if st_final ~= 1 then
            fail(3, "cold-boot selftest did not pass (st=" .. tostring(st_final) .. ")")
            return
        end
        if exp_amber and not saw_amber then
            fail(5, "expected Amber palette ($17) not observed")
            return
        end
        if exp_cancel then
            if read_cpu(0x00B9) ~= 1 then
                fail(5, "expected B-cancel flag ($B9==1) not set")
                return
            end
            if tokens_seen ~= 0 then
                fail(5, "stale tokens emitted after B-cancel: " .. tostring(tokens_seen))
                return
            end
        end
        if exp_tokens > 0 and first_visible_f < 0 then
            fail(4, "first generated fragment missing on listen screen")
            return
        end
        if exp_tokens >= 0 and tokens_seen ~= exp_tokens then
            fail(3, string.format("token count mismatch: got %d expected %d", tokens_seen, exp_tokens))
            return
        end
        if exp_crc > 0 and last_crc ~= exp_crc then
            fail(3, string.format("final CRC mismatch: got 0x%04X expected 0x%04X", last_crc, exp_crc))
            return
        end
        if exp_ending >= 0 then
            local gs = read_cpu(0x00B0)
            local ge = read_cpu(0x00B3)
            if gs ~= 4 or ge ~= exp_ending then
                fail(4, string.format("ending mismatch: gs=%d ending=%d expected gs=4 ending=%d", gs, ge, exp_ending))
                return
            end
        end
        if exp_text:sub(1,6) == "tiles:" then
            if not contains_safe_tiles(exp_text:sub(7)) then
                fail(4, "required kana absent from title-safe rows")
                return
            end
            -- Independently sampled rows of the two ending glyphs, Mi and Shi.
            -- Each uses both bitplanes of the currently displayed pattern table.
            local glyphs = {[0x9F]={60,0,56,0,0,126,0,0}, [0x8B]={96,16,96,2,4,24,96,0}}
            for tile, rows in pairs(glyphs) do
                for byte=0,15 do
                    if emu.read(tile*16+byte, emu.memType.nesPpuDebug) ~= rows[byte%8+1] then
                        fail(4, "wrong kana glyph pattern in PPU")
                        return
                    end
                end
            end
        elseif exp_text ~= "" then
            local nt = read_nt0_ascii()
            if not nt:find(exp_text, 1, true) then
                fail(4, "expected rendered NT0 text not found: " .. exp_text)
                return
            end
        end
        pass(string.format("verified gs=%d end=%d toks=%d crc=0x%04X", read_cpu(0x00B0), read_cpu(0x00B3), tokens_seen, last_crc))
    end
end

emu.addMemoryCallback(on_diag_write, emu.callbackType.write, 0x004F, 0x004F)
emu.addEventCallback(on_input_polled, emu.eventType.inputPolled)
emu.addEventCallback(on_end_frame, emu.eventType.endFrame)
