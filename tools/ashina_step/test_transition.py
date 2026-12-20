"""Run the actual step validator and dispatch branches under Lua 5.1 (lupa)."""
import sys
from pathlib import Path

from lupa.lua51 import LuaRuntime

source, output = map(Path, sys.argv[1:])
lua = LuaRuntime()
for file in ("c0000_define.hks", "c0000_cmsg.hks", "c0000.hks"):
    lua.execute((source / file).read_text("utf-8-sig"))
lua.execute((output / "action/script/c0000_transition.hks").read_text("utf-8-sig"))
lua.execute("""
g_forceCrouch = FALSE
local values = { KickStickLevel = 1 }
local locked, request, first, second = 1, 0, 0, 0
local right = 0
local event, turned
function env(id, arg)
    if id == 1108 then
        if arg == 22 then return first end
        if arg == 23 then return second end
        if arg == 24 then return right end
    elseif id == 1106 and arg == 5 then return request
    elseif id == 1118 then return locked
    elseif id == 3033 or id == 207 then return 1
    elseif id == 225 then return 50
    end
    return 0
end
function act(id, name, v)
    if id == 148 then values[name] = v end
    if id == 2019 then turned = true end
end
function hkbGetVariable(name) return values[name] or 0 end
function hkbFireEvent(name) event = name end
local state = HKB_STATE_STAND_IDLE
local valid = g_ValidateActionTable[BEH_A_GROUND_STEP]
local function fire(expected)
    event, turned, values.Selector_GroundJumpType = nil, false, nil
    assert(valid(state) == TRUE)
    _ActivateBehavior(state, BEH_A_GROUND_STEP)
    assert(event == "W_GroundStep")
    assert(values.Selector_GroundJumpType == expected)
    assert(turned == (locked == 1))
end
assert(valid(state) == FALSE)
first = 16
assert(valid(state) == FALSE)
second = 16
fire(6)
locked = 0
fire(6)
second, right = 0, 16
fire(7)
locked = 1
fire(7)
first = 0
assert(valid(state) == FALSE)
first = 16
g_forceCrouch = TRUE
assert(valid(state) == FALSE)
g_forceCrouch = FALSE
first, second, right, request, locked = 0, 0, 0, 1, 1
for index, angle in ipairs({0, 180, -90, 90}) do
    values.KickAngle = angle
    fire(index)
end
values.KickStickLevel = 0
values.KickAngle = 0
fire(0)
""")
print("Lua 5.1: step routing passed")
