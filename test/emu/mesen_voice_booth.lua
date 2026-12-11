-- Sample the actual portrait tile bytes and predicted phone on the same frame.
local f=assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"),"r"))
local expected={}
for line in f:lines() do
    local a,b=line:match("^(%d+) (%d+)$")
    assert(a and b)
    expected[#expected+1]={tonumber(a),tonumber(b)}
end
f:close()
local frame,events=0,0
local function finish(code,msg)
    local r=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    r:write(msg,"\n"); r:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1","booth",os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close(); emu.stop(code)
end
emu.addEventCallback(function()
    emu.setInput({up=false,down=false,left=false,right=false,a=false,b=false,start=frame>=60 and frame<=62,select=false},0)
end,emu.eventType.inputPolled)
emu.addEventCallback(function()
    frame=frame+1
    local function ram(a) return emu.read(a,emu.memType.nesDebug) end
    local function ppu(a) return emu.read(a,emu.memType.nesPpuDebug) end
    if frame<60 then return end
    local count=ram(0x19)
    if count~=events then
        if count~=events+1 or not expected[count] then finish(4,"unexpected event count");return end
        local v=expected[count]
        if ram(0x17)~=v[1] or ppu(0x214f)~=v[2] or ppu(0x2150)~=v[2]+1 then
            finish(3,"phone or pose mismatch");return
        end
        events=count
    end
    if events==#expected and ram(0x13)==0 and ppu(0x214f)==0xc5 then finish(0,"complete spoken portrait");return end
    if frame>=240 then finish(5,"portrait timed out") end
end,emu.eventType.endFrame)
