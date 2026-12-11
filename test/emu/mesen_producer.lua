local mode = os.getenv("TOKENS4NES_MODE")
local frame, accepted, finished = 0, 0, false
local function ram(a) return emu.read(a, emu.memType.nesDebug) end
local function finish(code, message)
    if finished then return end
    finished = true
    local file = assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"), "w"))
    file:write(message,"\n"); file:close()
    file = assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"), "w"))
    file:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    file:close()
    emu.stop(code)
end
local cb = (emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
local floor = mode == "producer-floor" or mode == "producer-floor-gap"
local last_bar, silent = nil, false
local lift = mode ~= "producer-space"
local cancel = mode == "producer-cancel" or mode == "producer-missing-cancel"
local expected = lift and {269,353} or {353,353}
local handle, canceled = nil, false
local emitted, stops, edits = 0, 0, 0
emu.addEventCallback(function()
    local keys = {}
    if frame >= 230 and frame < 233 then
        keys[lift and "right" or "left"] = true
        if mode == "producer-floor" then keys.select = true end
    end
    if mode == "producer-cancel" and frame >= 800 and frame < 803 then keys.b = true end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
emu.addMemoryCallback(function(_,value)
    if value == 2 and frame >= 230 and handle == nil then handle = ram(0xa1) end
    if value == 5 and frame >= 800 and handle ~= nil and ram(0xa1) == handle then canceled = true end
end,cb,0xa0)
emu.addMemoryCallback(function(_,value)
    if value ~= 0x80 then return end
    emitted = emitted + 1
    if ram(0x4e) + 256*ram(0x50) ~= expected[emitted] then finish(3,"draft token mismatch") end
end,cb,0x4f)
emu.addMemoryCallback(function(_,value)
    if value ~= 1 or frame < 200 then return end
    edits = edits + 1
    if floor and (emitted ~= 2 or stops ~= 0 or frame < 1976) then finish(5,"floor broke before admission") end
    local onset = lift and 9 or 11
    local pitch = lift and 9 or 8
    if mode == "producer-bad-note" then pitch = pitch + 1 end
    if ram(0x264) ~= 9 or ram(0xb1) ~= 0 or ram(0x210+onset) ~= pitch or ram(0x21f) ~= 10 then
        finish(5,"producer return score mismatch")
    end
end,cb,0x279)
emu.addMemoryCallback(function(_,value)
    if value == 1 and frame > 200 then stops = stops + 1 end
end,cb,0x265)
emu.addMemoryCallback(function(_,value)
    if floor and value==0 and frame>230 and edits==0 then silent=true end
end,cb,0x4015)
emu.addMemoryCallback(function(_,value)
    if not floor or frame<230 or stops>0 then return end
    if last_bar and frame ~= last_bar and (frame-last_bar<111 or frame-last_bar>113) then
        finish(5,"floor broke before admission")
    end
    last_bar=frame
end,cb,0x264)
emu.addEventCallback(function()
    frame = frame + 1
    if frame == 6300 then
        if floor then
            if stops==1 and edits==1 and emitted==2 and not silent then finish(0,"continuous floor with exact two-operation return")
            else finish(5,"floor broke before admission") end
        elseif cancel and not canceled then finish(5,"admitted request never canceled")
        elseif cancel and stops==1 and edits==0 and emitted==0 then finish(0,"cancel returned only the rules take")
        elseif not cancel and stops==2 and edits==1 and emitted==2 then finish(0,"two exact operations and a finished model take")
        else finish(5,"incomplete draft or performance") end
    end
end,emu.eventType.endFrame)
