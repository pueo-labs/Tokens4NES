-- Observe authored clue text, the retained clue tray, and accusations through Port 1.
local mode=os.getenv("TOKENS4NES_MODE")
local off=mode=="museum-off"
local corrupt=mode=="museum-wrong-clue"
local facts={
    "L: LATCH STILL WIRED SHUT.", "D: OUTLINE IN VELVET DUST.",
    "W: WAX SEAL STILL UNBROKEN.", "T: FRESH DRAG TRACK IN FELT.",
    "S: SILK TIE STILL KNOTTED.", "P: PRINT INSIDE EMPTY STAND."
}
local cases={{1,2,3},{3,1,4},{2,5,1},{5,3,6},{4,1,5},{3,6,5}}
local answers={1,2,0,2,0,1}
local steps={}
local frame, cursor, tap, start, step, done=0,0,nil,220,0,false
local function add(key,verify) steps[#steps+1]={key,verify} end
local function ram(a) return emu.read(a,emu.memType.nesDebug) end
local function tile(a) return emu.read(a,emu.memType.nesPpuDebug) end
local function line(a)
    local t={}
    for i=0,27 do t[#t+1]=string.char(tile(a+i)) end
    return table.concat(t)
end
local function go(target)
    while cursor~=target do
        cursor=(cursor+1)%3
        local wanted=cursor
        add("down",function() return ram(0xB1)==wanted,"cursor" end)
    end
end
if off then add("select",function() return ram(0xB2)==0,"model toggle" end) end
for c=1,6 do
    local case=c
    local seen={}
    go((answers[case]+1)%3)
    add("right",function() return line(0x21a2):find("WRONG CASE",1,true) and ram(0xb3)==0,"wrong accusation" end)
    local order=off and {2,0,1} or {0,1,2}
    for _,ex in ipairs(order) do
        local exhibit=ex
        local fact=cases[case][exhibit+1]
        go(exhibit)
        add("a",function()
            seen[exhibit]=true
            local expected=facts[fact]
            if corrupt and case==1 and exhibit==1 then expected=facts[1] end
            if line(0x21a2):sub(1,#expected)~=expected then return false,"clue mismatch" end
            for item=0,2 do
                local mark=seen[item] and facts[cases[case][item+1]]:byte() or string.byte("?")
                if tile(0x20c5+item*64)~=mark then return false,"tray mismatch" end
            end
            return true
        end)
        if case==1 and exhibit==order[1] then
            go((exhibit+1)%3)
            add("start",function()
                local ptr=ram(0xab)+256*ram(0xac)
                local marks=line(0x2282)
                local expected={"-","-","-"}
                expected[exhibit+1]=facts[fact]:sub(1,1)
                if not marks:find("COMPARE MARKS: "..table.concat(expected," "),1,true) then return false,"unseen or stale hint" end
                if off then return ram(0xb6)==0,"authored request" end
                return ram(0xb6)==1 and ram(ptr+2)+256*ram(ptr+3)==({403,385,291})[exhibit+1],"inspected prompt"
            end)
            if not off then
                add("b",function() return ram(0xb6)==0,"hint cancellation" end)
            end
        end
    end
    go(answers[case])
    add("right",function()
        return ram(0xb3)==1 and ram(0x6f84)==2^case-1 and line(0x21a2):find("SOLVED!",1,true),"verdict"
    end)
    add("b",function()
        return ram(0xb0)==case%6 and ram(0x200)==0 and line(0x21a2):find("WHICH CASE LOST ITS OBJECT?",1,true),"case reset"
    end)
end
local function finish(code,msg)
    done=true
    local f=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    f:write(msg,"\n");f:close()
    local p=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    p:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code==0 and "pass" or "fail",emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    p:close();emu.stop(code)
end
emu.addEventCallback(function()
    local keys={}
    for _,k in ipairs({"a","b","select","start","left","right","up","down"}) do keys[k]=tap==k end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
emu.addEventCallback(function()
    if done then return end
    frame=frame+1
    if frame==start then
        step=step+1
        if step>#steps then finish(0,"six cases, eighteen clues and six wrong accusations passed");return end
        tap=steps[step][1]
    elseif frame==start+2 then tap=nil
    elseif frame==start+(steps[step] and steps[step][1]=="b" and 220 or 10) then
        local ok,reason=steps[step][2]()
        if not ok then finish(5,reason.." at step "..step);return end
        start=frame+3
    end
end,emu.eventType.endFrame)
