local mode = os.getenv("TOKENS4NES_MODE")
local frame, accepted, finished = 0, 0, false
local expected = {}
local f = assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"), "r"))
for line in f:lines() do
    local id, step, note = line:match("^(%d+) (%d+) (%d+)$")
    assert(id and step and note)
    expected[#expected+1] = {tonumber(id), tonumber(step), tonumber(note)}
end
f:close()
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
local bar_frame = -1
emu.addMemoryCallback(function(_,val)
    if val > 0 then bar_frame=frame end
end, cb, 0x264)
emu.addMemoryCallback(function(_, val)
    if finished or val==0 or frame<200 then return end
    -- A read-modify-write instruction can expose the old value before the new one.
    if val==accepted then return end
    local row=expected[accepted+1]
    local slot=ram(0x25a)
    if val~=accepted+1 or not row or bar_frame~=frame or ram(0xb1)~=0
        or ram(0x25f)+256*ram(0x260)~=row[1] or slot~=row[2]
        or ram(0x210+slot)~=row[3] then
        finish(5,"music score mismatch at revision "..val)
        return
    end
    accepted=val
end, cb, 0x263)
emu.addEventCallback(function()
    frame=frame+1
    if frame==6150 then
        if accepted~=4 then finish(5,"missing score revision")
        else finish(0,"four token edits matched on their downbeats") end
    end
end,emu.eventType.endFrame)
