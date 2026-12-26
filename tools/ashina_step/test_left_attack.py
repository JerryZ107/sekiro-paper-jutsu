"""Exercise the actual merged attack dispatcher with Lua 5.1."""
from pathlib import Path
import sys
from lupa.lua51 import LuaRuntime

definitions, script = map(Path, sys.argv[1:])
lua = LuaRuntime()
for name in ("c0000_define.hks", "c0000_cmsg.hks"):
    lua.execute((definitions / name).read_text("utf-8-sig"))
lua.execute(script.read_text("utf-8-sig"))
lua.execute("""
local event, selector, window, style, direction
local duration, pressed = 0, FALSE
function GetStyleType() return style end
function GetStateType() return STATE_TYPE_ACTION end
function act() end
function SetVariable(name, value)
    if name == "Selector_GroundJumpType" then selector = value end
    if name == "Selector_DeflectedDir" then direction = value end
end
function FireEvent(name) event = name end
function FireEventNoReset(name) event = name end
function _isNonCombatMode() return FALSE end
function hkbGetVariable(name)
    if name == "Selector_GroundJumpType" then return selector end
    return 0
end
function env(id, ref)
    if id == 1108 and ref == ACTION_ARM_ATTACK then return duration end
    if id == 1106 and ref == ACTION_ARM_ATTACK then return pressed end
    if id == 3036 and ref == SP_EF_REF_TAE_TRANSITION_STEP_ATTACK then return window end
    return 0
end
g_forceCrouch = FALSE
local function check(state, expected)
    event, direction = nil, SELECTOR_DEFLECTED_DIR_L
    _ActivateBehavior(state, BEH_A_GROUND_ATTACK)
    assert(event == expected, tostring(event) .. " expected " .. expected)
    assert(direction == (expected == "W_EasyDeflectedAtk" and SELECTOR_DEFLECTED_DIR_R or SELECTOR_DEFLECTED_DIR_L))
end
for _, s in ipairs({STYLE_TYPE_STAND, STYLE_TYPE_CROUCH}) do
    style, window = s, TRUE
    for i = 0, 7 do
        selector = i
        check(HKB_STATE_GROUND_STEP, i == 6 and "W_GroundAttackCombo3"
            or i == 7 and "W_EasyDeflectedAtk" or "W_GroundStepAttack")
    end
    function _EnableMainWeaponAction() return TRUE end
    function _StopAutoAim() end
    g_isUpperAction = FALSE
    local state = HKB_STATE_GROUND_STEP
    g_paramHkbState = {[state] = {[PARAM_HKB_STATE__STYLE_TYPE] = style,
        [PARAM_HKB_STATE__STATE_TYPE] = STATE_TYPE_ACTION}}
    g_addBehaviorReactionValidateOrderByStyle = {}
    g_addBehaviorActionValidateOrderByStyle = {}
    g_behaviorValidateOrderByStyle = {[style] = {{BEH_A_GROUND_ATTACK, g_ValidateActionTable[BEH_A_GROUND_ATTACK]}}}
    local function frame(ms, input, expected)
        event, duration, pressed = nil, ms, input
        Validate(state)
        assert(event == expected, tostring(event) .. " at " .. ms .. " expected " .. tostring(expected))
    end
    selector = 6
    frame(15, TRUE)
    frame(149, FALSE)
    frame(0, FALSE, "W_GroundAttackCombo3")
    frame(0, FALSE)
    frame(16, TRUE)
    frame(150, FALSE, "W_GroundStepAttack")
    assert(selector == SELECTOR_GROUND_JUMP_TYPE_LEFTSIDE)
    frame(200, FALSE)
    selector = 6
    frame(220, TRUE, "W_GroundStepAttack")
    selector = 6
    frame(20, TRUE)
    window = FALSE
    frame(0, FALSE)
    window = TRUE
    frame(0, FALSE)
    selector = 7
    frame(16, TRUE, "W_EasyDeflectedAtk")
    selector = SELECTOR_GROUND_JUMP_TYPE_LEFTSIDE
    frame(16, TRUE, "W_GroundStepAttack")
    duration, pressed = 0, FALSE
    for i = 6, 7 do
        selector, window = i, TRUE
        check(HKB_STATE_STAND_IDLE, "W_GroundStepAttack")
        window, event = FALSE, nil
        _ActivateBehavior(HKB_STATE_GROUND_STEP, BEH_A_GROUND_ATTACK)
        assert(event ~= "W_GroundAttackCombo3" and event ~= "W_EasyDeflectedAtk")
        assert(direction == SELECTOR_DEFLECTED_DIR_L)
    end
end
""")
print("Both sidestep attack routes passed")
