-- Read each completed postcard's 240 PPU tiles after normal controller input.
local mode=os.getenv("TOKENS4NES_MODE")
local fixture=assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"),"r"))
local expected={}
for row in fixture:lines() do
    local s,w,crc=row:match("^(%d) (%d) (%x%x%x%x)$")
    assert(s and tonumber(s)*3+tonumber(w)==#expected)
    expected[#expected+1]=tonumber(crc,16)
end
fixture:close()
assert(#expected==9)
local frame,index,start,tap,emits,done=0,1,220,nil,0,false
local last_emit=0
local function finish(code,msg)
    done=true
    local f=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    f:write(msg,"\n");f:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close();emu.stop(code)
end
local cb=(emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
emu.addMemoryCallback(function(_,v) if v==0x80 then emits=emits+1;last_emit=frame end end,cb,0x4f)
emu.addEventCallback(function()
    local keys={}
    for _,k in ipairs({"a","b","select","start","left","right","up","down"}) do keys[k]=tap==k end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
local function digest()
    local crc=0xffff
    for y=0,9 do for x=0,23 do
        local t=emu.read(0x2104+y*32+x,emu.memType.nesPpuDebug)
        crc=crc~(t<<8)
        for _=1,8 do crc=((crc<<1)~((crc&0x8000)~=0 and 0x1021 or 0))&0xffff end
    end end
    return crc
end
emu.addEventCallback(function()
    if done then return end
    frame=frame+1
    local age=frame-start
    if age==0 and index>1 then tap="right"
    elseif age==6 and index>1 and (index-1)%3==0 then tap="down"
    elseif age==12 then tap="a"
    elseif age==2 or age==8 or age==14 then tap=nil end
    if age>6500 then finish(5,"postcard timeout");return end
    if age<200 or frame-last_emit<40 or emits~=4*index or emu.read(0xb4,emu.memType.nesDebug)~=0 or
        (emu.read(0xb7,emu.memType.nesDebug)&4)~=0 then return end
    if emu.read(0xb0,emu.memType.nesDebug)~=math.floor((index-1)/3) or
        emu.read(0xb1,emu.memType.nesDebug)~=(index-1)%3 then finish(5,"draft selection mismatch");return end
    if emu.read(0x800,emu.memType.nesPpuDebug)~=0 or emu.read(0x800+3,emu.memType.nesPpuDebug)~=0 or
        emu.read(0x870+3,emu.memType.nesPpuDebug)~=0xff then finish(5,"wrong sky or lighthouse pattern");return end
    if digest()~=expected[index] then finish(5,"postcard CRC mismatch at scene "..index);return end
    index=index+1
    if index==10 then finish(0,"nine completed scene CRCs match");return end
    start=frame+12
end,emu.eventType.endFrame)
