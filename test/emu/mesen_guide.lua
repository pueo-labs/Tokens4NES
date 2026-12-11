-- A normal pad walk through two boards. The world owns the lookup results.
local mode = os.getenv("TOKENS4NES_MODE")
local routes = {
    {"right+b", "POSTS: LIVE TOWN CRIER", 1, 0, false},
    {"right", "M1: MILL OPENS AT DAWN.", 1, 1, true},
    {"down", "HARBOR PIER", 2, 0, false},
    {"left", mode == "guide-wrong-fact" and "M2: ADA TENDS THE MILL." or "P2: JO MENDS THE NETS.", 2, 2, true},
    {"right", "CRIER: WRITING", 2, 0, false},
    {"down", "PINE TRAIL", 3, 0, false},
    {"right", "NO MATCH IN THIS GUIDE.", 3, 0, false},
    {"up", "HARBOR PIER", 2, 0, false},
    {"select", "POSTS: ARCHIVE BOARD", 2, 0, false},
    {"right", "P1: NETS DRY BY NOON.", 2, 1, false},
}
local frame, idx, start, tap, delay, emits, baseline = 0,0,0,nil,220,0,0
local done=false
local function finish(code, msg)
    done=true
    local f=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    f:write(msg,"\n"); f:close()
    local proof=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    proof:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code == 0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    proof:close(); emu.stop(code)
end
local cb=(emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
emu.addMemoryCallback(function(_,v) if v==0x80 then emits=emits+1 end end,cb,0x4F)
emu.addEventCallback(function()
    local keys={}
    for _,k in ipairs({"a","b","select","start","left","right","up","down"}) do keys[k]=tap==k or (tap=="right+b" and (k=="right" or k=="b")) end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
emu.addEventCallback(function()
    if done then return end
    frame=frame+1
    if frame==delay then
        idx=idx+1
        if idx>#routes then finish(0,"two current facts, revoked query, no match and authored lookup passed");return end
        tap,start,baseline=routes[idx][1],frame,emits
    elseif idx>0 and frame==start+2 then tap=nil end
    if idx==0 or frame<=start+4 or delay>frame then return end
    if frame-start>7000 then finish(5,"missing guide result at step "..idx);return end
    if frame%4~=0 then return end
    local r=routes[idx]
    local board=emu.read(0xB0,emu.memType.nesDebug)+1
    if board~=r[3] then return end
    local chars={}
    for i=0,959 do chars[i+1]=string.char(emu.read(0x2000+i,emu.memType.nesPpuDebug)) end
    local screen=table.concat(chars)
    if idx>=6 and idx<=7 and screen:find("P1: NETS DRY BY NOON.",1,true) then finish(4,"stale pier fact");return end
    if r[5] and emits==baseline+1 and mode=="guide-wrong-fact" and idx==4 and screen:find("P2: JO MENDS THE NETS.",1,true) then
        finish(5,"wrong source passage at step 4");return
    end
    if not screen:find(r[2],1,true) then return end
    if idx==1 and (emu.read(0xB5,emu.memType.nesDebug)~=0 or emu.read(0x205,emu.memType.nesDebug)~=0) then finish(4,"admitted cancelled request");return end
    if r[4]~=0 and emu.read(0x202,emu.memType.nesDebug)~=r[4] then finish(4,"unexpected proposed action");return end
    if emits-baseline~=(r[5] and 1 or 0) then finish(4,"unexpected model emissions at step "..idx);return end
    delay=frame+10
end,emu.eventType.endFrame)
