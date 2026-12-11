local ram = function(a) return emu.read(a,emu.memType.nesDebug) end
local function screen(a,n)
    local s = {}
    for i=0,n-1 do s[#s+1]=string.char(emu.read(a+i,emu.memType.nesPpuDebug)) end
    return table.concat(s)
end
local mode=os.getenv("TOKENS4NES_MODE")
local ids,crcs,recall={},{},{}
local prompt,phrase,next_id,next_crc
for l in io.lines(os.getenv("TOKENS4NES_EXPECT_FILE")) do
    if not prompt then prompt=l
    elseif l:sub(1,4)=="TEXT" then phrase=l:sub(5)
    elseif l:sub(1,6)=="RECALL" then for n in l:gmatch("%d+") do recall[#recall+1]=tonumber(n) end
    elseif l:sub(1,4)=="NEXT" then local a,b=l:match("NEXT (%d+) (%d+)");next_id,next_crc=tonumber(a),tonumber(b)
    else local a,b=l:match("(%d+) (%d+)");ids[#ids+1]=tonumber(a);crcs[#crcs+1]=tonumber(b) end
end
local frame, after, count=0,0,0
local button,until_frame,phase=nil,0,"boot"
local submitted,cancelled,first,wait,menu,kept,ack
local function finish(code,why)
    if phase=="finished" then return end
    phase="finished"
    local f=assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"),"w"))
    f:write(why,"\n")
    if code==0 then f:write("boot choice to visible feedback ",ack-220,", menu ",menu-220,", submit to first token ",first-submitted,
        ", submit to visible phrase ",wait,", cancel to menu ",kept-cancelled," frames\n") end
    f:close()
    f=assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"),"w"))
    f:write(table.concat({"mesen-case-v1",mode,os.getenv("TOKENS4NES_CAPTURE_PFX"),code==0 and "pass" or "fail",
        emu.getRomInfo().path,os.getenv("TOKENS4NES_ROM_SHA256")},"\n"),"\n")
    f:close();emu.stop(code)
end
local function tap(k,step)
    button,until_frame,phase,after=k,frame+3,step,frame+9
end
emu.addEventCallback(function()
    local keys={};if button then keys[button]=true end
    emu.setInput(keys,0)
end,emu.eventType.inputPolled)
local cb=(emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
emu.addMemoryCallback(function(_,v)
    if v~=128 then return end
    local id,crc=ram(0x4e)+256*ram(0x50),ram(0x35)+256*ram(0x36)
    if phase=="live" then
        count=count+1
        if count==1 then first=frame end
        if id~=ids[count] or crc~=crcs[count] then finish(3,"wrong generated card token "..count) end
    elseif phase=="resume" then
        if id~=next_id or crc~=next_crc then finish(3,"wrong continuation")
        else finish(0,"postcard kept and continued") end
    elseif phase=="cancel" or phase=="keep" then finish(3,"late token after returning to cards") end
end,cb,0x4f)
emu.addEventCallback(function()
    frame=frame+1
    if frame==until_frame then button=nil end
    if frame>41000 then finish(6,"timeout in "..phase);return end
    if phase=="menu" and not ack and screen(0x22c2,13)=="OPENING CARDS" then ack=frame end
    if frame<after then return end
    if phase=="boot" and frame==220 then tap("left","menu")
    elseif phase=="menu" and screen(0x2082,14)=="TINY POSTCARDS" then
        menu=frame
        if not ack or ack-220>3 then finish(3,"missing immediate card feedback");return end
        if mode=="card-sea" then tap("right","twist") else tap("down","untwist") end
    elseif phase=="twist" then tap("down","untwist")
    elseif phase=="untwist" and screen(0x21a2,13):find("fell",1,true) then tap("up","choose")
    elseif phase=="choose" and screen(0x21a2,#prompt)==prompt then tap("a","editor")
    elseif phase=="editor" and screen(0x20e2,#prompt)==prompt then tap("a","edited")
    elseif phase=="edited" and screen(0x20e2,#prompt+1)==prompt.."a" then tap("left","upkey")
    elseif phase=="upkey" then tap("up","erase")
    elseif phase=="erase" then tap("a","ready")
    elseif phase=="ready" and screen(0x20e2,#prompt+1)==prompt.." " then tap("start","live"); submitted=frame
    elseif phase=="live" and count==#ids then
        local visible=screen(0x2082,28)..screen(0x20a2,28)
        if visible:find(prompt..phrase,1,true) then wait=frame-submitted;cancelled=frame;tap("left","cancel") end
    elseif phase=="cancel" and screen(0x2082,14)=="TINY POSTCARDS" then
        if ram(0x6fd0)~=#recall then finish(3,"wrong retained context length");return end
        for i,id in ipairs(recall) do
            if ram(0x6fcf+2*i)+256*ram(0x6fd0+2*i)~=id then finish(3,"wrong retained token");return end
        end
        kept=frame;tap("select","keep")
    elseif phase=="keep" and screen(0x2282,28)==phrase..string.rep(" ",28-#phrase) then tap("start","resume") end
end,emu.eventType.endFrame)
