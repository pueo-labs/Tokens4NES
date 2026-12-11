-- Exercise the stock editor through Port 1. The host provides tokenizer and
-- integer-model expectations. Rendering is sampled at the end of each frame.
local mt = emu.memType.nesDebug
local ppu = emu.memType.nesPpuDebug
local function read(a) return emu.read(a, mt) end
local function screen(addr, count)
    local out = {}
    for i = 0, count-1 do out[#out+1] = string.char(emu.read(addr+i, ppu)) end
    return table.concat(out)
end
local cases = {}
for line in io.lines(assert(os.getenv("TOKENS4NES_EXPECT_FILE"))) do
    local prompt, ids, token, crc, visible = line:match("^([^|]+)|([^|]+)|(%d+)|(%d+)|(.+)$")
    cases[#cases+1] = {prompt=assert(prompt), ids=ids, token=tonumber(token), crc=tonumber(crc), visible=visible}
end
local case = 1
local moves = {{"a"}, {"right","a"}, {"up","right","right","right","a"}}
local frame, step, next_frame, press_frame = 0, 1, 0, 0
local button, phase, finished = nil, "boot", false
local submitted, cancelled, typed, first_token = 0, 0, 0, false
local receipts = {}
local mode = os.getenv("TOKENS4NES_MODE")
local function finish(code, reason)
    finished = true
    local f = assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"), "w"))
    f:write(reason, "\n", table.concat(receipts,"\n"), "\n")
    f:close()
    local proof = assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"), "w"))
    proof:write(table.concat({"mesen-case-v1", mode, os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code == 0 and "pass" or "fail", emu.getRomInfo().path, os.getenv("TOKENS4NES_ROM_SHA256")}, "\n"), "\n")
    proof:close()
    emu.stop(code)
end
local function tap(key)
    button, press_frame = key, frame
end
emu.addEventCallback(function()
    local keys = {}
    for _, k in ipairs({"a","b","start","up","down","left","right","select"}) do keys[k] = button == k end
    emu.setInput(keys, 0)
end, emu.eventType.inputPolled)

local cb = (emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
emu.addMemoryCallback(function(_,v)
    if finished or v ~= 0x80 then return end
    if phase == "return" then finish(4, "stale generated fragment after cancel"); return end
    if phase ~= "live" or first_token then return end
    local ids = {}
    for i = 0, read(0x67D0)-1 do
        ids[#ids+1] = read(0x67D1+2*i) + 256*read(0x67D2+2*i)
    end
    local c = cases[case]
    if table.concat(ids," ") ~= c.ids then finish(3,"prompt ID mismatch: " .. c.prompt); return end
    local tok = read(0x4E) + 256*read(0x50)
    local crc = read(0x35) + 256*read(0x36)
    if tok ~= c.token or crc ~= c.crc then finish(3,"generated token mismatch: " .. c.prompt); return end
    first_token = true
end, cb, 0x004F)

emu.addEventCallback(function()
    if finished then return end
    frame = frame + 1
    if frame > 18000 then finish(6, "frame limit: " .. phase .. " case " .. case); return end
    if frame == press_frame+2 then button=nil end
    if phase == "boot" and frame == 220 then
        tap("right")
        phase = "open"
    elseif phase == "open" and screen(0x20A2,13) == "PROMPT EDITOR" then
        phase, next_frame = "type", frame+8
    elseif phase == "type" and frame >= next_frame then
        local key = moves[case][step]
        if key then
            tap(key)
            step, next_frame = step+1, frame+8
            if key == "a" then typed=frame; phase="feedback" end
        end
    elseif phase == "feedback" then
        local c = cases[case]
        if screen(0x20E2,#c.prompt) == c.prompt then
            receipts[#receipts+1] = c.prompt .. " type_to_visible=" .. (frame-typed)
            phase, next_frame = "submit", frame+5
        end
    elseif phase == "submit" and frame >= next_frame then
        tap("start")
        phase, submitted, first_token = "live", frame, false
    elseif phase == "live" and first_token then
        local c = cases[case]
        if screen(0x2082,#c.visible) == c.visible then
            receipts[#receipts] = receipts[#receipts] .. " send_to_fragment=" .. (frame-submitted)
            tap("b")
            phase, cancelled = "return", frame
        end
    elseif phase == "return" and screen(0x20A2,13) == "PROMPT EDITOR" then
        local c = cases[case]
        if screen(0x20E2,#c.prompt) == c.prompt then
            receipts[#receipts] = receipts[#receipts] .. " cancel_to_draft=" .. (frame-cancelled)
            if case == #cases then finish(0, "stock editor passed"); return end
            case, step, phase, next_frame = case+1, 1, "type", frame+8
        end
    end
end, emu.eventType.endFrame)
