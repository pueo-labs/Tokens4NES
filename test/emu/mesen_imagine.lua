-- Type CAT with the first controller and inspect all 256 nametable cells.
local expect = assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"),"rb"))
local pixels = expect:read("*a")
expect:close()
assert(#pixels == 256)
local function finish(code, msg)
    local r=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    r:write(msg,"\n"); r:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1","imagine",os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close(); emu.stop(code)
end
local buttons={"right","right","a","left","left","a","down","down","right","right","right","a","start"}
local frame=0
emu.addEventCallback(function()
    local pad={up=false,down=false,left=false,right=false,a=false,b=false,start=false,select=false}
    if frame>=45 and (frame-45)%6<3 then
        local k=buttons[1+math.floor((frame-45)/6)]
        if k then pad[k]=true end
    end
    emu.setInput(pad,0)
end,emu.eventType.inputPolled)
emu.addEventCallback(function()
    frame=frame+1
    if frame==115 then
        for i=1,3 do
            if emu.read(0x2102+i,emu.memType.nesPpuDebug)~=("CAT"):byte(i) then
                finish(4,"incorrect visible draft"); return
            end
        end
    end
    if frame==240 then
        if emu.read(0x10,emu.memType.nesDebug)~=2 then finish(4,"missing picture"); return end
        for y=0,15 do for x=0,15 do
            if emu.read(0x2108+32*y+x,emu.memType.nesPpuDebug)~=pixels:byte(1+16*y+x) then
                finish(3,"wrong visible tile"); return
            end
        end end
        finish(0,"256 exact visible tiles")
    end
end,emu.eventType.endFrame)
