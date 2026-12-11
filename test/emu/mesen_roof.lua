-- Follow the visible title, finish a hands-off match and start the next one.
local frame, phase, tap = 0, "title", false
local want = assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"),"r"))
local outcome = assert(want:read("*l"))
want:close()
local function visible(addr, text)
    for i=1,#text do
        if emu.read(addr+i-1,emu.memType.nesPpuDebug) ~= text:byte(i) then return false end
    end
    return true
end
local function finish(code, msg)
    local r=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    r:write(msg,"\n");r:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1",os.getenv("TOKENS4NES_MODE"),os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close();emu.stop(code)
end
emu.addEventCallback(function()
    emu.setInput({start=tap,a=false,b=false,up=false,down=false,left=false,right=false,select=false},0)
end,emu.eventType.inputPolled)
emu.addEventCallback(function()
    frame=frame+1;tap=false
    if frame>2300 then finish(6,"match timed out");return end
    if phase=="title" and frame>50 and visible(0x2046,"TIN ROOF RALLY") then
        tap=true;phase="match"
    elseif phase=="match" and visible(0x2166,"VISITORS WIN") then
        if not visible(0x2166,outcome) then finish(3,"wrong match outcome");return end
        phase="restart"
    elseif phase=="restart" and visible(0x2206,"START  PLAY AGAIN") then
        tap=true;phase="court"
    elseif phase=="court" and visible(0x2083,"HOME:0") then
        finish(0,"completed match and restarted")
    end
end,emu.eventType.endFrame)
