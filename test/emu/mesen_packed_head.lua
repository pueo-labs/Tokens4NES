-- Independently recompute each signed row at the completion of a benchmark ROM.
local mode = os.getenv("TOKENS4NES_MODE")
local width = assert(tonumber(mode:match("head%-(%d+)")))
assert(width == 64 or width == 172)
local bad = mode:match("%-wrong$") ~= nil
local frames = 0
local busy = false
local function finish(code, detail)
    local receipt = assert(io.open(os.getenv("TOKENS4NES_RECEIPT_FILE"), "w"))
    receipt:write(detail, "\n")
    receipt:close()
    local proof = assert(io.open(os.getenv("TOKENS4NES_PROOF_FILE"), "w"))
    proof:write(table.concat({"mesen-case-v1", mode, os.getenv("TOKENS4NES_CAPTURE_PFX"),
        code == 0 and "pass" or "fail", emu.getRomInfo().path, os.getenv("TOKENS4NES_ROM_SHA256")}, "\n"), "\n")
    proof:close()
    emu.stop(code)
end
emu.addEventCallback(function()
    frames = frames + 1
    if frames > 2000 then finish(4, "timeout") return end
    local function ram(a) return emu.read(a, emu.memType.nesDebug) end
    if ram(0x4f) == 0 then busy = true end
    if ram(0x4f) ~= 255 then return end
    if not busy then finish(4, "no working frame") return end
    local state = 0x4b7a50c1
    for row = 0,511 do
        local dot = 0
        for col = 0,width-1 do
            state = (state ~ (state << 13)) & 0xffffffff
            state = state ~ (state >> 17)
            state = (state ~ (state << 5)) & 0xffffffff
            local weight = state % 3 - 1
            if row == 0 then weight = 0 elseif row == 1 then weight = 1 elseif row == 2 then weight = -1 end
            local activation = (col * 41) % 256 - 128
            dot = dot + activation * weight
        end
        if bad and row == 511 then dot = dot + 1 end
        local addr = 0x6000 + row * 2
        if (dot & 65535) ~= ram(addr) + 256 * ram(addr + 1) then finish(3, "wrong accumulator " .. row) return end
    end
    finish(0, "512 exact accumulators")
end, emu.eventType.endFrame)
