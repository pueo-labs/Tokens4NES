-- Port 1 SYS editor regression. One action per 30 frames leaves time for the
-- CPU encoder and the three separately drawn keyboard rows. Read-only probes.
local mt = emu.memType.nesDebug
local function read(addr) return emu.read(addr, mt) end
local function text(addr, len, memory)
    local chars = {}
    for n = 0, len - 1 do chars[#chars + 1] = string.char(emu.read(addr + n, memory)) end
    return table.concat(chars)
end

local actions = {}
local checks = {}
local function press(button, times)
    for _ = 1, times or 1 do actions[#actions + 1] = button end
end
local function expect(tab, editing, live, user, sys, visible, saved)
    checks[#actions] = {tab, editing, live, user, sys, visible, saved}
end
local mode = assert(os.getenv("TOKENS4NES_MODE"))
local token_checks = {}
if mode == "studio-tokens" or mode == "studio-wrong-token" then
    local expected = {}
    for line in io.lines(assert(os.getenv("TOKENS4NES_EXPECT_FILE"))) do
        local prompt, ids = line:match("^([^|]+)|(.+)$")
        expected[prompt] = ids
    end
    local function prompt_check(prompt)
        expect(0, 0, 0, prompt, "", "YOU:" .. prompt .. "_", "")
        token_checks[#actions] = assert(expected[prompt])
    end
    press("up")
    press("left", 3)
    press("a")
    prompt_check("Hi!")
    press("a")
    prompt_check("The moon")
    press("right")
    press("a")
    prompt_check("The moon#")
else
    press("a") -- Make the user's draft distinct from the boot prompt.
    press("select")
    press("right", 3)
    press("a")
    press("a")
    expect(0, 1, 0, "Oncea", "She A", "SYS:She A_", "She ")
    press("up")
    press("left", 3)
    press("a") -- Former NXT position is blank in SYS mode.
    expect(0, mode == "studio-wrong-mode" and 0 or 1, 0, "Oncea", "She A", "SYS:She A_", "She ")
    press("start")
    expect(0, 1, 0, "Oncea", "She A", "EDIT SYS  OK:SAVE SEL:CANCEL", "She ")
    press("select")
    expect(1, 0, 0, "Oncea", "She ", "[AGENT]", "She ")
    press("a")
    press("right")
    press("a")
    expect(0, 1, 0, "Oncea", "She B", "SYS:She B_", "She ")
    press("up")
    press("right", 5)
    press("a") -- OK saves and returns to Agent.
    expect(1, 0, 0, "Oncea", "She B", "[AGENT]", "She B")
    press("a")
    expect(0, 1, 0, "Oncea", "She B", "SYS:She B_", "She B")
    press("select")
    press("select", 3)
    expect(0, 0, 0, "Oncea", "She B", "YOU:Oncea_", "She B")
    press("up")
    press("left", 3)
    for _, prompt in ipairs({"Hi!", "The moon", "One day,", "Hello,", "Once"}) do
        press("a")
        expect(0, 0, 0, prompt, "She B", "YOU:" .. prompt .. "_", "She B")
    end
    press("start")
    expect(0, 0, 1, "Once", "She B", "[AI]", "She B")
end

local frame, step, button, finished = 0, 0, nil, false
local function finish(code, reason)
    finished = true
    local verdict = code == 0 and "pass" or "fail"
    local receipt = assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"), "w"))
    receipt:write(reason, "\n")
    receipt:close()
    local proof = assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"), "w"))
    proof:write(table.concat({"mesen-case-v1", mode, os.getenv("TOKENS4NES_CAPTURE_PFX"),
        verdict, emu.getRomInfo().path, os.getenv("TOKENS4NES_ROM_SHA256")}, "\n"), "\n")
    proof:close()
    emu.stop(code)
end

emu.addEventCallback(function()
    if finished then return end
    local buttons = {}
    for _, key in ipairs({"a","b","up","down","left","right","start","select"}) do
        buttons[key] = key == button
    end
    emu.setInput(buttons, 0)
end, emu.eventType.inputPolled)

emu.addEventCallback(function()
    if finished then return end
    frame = frame + 1
    if frame < 220 then return end
    local phase = (frame - 220) % 30
    if phase == 2 then button = nil end
    if phase ~= 0 then return end
    local expected = checks[step]
    if expected then
        local visible = text(0x2000, 960, emu.memType.nesPpuDebug)
        local actual = {read(0xB0), read(0x279), read(0xB3),
            text(0x231, read(0x241), mt), text(0x242, read(0x252), mt), visible,
            text(0x6F8A, read(0x6F89), mt)}
        for index, wanted in ipairs(expected) do
            local ok = actual[index] == wanted
            if index == 6 then ok = visible:find(wanted, 1, true) ~= nil end
            if not ok then
                finish(5, string.format("step %d field %d expected %s", step, index, tostring(wanted)))
                return
            end
        end
    end
    if token_checks[step] then
        local ids = {}
        for i = 0, read(0x230) - 1 do
            ids[#ids + 1] = read(0x200 + 2*i) + 256*read(0x201 + 2*i)
        end
        if table.concat(ids, " ") ~= token_checks[step] then
            finish(3, "token mismatch at step " .. step)
            return
        end
    end
    step = step + 1
    button = actions[step]
    if not button then finish(0, "SYS save/cancel and Chat presets passed") end
end, emu.eventType.endFrame)
