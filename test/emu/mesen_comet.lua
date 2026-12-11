local mode=os.getenv("TOKENS4NES_MODE")
local drops=mode=="comet-dropped-input"
local rescue=mode=="comet-rescue" or mode=="comet-rescue-off"
local off=mode=="comet-off" or mode=="comet-rescue-off"
local missed=mode=="comet-missed"
local frame,tap,done,emits=0,nil,false,0
local pads={[132]="a",[140]="down",[182]="a",[190]="down",[232]="a"}
if rescue then pads[232]=nil end
if off then pads[95]="select" end
if drops then pads[140]=nil end
if missed then pads[232]=nil end
local function read(a) return emu.read(a,emu.memType.nesDebug) end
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
emu.addMemoryCallback(function(_,v) if v==0x80 then emits=emits+1 end end,cb,0x4f)
emu.addEventCallback(function()
    local keys={}
    for _,k in ipairs({"a","b","select","start","left","right","up","down"}) do keys[k]=tap==k end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
local observations={[136]={0,10},[144]={1,10},[186]={1,20},[194]={2,20}}
emu.addEventCallback(function()
    if done then return end
    frame=frame+1
    if rescue and read(0xb0)==0 and read(0xb2)==2 and read(0xb3)==21 and not pads.rescued then
        pads[frame]="a"
        pads.rescued=true
    end
    tap=pads[frame] or pads[frame-1]
    local obs=observations[frame]
    if obs and (read(0xb1)~=obs[1] or read(0xb5)~=obs[2] or emits~=0 or read(0xb7)~=0) then
        finish(5,"gameplay edge mismatch at frame "..frame);return
    end
    if frame<300 then return end
    local goal=missed and 20 or 30
    if read(0xb5)~=goal or (read(0x46)==0 and read(0x6f84)~=goal) or read(0x02c3)~=(missed and 3 or 0) then
        finish(5,"shift score or missed lane mismatch");return
    end
    local nt={}
    for i=0,959 do nt[i+1]=string.char(emu.read(0x2000+i,emu.memType.nesPpuDebug)) end
    local shown=table.concat(nt)
    local fact=missed and "LOST LOW." or "ALL HOME."
    if shown:find(fact,1,true) and (shown:find("LAST GATE!",1,true)~=nil)==rescue and emits==(off and 0 or 4) then
        finish(0,"all gameplay edges and shift fact verified");return
    end
    if frame>6500 then finish(5,"sign-off missing") end
end,emu.eventType.endFrame)
