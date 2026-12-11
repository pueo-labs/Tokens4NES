-- Tokens4NES generic MesenCE driver. Test-only: MesenCE can only be scripted in Lua.
--
-- This file holds no game knowledge, reference values or verdicts. tokens4nes-cli
-- (src/mesen_link.rs) owns every check and drives this script over two named pipes:
-- TOKENS4NES_LINK_IN carries commands, TOKENS4NES_LINK_OUT carries observations.
-- The script syncs at the end of each frame and serves commands until told to run.
--
-- Commands (one per line, numbers in hex unless noted):
--   run N                  emulate N (decimal) more frames, then sync with "f FRAME"
--   pad MASK               Port 1 buttons from the next poll: A B Sel Start Up Down Left Right
--   read TYPE ADDR LEN     reply "= HEX" with LEN bytes of emu.memType[TYPE] at ADDR
--   state KEY              reply "= VALUE" for emu.getState()[KEY], or "= nil"
--   shot PATH              save a screenshot to PATH, reply "= BYTES" (decimal)
--   rom                    reply "= PATH" with the loaded ROM path
--   watch ADDR A:L ...     on each CPU write to ADDR, log "w FRAME ADDR VALUE HEX"
--                          where HEX is the CPU bytes A..A+L-1 read inside the write
--   stop CODE              stop the emulator with exit CODE (decimal)
local cmd = assert(io.open(assert(os.getenv("TOKENS4NES_LINK_IN")), "r"))
local out = assert(io.open(assert(os.getenv("TOKENS4NES_LINK_OUT")), "w"))
local cpu = emu.memType.nesDebug
local on_write = (emu.memCallbackType and emu.memCallbackType.write) or emu.callbackType.write
local buttons = {"a", "b", "select", "start", "up", "down", "left", "right"}
local frame, mask, wait, stopped = 0, 0, 0, false

local function hex(memory, addr, len)
    local bytes = {}
    for i = 0, len - 1 do bytes[#bytes + 1] = string.format("%02X", emu.read(addr + i, memory)) end
    return table.concat(bytes)
end

local function reply(value)
    out:write("= ", tostring(value), "\n")
    out:flush()
end

local function stop(code)
    stopped = true
    out:flush()
    emu.stop(code)
end

local function watch(args)
    local addr, ranges = tonumber(args:match("^(%x+)"), 16), {}
    for a, l in args:gmatch("(%x+):(%x+)") do ranges[#ranges + 1] = {tonumber(a, 16), tonumber(l, 16)} end
    emu.addMemoryCallback(function(_, value)
        if stopped then return end
        local snap = {}
        for i, r in ipairs(ranges) do snap[i] = hex(cpu, r[1], r[2]) end
        out:write(string.format("w %d %04X %02X ", frame, addr, value), table.concat(snap), "\n")
    end, on_write, addr)
end

-- Serve commands until "run" or "stop". Unknown or malformed commands stop with exit 70.
local function serve()
    out:flush()
    while not stopped do
        local line = cmd:read("l")
        if not line then return stop(70) end
        local op, args = line:match("^(%a+) ?(.*)$")
        if op == "run" then
            wait = tonumber(args) or 0
            if wait < 1 then return stop(70) end
            return
        elseif op == "pad" then
            mask = tonumber(args, 16) or 0
        elseif op == "read" then
            local kind, addr, len = args:match("^(%a+) (%x+) (%x+)$")
            if not (kind and emu.memType[kind]) then return stop(70) end
            reply(hex(emu.memType[kind], tonumber(addr, 16), tonumber(len, 16)))
        elseif op == "state" then
            local ok, st = pcall(emu.getState)
            reply(ok and type(st) == "table" and st[args] or nil)
        elseif op == "shot" then
            local ok, png = pcall(emu.takeScreenshot)
            local file = ok and type(png) == "string" and #png > 0 and io.open(args, "wb")
            if file then file:write(png); file:close() end
            reply(file and #png or 0)
        elseif op == "rom" then
            reply(emu.getRomInfo().path)
        elseif op == "watch" then
            watch(args)
        elseif op == "stop" then
            return stop(tonumber(args) or 70)
        else
            return stop(70)
        end
    end
end

emu.addEventCallback(function()
    if stopped then return end
    local keys = {}
    for bit, key in ipairs(buttons) do keys[key] = (mask >> (8 - bit)) & 1 == 1 end
    emu.setInput(keys, 0)
end, emu.eventType.inputPolled)

emu.addEventCallback(function()
    if stopped then return end
    frame = frame + 1
    wait = wait - 1
    if wait > 0 then return end
    out:write("f ", frame, "\n")
    serve()
end, emu.eventType.endFrame)

out:write("ready\n")
serve()
