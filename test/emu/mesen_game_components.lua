-- Independent game callers. Check their own completion and actual outputs.
local mode=os.getenv("TOKENS4NES_MODE")
local file=assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"),"rb"))
local expected=file:read("*a")
file:close()
local f=0
local function finish(code,msg)
    local r=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    r:write(msg,"\n");r:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close();emu.stop(code)
end
emu.addEventCallback(function()
    emu.setInput({a=f>=60 and f<63,b=false,right=false,left=false,up=false,down=false,select=false,start=false},0)
end,emu.eventType.inputPolled)
local function ram(a)return emu.read(a,emu.memType.nesDebug)end
local function ppu(a)return emu.read(a,emu.memType.nesPpuDebug)end
emu.addEventCallback(function()
    f=f+1
    if f<65 then return end
    if f>700 then finish(5,"game timeout");return end
    if mode=="speech-game" and ram(0x46)==2 then
        if ram(0x47)~=#expected then finish(4,"wrong length");return end
        for i=1,#expected do
            if ram(0x4ff+i)~=expected:byte(i) then finish(3,"wrong game output");return end
        end
        local label="DELIVERED"
        for i=1,#label do
            if ppu(0x20c4+i)~=label:byte(i) then finish(4,"missing delivery");return end
        end
        finish(0,"game output verified")
    elseif mode=="image-game" and ram(0x43)==1 then
        for y=0,63 do for x=0,63 do
            local tile=ppu(0x214c+32*(y//8)+x//8)
            local start=tile*16+y%8
            local bit=7-(x%8)
            local color=((ppu(start)>>bit)&1)|(((ppu(start+8)>>bit)&1)<<1)
            if color~=expected:byte(1+32*(y//2)+x//2) then finish(3,"wrong game output");return end
        end end
        finish(0,"game output verified")
    end
end,emu.eventType.endFrame)
