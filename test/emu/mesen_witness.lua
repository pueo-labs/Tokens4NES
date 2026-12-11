local mode = os.getenv("TOKENS4NES_MODE")
local japanese = mode:find("ja",1,true) ~= nil
local retune = mode:find("retune",1,true) ~= nil
local wrong = mode:find("wrong",1,true) ~= nil
local frame, done = 0,false
local taps = {[210]="down", [230]="a", [270]="a", [315]="a", [345]="a",
              [400]="b", [455]="a", [510]="a", [560]="a"}
if japanese then taps[250]="down" else taps[480]="down" end
if retune then taps[435]="right" end
local function finish(code,msg)
    done=true
    local f=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    f:write(msg,"\n")
    f:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close()
    emu.stop(code)
end
emu.addEventCallback(function()
    local keys = {up=false,down=false,left=false,right=false,a=false,b=false,start=false,select=false}
    local key=taps[frame] or taps[frame-1]
    if key then keys[key]=true end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
emu.addEventCallback(function()
    frame=frame+1
    if done or frame~=610 then return end
    local function ram(a) return emu.read(a,emu.memType.nesDebug) end
    if ram(0xb0)~=3 or ram(0x9d)~=1 or ram(0x9c)~=(japanese and 2 or 1) then
        finish(4,"incomplete two-call route")
        return
    end
    local wanted=japanese and string.char(0x9f,0xa6,58,32,0x86,0x8f,32,0x98,32,0x89,0x83,32,0x99,32,0xab,0x8f,0x8b,0xb4) or "MIRA: 3 TAPS CUED MY TAPE."
    if retune then wanted="" end
    if wrong then wanted="UNRELATED STATION" end
    wanted=wanted..string.rep(" ",28-#wanted)
    for i=1,28 do
        if emu.read(0x22c1+i,emu.memType.nesPpuDebug)~=wanted:byte(i) then
            finish(3,"witness mismatch")
            return
        end
    end
    finish(0,"station row exact")
end,emu.eventType.endFrame)
