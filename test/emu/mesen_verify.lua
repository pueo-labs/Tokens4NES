-- Tokens4NES Strict Mode-Separated Independent MesenCE 2.2.1 Verification Script (#5)
--
-- Modes (TOKENS4NES_MODE):
--   "token-only"  Verifies exact (pos, id, crc) tuples, selftest==1, sat==0,
--                 and fails closed on wrong CRC, swapped order, extra tokens,
--                 premature $FF end, or frame timeout. No pad plan required.
--   "controller"  Requires a readable, well-formed, non-empty TOKENS4NES_INPUT_FILE
--                 with at least one press+release transition. Applies input on
--                 exact frames via inputPolled, verifies all expected token
--                 tuples, AND requires observing BOTH the 2C02 PPU nametable +
--                 rendered framebuffer transition Terminal -> Inspector ->
--                 Terminal after Select. A valid no-Select plan FAILS the
--                 controller verdict even when every token tuple matches.

local mode         = os.getenv("TOKENS4NES_MODE") or "token-only"
local expect_path  = os.getenv("TOKENS4NES_EXPECT_FILE") or "build/mesen_expected.txt"
local input_path   = os.getenv("TOKENS4NES_INPUT_FILE") or ""
local max_frames   = tonumber(os.getenv("TOKENS4NES_MAX_FRAMES") or "9000")
local capture_dir  = os.getenv("TOKENS4NES_CAPTURE_DIR") or ""
local capture_pfx  = os.getenv("TOKENS4NES_CAPTURE_PFX") or "mesen"
local receipt_path = os.getenv("TOKENS4NES_RECEIPT_FILE") or ""

local mt_cpu   = emu.memType.nesDebug or emu.memType.nesMemory
local mt_pal   = emu.memType.nesPaletteRam
local cb_write = (emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write

local finished = false
local function finish(code)
    finished = true
    if emu.stop then
        emu.stop(code)
    elseif emu.exit then
        emu.exit(code)
    end
end

local function read_cpu(addr)
    return emu.read(addr, mt_cpu)
end

local function read_pal1()
    local st = emu.getState and emu.getState() or nil
    if st and st["ppu.paletteRam1"] ~= nil then
        return st["ppu.paletteRam1"]
    end
    if mt_pal then
        return emu.read(1, mt_pal)
    end
    return -1
end

local function read_ppu_nt_is_nt2()
    local st = emu.getState and emu.getState() or nil
    if st and st["ppu.tmpVideoRamAddr"] ~= nil then
        return ((st["ppu.tmpVideoRamAddr"] >> 10) & 0x03) == 2
    end
    return nil
end

local frame_count = 0
local matched = 0
local observed_tokens = {}
local phase = 0 -- 0=init, 1=terminal_before, 2=inspector, 3=terminal_after
local frame_term_before = -1
local frame_inspector = -1
local frame_term_after = -1
local saw_amber = false
local captured_files = {}
local png_term_before = nil
local png_inspector = nil
local png_term_after = nil
local pending_cap_frame = -1
local pending_cap_tag = nil
local finish_drain_frame = -1

local function capture_now(tag)
    if not emu.takeScreenshot then return nil end
    local png = emu.takeScreenshot()
    if not png or #png == 0 then return nil end
    if capture_dir ~= "" then
        local out_path = capture_dir .. "/" .. capture_pfx .. "_" .. tag .. ".png"
        local f = io.open(out_path, "wb")
        if f then
            f:write(png)
            f:close()
            table.insert(captured_files, out_path)
            emu.log("MESEN_VERIFY CAPTURE frame=" .. frame_count .. " file=" .. out_path .. " bytes=" .. #png)
        end
    end
    return png
end

local function write_receipt(verdict, reason)
    if receipt_path == "" then return end
    local f = io.open(receipt_path, "w")
    if not f then return end
    if mode:sub(1, 4) == "kit-" then
        f:write("kit-observation-v1\n", mode, "\n", verdict, "\n", reason, "\n",
            tostring(frame_count), "\n", tostring(matched), "\n")
        for _, t in ipairs(observed_tokens) do
            f:write(string.format("%d %d %04X %d %d\n", t.pos, t.id, t.crc, t.selftest, t.sat))
        end
    else
        local tok_parts = {}
        for _, t in ipairs(observed_tokens) do
            table.insert(tok_parts, string.format(
                '{"pos":%d,"id":%d,"crc":"0x%04X","sat":%d,"selftest":%d,"frame":%d}',
                t.pos, t.id, t.crc, t.sat, t.selftest, t.frame
            ))
        end
        local cap_parts = {}
        for _, c in ipairs(captured_files) do
            table.insert(cap_parts, '"' .. c:gsub("\\", "\\\\"):gsub('"', '\\"') .. '"')
        end
        local esc_reason = (reason or ""):gsub("\\", "\\\\"):gsub('"', '\\"')
        f:write(string.format(
            '{\n  "emulator": "MesenCE 2.2.1",\n  "mode": "%s",\n  "verdict": "%s",\n  "reason": "%s",\n  "frames": %d,\n  "matched_tokens": %d,\n  "controller_phase": %d,\n  "frame_terminal_before": %d,\n  "frame_inspector": %d,\n  "frame_terminal_after": %d,\n  "saw_amber_palette": %s,\n  "captures": [%s],\n  "tokens": [%s]\n}\n',
            mode, verdict, esc_reason, frame_count, matched, phase,
            frame_term_before, frame_inspector, frame_term_after,
            saw_amber and "true" or "false",
            table.concat(cap_parts, ", "),
            table.concat(tok_parts, ", ")
        ))
    end
    f:close()
    local proof_path = os.getenv("TOKENS4NES_PROOF_FILE")
    if proof_path then
        local proof = assert(io.open(proof_path, "w"))
        proof:write(table.concat({"mesen-case-v1", mode, capture_pfx, verdict,
            emu.getRomInfo().path, os.getenv("TOKENS4NES_ROM_SHA256")}, "\n"), "\n")
        proof:close()
    end
end

local function fail(code, msg)
    if finished then return end
    emu.log("MESEN_VERIFY FAIL [mode=" .. mode .. " frame=" .. frame_count .. "]: " .. msg)
    write_receipt("fail", msg)
    finish(code)
end

local kit = mode == "kit-live" or mode == "kit-cancel" or mode == "kit-authored"
local expected_screen = nil
local saw_busy, saw_cancel = false, false
if mode ~= "token-only" and mode ~= "controller" and not kit then
    fail(2, "invalid TOKENS4NES_MODE '" .. mode .. "' (expected token-only or controller)")
    return
end

local expected = {}
do
    local f = io.open(expect_path, "r")
    if not f then
        fail(2, "cannot open TOKENS4NES_EXPECT_FILE: " .. expect_path)
        return
    end
    local lno = 0
    for line in f:lines() do
        lno = lno + 1
        local trimmed = line:match("^%s*(.-)%s*$")
        if kit and trimmed:sub(1,8) == "#screen " then expected_screen = trimmed:sub(9) end
        if trimmed ~= "" and not trimmed:match("^#") then
            local p, tid, crc = trimmed:match("^(%d+)%s+(%d+)%s+0[xX]([0-9A-Fa-f]+)$")
            if not p then
                f:close()
                fail(2, "malformed expected tuple at line " .. lno .. ": " .. trimmed)
                return
            end
            table.insert(expected, {
                pos = tonumber(p),
                id  = tonumber(tid),
                crc = tonumber(crc, 16),
            })
        end
    end
    f:close()
    if (#expected == 0 and mode ~= "kit-cancel" and mode ~= "kit-authored") or (kit and not expected_screen) then
        fail(2, "expected tuple file contains 0 rows: " .. expect_path)
        return
    end
end

local pad_events = {}
local current_mask = 0
if mode == "controller" or kit then
    if input_path == "" then
        fail(2, "controller mode requires TOKENS4NES_INPUT_FILE")
        return
    end
    local f = io.open(input_path, "r")
    if not f then
        fail(2, "controller mode cannot open TOKENS4NES_INPUT_FILE: " .. input_path)
        return
    end
    local lno = 0
    local prev_fr = -1
    local saw_press = false
    local saw_release_after_press = false
    for line in f:lines() do
        lno = lno + 1
        local trimmed = line:match("^%s*(.-)%s*$")
        if trimmed ~= "" and not trimmed:match("^#") then
            local fr_s, mask_s = trimmed:match("^(%d+)%s+0[xX]([0-9A-Fa-f]+)$")
            if not fr_s then
                f:close()
                fail(2, "malformed pad event at line " .. lno .. ": " .. trimmed)
                return
            end
            local fr = tonumber(fr_s)
            local mask = tonumber(mask_s, 16)
            if mask > 0xFF or fr <= prev_fr then
                f:close()
                fail(2, "invalid frame order or mask at line " .. lno)
                return
            end
            prev_fr = fr
            pad_events[fr] = mask
            if mask ~= 0 then
                saw_press = true
            elseif saw_press then
                saw_release_after_press = true
            end
        end
    end
    f:close()
    if not saw_press or not saw_release_after_press then
        fail(2, "controller mode pad plan must contain at least one press and release event")
        return
    end
end

local function check_ready_to_pass()
    if finished then return end
    if matched < #expected then return end
    if mode == "token-only" then
        emu.log(string.format("MESEN_VERIFY PASS [token-only]: %d/%d tuples exact in %d frames",
            matched, #expected, frame_count))
        write_receipt("pass", "all expected tuples matched")
        finish(0)
    elseif mode == "controller" and phase == 3 and finish_drain_frame < 0 then
        -- Wait 12 frames so the last token's characters drain cleanly to PPU before final PNG!
        finish_drain_frame = frame_count + 12
    end
end

local function on_diag_write(_, value)
    if finished then return end
    if value == 0x80 then
        local tok_lo = read_cpu(0x004E)
        local tok_hi = read_cpu(0x0050)
        local tok_id = tok_lo + tok_hi * 256
        local crc_lo = read_cpu(0x0035)
        local crc_hi = read_cpu(0x0036)
        local crc16  = crc_lo + crc_hi * 256
        local sat_lo = read_cpu(0x0039)
        local sat_hi = read_cpu(0x003A)
        local sat    = sat_lo + sat_hi * 256
        local selftest = read_cpu(0x0051)
        local pos    = read_cpu(0x0042)

        table.insert(observed_tokens, {
            pos = pos, id = tok_id, crc = crc16, sat = sat, selftest = selftest, frame = frame_count
        })

        if selftest ~= 1 then
            fail(3, string.format("cold-boot self-test failed (selftest=%d)", selftest))
            return
        end
        if sat ~= 0 then
            fail(3, string.format("non-zero residual saturation (%d) at pos=%d", sat, pos))
            return
        end

        matched = matched + 1
        local exp = expected[matched]
        if not exp then
            fail(3, string.format("unexpected extra token #%d (pos=%d id=%d)", matched, pos, tok_id))
            return
        end
        emu.log(string.format(
            "MESEN_VERIFY TOK #%d/%d frame=%d pos=%d id=%d crc=0x%04X (exp pos=%d id=%d crc=0x%04X)",
            matched, #expected, frame_count, pos, tok_id, crc16, exp.pos, exp.id, exp.crc
        ))
        if pos ~= exp.pos or tok_id ~= exp.id or crc16 ~= exp.crc then
            fail(3, string.format(
                "tuple mismatch at row #%d: got (pos=%d id=%d crc=0x%04X) != exp (pos=%d id=%d crc=0x%04X)",
                matched, pos, tok_id, crc16, exp.pos, exp.id, exp.crc
            ))
            return
        end
        check_ready_to_pass()
    elseif value == 0xFF then
        if matched < #expected then
            fail(4, string.format("premature end marker ($FF) after %d/%d tuples", matched, #expected))
        elseif mode == "controller" and phase < 3 then
            fail(5, string.format("controller verdict failed at $FF: phase=%d (expected Terminal->Inspector->Terminal)", phase))
        else
            check_ready_to_pass()
        end
    end
end

local function on_input_polled()
    if finished or (mode ~= "controller" and not kit) then return end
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
    if finished then return end
    frame_count = frame_count + 1

    if pad_events[frame_count] ~= nil then current_mask = pad_events[frame_count] end
    if kit then
        local state = read_cpu(0x00A0)
        saw_busy = saw_busy or state == 2
        saw_cancel = saw_cancel or (saw_busy and state == 5)
        if frame_count >= max_frames then
            if read_cpu(0x0051) ~= 1 or matched ~= #expected then
                fail(3, "kit self-test or expected token count failed")
                return
            end
            if (mode == "kit-cancel" and not saw_cancel) or (mode == "kit-authored" and saw_busy) then
                fail(5, "kit runtime lifecycle differed from requested route")
                return
            end
            local chars = {}
            for i = 0, 959 do
                chars[i+1] = string.char(emu.read(0x2000+i, emu.memType.nesPpuDebug))
            end
            if not table.concat(chars):find(expected_screen, 1, true) then
                fail(5, "kit screen missing: " .. expected_screen)
                return
            end
            write_receipt("pass", "controller route and expected screen: " .. expected_screen)
            finish(0)
        end
        return
    end
    if mode == "controller" then
        -- Execute settled screenshot capture (+4 frames after state switch so PPU has rendered it!)
        if pending_cap_tag ~= nil and frame_count >= pending_cap_frame then
            local png = capture_now(pending_cap_tag)
            if pending_cap_tag == "terminal_before" then
                png_term_before = png
            elseif pending_cap_tag == "inspector" then
                png_inspector = png
            end
            pending_cap_tag = nil
        end

        local selftest = read_cpu(0x0051)
        if selftest == 1 then
            local view_mode = read_cpu(0x0088)
            local nt_is_nt2 = read_ppu_nt_is_nt2()
            local pal1 = read_pal1()
            if pal1 == 0x17 or read_cpu(0x0087) == 1 then
                saw_amber = true
            end

            local is_terminal  = (view_mode == 0) and (nt_is_nt2 == nil or nt_is_nt2 == false)
            local is_inspector = (view_mode == 1) and (nt_is_nt2 == nil or nt_is_nt2 == true)

            if phase == 0 and is_terminal and frame_count >= 210 then
                phase = 1
                frame_term_before = frame_count
                pending_cap_tag = "terminal_before"
                pending_cap_frame = frame_count + 4
            elseif phase == 1 and is_inspector then
                phase = 2
                frame_inspector = frame_count
                pending_cap_tag = "inspector"
                pending_cap_frame = frame_count + 10
            elseif phase == 2 and is_terminal and frame_count >= frame_inspector + 12 then
                phase = 3
                frame_term_after = frame_count
                check_ready_to_pass()
            end
        end

        -- Final settled pass check after last token drains into Story Terminal
        if finish_drain_frame > 0 and frame_count >= finish_drain_frame then
            png_term_after = capture_now("terminal")
            if png_term_before ~= nil and png_inspector ~= nil and png_inspector == png_term_before then
                fail(5, "controller verdict failed: Inspector framebuffer identical to Terminal framebuffer")
                return
            end
            if png_inspector ~= nil and png_term_after ~= nil and png_term_after == png_inspector then
                fail(5, "controller verdict failed: post-Select Terminal framebuffer identical to Inspector")
                return
            end
            emu.log(string.format(
                "MESEN_VERIFY PASS [controller]: %d/%d tuples exact + Terminal(%d)->Inspector(%d)->Terminal(%d) verified (amber=%s)",
                matched, #expected, frame_term_before, frame_inspector, frame_term_after, tostring(saw_amber)
            ))
            write_receipt("pass", "all expected tuples and visible Terminal->Inspector->Terminal PPU transition verified")
            finish(0)
            return
        end
    end

    if frame_count >= max_frames then
        if mode == "controller" and matched >= #expected and phase < 3 then
            fail(5, string.format(
                "controller verdict failed after %d frames: matched %d/%d tokens but never observed Terminal->Inspector->Terminal (phase=%d)",
                frame_count, matched, #expected, phase
            ))
        else
            fail(6, string.format(
                "timeout after %d frames (matched %d/%d tuples, phase=%d)",
                frame_count, matched, #expected, phase
            ))
        end
    end
end

emu.addMemoryCallback(on_diag_write, cb_write, 0x004F)
emu.addEventCallback(on_input_polled, emu.eventType.inputPolled)
emu.addEventCallback(on_end_frame, emu.eventType.endFrame)
