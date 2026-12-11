local mode=os.getenv("TOKENS4NES_MODE")
local frame,emits,dac,tap,done=0,0,0,nil,false
local pads={}
local function ram(a) return emu.read(a,emu.memType.nesDebug) end
local function text(a,n)
    local t={}
    for i=0,n-1 do t[i+1]=string.char(emu.read(a+i,emu.memType.nesPpuDebug)) end
    return table.concat(t)
end
local function finish(code,msg)
    done=true
    local f=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"));f:write(msg,"\n");f:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close();emu.stop(code)
end
local cb=(emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
local ids={}
emu.addMemoryCallback(function(_,v)
    if v==0x80 then emits=emits+1;ids[#ids+1]=ram(0x4e)+256*ram(0x50) end
end,cb,0x4f)
emu.addMemoryCallback(function() if frame>210 then dac=dac+1 end end,cb,0x4011)
local function matches_reference()
    local f=assert(io.open(os.getenv("TOKENS4NES_EXPECT_FILE"),"r"))
    local expected=f:read("*l"); f:close()
    return table.concat(ids,",")==expected
end
local turtle=mode=="turtle-walk" or mode=="turtle-dropped" or mode=="turtle-untucked"
local visiting=mode=="turtle-visit" or mode=="turtle-no-call"
local perching,flaps,last_pose,hovered=0,0,nil,false
local hopping=mode=="turtle-hop" or mode=="turtle-no-hop"
local club=mode=="club-isolation" or mode=="club-stale"
local boot=tonumber(mode:match("radio%-boot%-(%d+)"))
if turtle then
    pads={[120]="a",[300]="right",[350]="right",[400]="up",[450]="left",[500]="up",[550]="down"}
    if mode=="turtle-dropped" then pads[400]=nil end
    if mode=="turtle-untucked" then pads[550]=nil end
elseif visiting then
    pads={[120]="a"}
    if mode=="turtle-visit" then pads[360]="select" end
elseif hopping then
    pads={[120]="a",[200]="start"}
    if mode=="turtle-hop" then pads[285]="a" end
elseif mode=="club-live-switch" then
    pads={[215]="select",[245]="a",[360]="select"}
elseif club then
    pads={[215]="select",[230]="start",[245]="a",[360]="select"}
    if mode=="club-stale" then pads[360]=nil end
elseif boot==18 then
    pads={[325]="up",[355]="a"}
elseif mode=="radio-code" then
    -- Fresh edition 01. Select opens the fixed edition 00. Enter octal R22.
    pads={[220]="select",[235]="b",[250]="up",[264]="up",[278]="right",[292]="right",[306]="a",[325]="up",[355]="a"}
end
emu.addEventCallback(function()
    local keys={}
    for _,k in ipairs({"a","b","select","start","left","right","up","down"}) do keys[k]=tap==k end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
local motion={[305]={4,0,1},[355]={5,0,2},[405]={5,1,2},[455]={4,1,2},[505]={4,2,2},[555]={4,2,2}}
emu.addEventCallback(function()
    if done then return end
    frame=frame+1;tap=pads[frame] or pads[frame-1]
    if turtle then
        local v=motion[frame]
        if v and (ram(0xb5)~=1 or ram(0xb0)~=v[1] or ram(0xb2)~=v[2] or ram(0xbf)~=v[3] or ram(0xb3)~=(frame==555 and 1 or 0)) then
            finish(5,"motion mismatch at frame "..frame);return
        end
        if frame==6400 then
            if emits~=4 or not matches_reference() or ram(0xb3)~=1 or ram(0x6f85)~=4 or ram(0x6f87)~=2 then finish(5,"journal or saved walk mismatch")
            else finish(0,"all six live inputs and four journal tokens observed") end
        end
    elseif visiting then
        if frame>=380 and frame<=950 then
            local tile=emu.read(0x2107,emu.memType.nesPpuDebug)
            local wing=emu.read(0x2108,emu.memType.nesPpuDebug)
            if (tile==0xd4 or tile==0xd6) and wing==tile+1 then
                perching=perching+1
                if last_pose and last_pose~=tile then flaps=flaps+1 end
                last_pose=tile
                if perching>=40 and flaps>=4 then hovered=true end
            else
                perching,flaps,last_pose=0,0,nil
            end
        end
        if frame==1000 then
            if not hovered then finish(5,"missing sustained two-pose visit")
            else finish(0,"firefly approached and hovered over the turtle") end
        end
    elseif hopping then
        if frame==313 then
            local lane=text(0x22c2,27)
            if lane:sub(1,8)~="REED HOP" or lane:sub(26,27)~="01" then finish(5,"missed visible crossing");return end
        end
        if frame==6400 then
            if emits~=4 or not matches_reference() or text(0x22c2,27)~=string.rep(" ",27) then finish(5,"journal or landing cleanup mismatch")
            else finish(0,"visible crossing and four exact journal tokens") end
        end
    elseif mode=="club-live-switch" then
        if frame==340 and (ram(0xb4)~=1 or ram(0xb2)~=1) then finish(5,"missing active after-hours request");return end
        if frame==2500 then
            local nt=text(0x2000,960)
            if ram(0xa0)~=5 or ram(0xb4)~=0 or emits~=0 or not nt:find("ALL-AGES",1,true) or nt:find("COMIC:",1,true) or nt:find("FILED TAXES",1,true) then finish(5,"room retained the live request")
            else finish(0,"live room switch cancelled before emission and cleared the stage") end
        end
    elseif club then
        if frame==340 and not text(0x2000,960):find("HECKLER",1,true) then finish(5,"missing source room tag");return end
        if frame==390 then
            local nt=text(0x2000,960)
            if nt:find("HECKLER",1,true) or nt:find("FILED TAXES",1,true) then finish(5,"previous room tag survived")
            elseif not nt:find("ALL-AGES",1,true) then finish(5,"wrong room")
            else finish(0,"after-hours setup and tag cleared in all-ages room") end
        end
    elseif boot and frame==225 then
        local code=string.format("EDITION #%02d R%02o",boot,boot)
        if ram(0xb0)~=boot or not text(0x2042,28):find(code,1,true) then finish(5,"wrong cold edition")
        elseif boot~=18 then finish(0,"cold edition "..boot) end
    elseif (mode=="radio-code" or boot==18) and frame==6500 then
        if ram(0xb0)~=18 or ram(0xb1)~=2 or ram(0xb2)~=0 or ram(0xb3)~=1 or not text(0x2042,28):find("EDITION #18 R22",1,true) or dac~=0 or emits~=4 or not matches_reference() then
            finish(5,"muted edition replay mismatch")
        elseif boot==18 then finish(0,"cold edition 18 with four tokens and zero DAC writes")
        else finish(0,"entered edition 18 with four tokens and zero DAC writes") end
    end
end,emu.eventType.endFrame)
