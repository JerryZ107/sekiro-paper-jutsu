# -*- coding: utf-8 -*-
def t000001_1():
    """State 0,1"""
    t000001_x5()
    Quit()

def t000001_x0(action2=_):
    """State 0,1"""
    OpenGenericDialog(DialogBoxType.CenterBottom2, action2, DialogResult.Leave, DialogBoxStyle.Unk, 2)
    assert not CheckSpecificPersonGenericDialogIsOpen(0)
    """State 2"""
    if GetGenericDialogButtonResult() == DialogResult.Left:
        """State 3"""
        return 0
    else:
        """State 4"""
        return 1

def t000001_x1():
    """State 0,1"""
    if not CheckSpecificPersonTalkHasEnded(0):
        """State 7"""
        ClearTalkProgressData()
        StopEventAnimWithoutForcingConversationEnd(0)
        """State 6"""
        ReportConversationEndToHavokBehavior()
    else:
        pass
    """State 2"""
    if CheckSpecificPersonGenericDialogIsOpen(0):
        """State 3"""
        ForceCloseGenericDialog()
    else:
        pass
    """State 4"""
    if CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0):
        """State 5"""
        ForceCloseMenu()
    else:
        pass
    """State 8"""
    return 0

def t000001_x2(lot1=_):
    """State 0,1"""
    AwardItemLot(lot1)
    while True:
        """State 2"""
        assert not IsMenuOpen(MenuType.Bonfire) and GetCurrentStateElapsedTime() > 0.01
        """State 3"""
        assert GetCurrentStateElapsedTime() > 0.01
        """State 4"""
        if not IsMenuOpen(MenuType.Bonfire):
            break
        else:
            pass
    """State 5"""
    return 0

def t000001_x3(actionbutton1=_, flag6=6001, flag7=6000):
    """State 0"""
    while True:
        """State 1"""
        assert not GetOneLineHelpStatus() and not IsClientPlayer() and not IsPlayerDead() and not IsCharacterDisabled()
        """State 2"""
        assert CompareBonfireState(1)
        """State 4"""
        if GetEventFlag(flag7):
            """State 5"""
            assert GetEventFlag(flag6) and not GetEventFlag(flag7)
            """State 6"""
            assert GetCurrentStateElapsedTime() > 1
        elif GetEventFlag(flag6) and not GetEventFlag(flag7):
            pass
        """State 3"""
        if CompareBonfireState(0):
            pass
        elif CheckActionButtonArea(actionbutton1) and not f116(10000) == 90:
            break
        elif (not (not GetOneLineHelpStatus() and not IsClientPlayer() and not IsPlayerDead() and not IsCharacterDisabled())
              or (not GetEventFlag(flag6) or GetEventFlag(flag7))):
            pass
    """State 7"""
    return 0

def t000001_x4(action1=_):
    """State 0,1"""
    OpenGenericDialog(DialogBoxType.CenterBottom1, action1, DialogResult.Left, DialogBoxStyle.OrnateNoOptions, 1)
    assert not CheckSpecificPersonGenericDialogIsOpen(0)
    """State 2"""
    return 0

def t000001_x5():
    """State 0,1"""
    if CompareBonfireLevel(CompareType.LessOrEqual, 0):
        """State 2"""
        Label('L0')
        """State 17"""
        Label('L1')
        call = t000001_x3(actionbutton1=6101, flag6=6001, flag7=6000)
        if call.Done():
            """State 13"""
            ClearPlayerDamageInfo()
            SetEventFlag(8258, FlagState.On)
            """State 12"""
            SetTalkTime(1)
            """State 7"""
            TurnCharacterToFaceEntity(-1, 10000, -1)
            """State 8"""
            UpdatePlayerRespawnPoint()
            """State 15"""
            StartBonfireAnimLoop()
            call = t000001_x6(z1=2100, z2=2110, z3=2120)
            def WhilePaused():
                SetTalkTime(0.1)
                GiveSpEffectToPlayer(30700)
            def ExitPause():
                EndBonfireKindleAnimLoop()
                SetEventFlag(8258, FlagState.Off)
            if call.Done():
                pass
            elif HasPlayerBeenAttacked() or (CompareBonfireState(0) and GetDistanceToPlayer() > 5) or f116(10000) == 90:
                """State 16"""
                Label('L2')
                assert t000001_x7()
        elif CompareBonfireLevel(CompareType.Equal, 0):
            """State 18"""
            Label('L3')
            call = t000001_x3(actionbutton1=6100, flag6=6001, flag7=6000)
            if call.Done():
                """State 5"""
                ClearPlayerDamageInfo()
                SetEventFlag(8258, FlagState.On)
                """State 6"""
                def WhilePaused():
                    SetTalkTime(0.1)
                """State 10"""
                TurnCharacterToFaceEntity(-1, 10000, -1)
                """State 14"""
                UpdatePlayerRespawnPoint()
                """State 9,4"""
                OfferHumanity()
                def WhilePaused():
                    SetTalkTime(0.1)
                assert CompareBonfireLevel(CompareType.LessOrEqual, 0) and GetCurrentStateElapsedTime() > 2.6
                """State 19"""
                call = t000001_x6(z1=2100, z2=2110, z3=2120)
                def WhilePaused():
                    SetTalkTime(0.1)
                    GiveSpEffectToPlayer(30700)
                def ExitPause():
                    TurnCharacterToFaceEntity(710330, 10000, -1)
                    SetEventFlag(8258, FlagState.Off)
                if call.Done():
                    pass
                elif (HasPlayerBeenAttacked() or (CompareBonfireState(0) and GetDistanceToPlayer() > 5 and f116(10000)
                      == 90)):
                    Goto('L2')
            elif CompareBonfireLevel(CompareType.LessOrEqual, 0):
                Goto('L1')
    else:
        """State 3"""
        Goto('L3')
    """State 11"""
    Goto('L0')

def t000001_x6(z1=2100, z2=2110, z3=2120):
    """State 0,8"""
    assert GetCurrentStateElapsedTime() > 1
    """State 17"""
    if GetEventFlag(8310):
        """State 18"""
        assert GetCurrentStateElapsedTime() > 0.6
        """State 20"""
        TurnCharacterToFaceEntity(710340, 10000, -1)
        assert GetCurrentStateElapsedTime() > 3.5
    else:
        """State 19,12"""
        MainBonfireMenuFlag()
        """State 44"""
        assert t000001_x10()
        """State 48"""
        assert t000001_x14()
        while True:
            """State 1"""
            ClearTalkListData()
            """State 2"""
            AddTalkListData(2, 15000120, 6001)
            AddTalkListDataIf(GetEventFlag(6205) or GetEventFlag(6207), 4, 15000140, 6001)
            AddTalkListDataIf(GetEventFlag(6215), 1, 15000150, 6001)
            AddTalkListData(45, 89000000, -1)
            AddTalkListData(46, 89000051, 6001)
            AddTalkListDataIf(GetEventFlag(6219), 8, 15000300, 6001)
            AddTalkListDataIf(GetEventFlag(6217), 6, 15000170, 6001)
            """State 52"""
            call = t000001_x24(goods3=5200, goods4=5201, goods5=5202, goods6=5203, goods7=5204, goods8=5205, goods9=5206,
                               goods10=5207, goods11=5208, goods12=5209, goods13=5210, goods14=5211, goods15=5212,
                               goods16=5300, goods17=5301, goods18=5302, goods19=5303, goods20=5304, goods21=5305,
                               goods22=5306, goods23=5307, goods24=5308, goods25=5309, goods26=5310, goods27=5311,
                               goods28=5312, goods29=5213, goods30=5313, goods31=5220, goods32=5221, goods33=5222)
            if call.Get() == 0:
                """State 31"""
                AddTalkListData(11, 15000600, -1)
            elif call.Done():
                pass
            """State 30"""
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5510, CompareType.GreaterOrEqual, 1, False),
                              12, 15000601, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 2930, CompareType.GreaterOrEqual, 1, False),
                              13, 15000250, -1)
            AddTalkListDataIf((GetEventFlag(11110100) or GetEventFlag(11120110)) and DoesSelfHaveSpEffect(3100011),
                              10, 15000190, 6001)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 9800, CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods, 9810, CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods, 9820, CompareType.GreaterOrEqual, 1, False),
                              16, 15000902, 6001)
            AddTalkListDataIf(f123() == True, 14, 15000900, 6001)
            AddTalkListDataIf(f124(1) == True or f124(2) == True or f124(3) == True or f124(4) == True, 15, 15000901,
                              6001)
            AddTalkListData(30, 15000450, -1)
            """State 4"""
            OpenBonfireMenu(1)
            assert not (CheckSpecificPersonMenuIsOpen(21, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            """State 33"""
            if GetTalkListEntryResult() == 1:
                """State 3,6"""
                StartWarpMenuInit(-1)
                assert GetCurrentStateElapsedFrames() > 1
                """State 10"""
                if WasWarpMenuDestinationSelected():
                    break
                elif not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0)):
                    """State 11"""
                    pass
            elif GetTalkListEntryResult() == 10:
                """State 29,49"""
                assert t000001_x19() and not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            elif GetTalkListEntryResult() == 8:
                """State 26,27"""
                OpenSkillMenu()
                assert not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            elif GetTalkListEntryResult() == 20:
                """State 23,24"""
                SetEventFlag(12505781, FlagState.On)
                """State 25"""
                assert GetCurrentStateElapsedTime() > 10
                Goto('L0')
            elif GetTalkListEntryResult() == 6:
                """State 21,45"""
                assert t000001_x11(val1=4, goods1=4000, z6=4100)
            elif GetTalkListEntryResult() == 4:
                """State 13,50"""
                assert t000001_x20() and not (CheckSpecificPersonMenuIsOpen(5, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            elif GetTalkListEntryResult() == 2:
                """State 14"""
                assert GetCurrentStateElapsedFrames() > 1
                """State 15"""
                TurnCharacterToFaceEntity(710340, 10000, -1)
                GiveSpEffectToPlayer(131)
                assert GetCurrentStateElapsedTime() > 2.85
            elif GetTalkListEntryResult() == 11:
                """State 32,51"""
                assert (t000001_x22(goods34=5200, goods35=5201, goods36=5202, goods37=5203, goods38=5204, goods39=5205,
                        goods40=5206, goods41=5207, goods42=5208, goods43=5209, goods44=5210, goods45=5211, goods46=5212,
                        z13=5300, z14=5301, z15=5302, z16=5303, z17=5304, z18=5305, z19=5306, z20=5307, z21=5308,
                        z22=5309, z23=5310, z24=5311, z25=5312, goods47=5213, z26=5313, goods48=5220, goods49=5221,
                        goods50=5222))
            elif GetTalkListEntryResult() == 12:
                """State 34,53"""
                assert t000001_x25()
            elif GetTalkListEntryResult() == 13:
                """State 35,54"""
                assert t000001_x30()
            elif GetTalkListEntryResult() == 14:
                """State 36,38"""
                c1_129()
                assert GetCurrentStateElapsedFrames() > 1
                """State 39"""
                if f125() == True:
                    """State 40"""
                    Quit()
                elif not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0)):
                    pass
            elif GetTalkListEntryResult() == 15:
                """State 37,55"""
                assert t000001_x36() and not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            elif GetTalkListEntryResult() == 16:
                """State 41,42"""
                c1_132()
                assert not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            elif GetTalkListEntryResult() == 30:
                """State 16"""
                assert t000001_x37()
            elif GetTalkListEntryResult() == 44:
                """State 22"""
                GiveSpEffectToPlayer(3718)
                ForceCloseMenu()
                break
            elif GetTalkListEntryResult() == 46:
                """State 1001"""
                assert t000001_x99()
            elif GetTalkListEntryResult() == 45:
                """State 28"""
                assert t000001_x38()
            else:
                """State 5"""
                Goto('L0')
        """State 9,7"""
        Quit()
    """State 56"""
    Label('L0')
    return 0

def t000001_x7():
    """State 0,1"""
    assert t000001_x1()
    """State 2"""
    return 0

def t000001_x8(goods51=3000, goods52=4400, z43=30):
    """State 0,1"""
    if not GetEstusAllocation(EstusType.HP) > GetItemHeldNumLimit(ItemType.Goods, goods51):
        """State 2"""
        if ComparePlayerInventoryNumber(ItemType.Goods, goods52, CompareType.GreaterOrEqual, 1, False):
            """State 4,13"""
            call = t000001_x0(action2=13000001)
            if call.Done() and GetGenericDialogButtonResult() == DialogResult.Left:
                """State 6,8"""
                PlayerEquipmentQuantityChange(ItemType.Goods, goods52, -1)
                """State 9"""
                EstusAllocationUpdate(GetEstusAllocation(EstusType.HP) + 1, 0)
                if GetEstusAllocation(EstusType.HP) > GetItemHeldNumLimit(ItemType.Goods, goods51):
                    """State 11,10"""
                    RequestUnlockTrophy(Trophy.UltimateHealingGourd)
                else:
                    """State 12"""
                    pass
                """State 15"""
                assert t000001_x4(action1=13000002)
            elif call.Done():
                """State 7"""
                pass
        else:
            """State 5,14"""
            assert t000001_x4(action1=13000000)
    else:
        """State 3,16"""
        assert t000001_x4(action1=13000003)
    """State 17"""
    return 0

def t000001_x9(flag5=_):
    """State 0,1"""
    SetWorkValueIf(GetEventFlag(flag5 + 0), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 1), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 2), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 3), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 4), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 5), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 6), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 7), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 8), 0, GetWorkValue(0) + 1)
    SetWorkValueIf(GetEventFlag(flag5 + 9), 0, GetWorkValue(0) + 1)
    """State 2"""
    return 0

def t000001_x10():
    """State 0,1"""
    if not GetEventFlag(6215):
        """State 2"""
        SetWorkValue(0, 0)
        """State 11"""
        call = t000001_x9(flag5=11000000)
        if call.Done():
            """State 5"""
            call = t000001_x9(flag5=11100000)
            if call.Done():
                """State 6"""
                call = t000001_x9(flag5=11110000)
                if call.Done():
                    """State 10"""
                    call = t000001_x9(flag5=11300000)
                    if call.Done():
                        """State 7"""
                        call = t000001_x9(flag5=11500000)
                        if call.Done():
                            """State 8"""
                            call = t000001_x9(flag5=11700000)
                            if call.Done():
                                """State 9"""
                                call = t000001_x9(flag5=12000000)
                                if call.Done():
                                    """State 12"""
                                    call = t000001_x9(flag5=12500000)
                                    if call.Done():
                                        """State 13"""
                                        call = t000001_x9(flag5=11120000)
                                        if call.Done():
                                            """State 4"""
                                            Goto('L0')
                                        elif GetWorkValue(0) > 2:
                                            pass
                                    elif GetWorkValue(0) > 2:
                                        pass
                                elif GetWorkValue(0) > 2:
                                    pass
                            elif GetWorkValue(0) > 2:
                                pass
                        elif GetWorkValue(0) > 2:
                            pass
                    elif GetWorkValue(0) > 2:
                        pass
                elif GetWorkValue(0) > 2:
                    pass
            elif GetWorkValue(0) > 2:
                pass
        elif GetWorkValue(0) > 2:
            pass
        """State 3"""
        SetEventFlag(6215, FlagState.On)
    else:
        pass
    """State 14"""
    Label('L0')
    return 0

def t000001_x11(val1=4, goods1=4000, z6=4100):
    """State 0,10"""
    SetWorkValue(0, 0)
    SetWorkValue(0, GetWorkValue(0) - val1)
    """State 1"""
    if ComparePlayerInventoryNumber(ItemType.Goods, 4109, CompareType.GreaterOrEqual, 1, False):
        """State 2,13"""
        assert t000001_x4(action1=13000013)
    else:
        """State 3,4"""
        if ComparePlayerInventoryNumber(ItemType.Goods, goods1, CompareType.NotEqual, val1, False):
            """State 5,14"""
            SetMessageTagValue(0, val1)
            assert t000001_x4(action1=13000010)
        else:
            """State 6,15"""
            SetMessageTagValue(0, val1)
            call = t000001_x0(action2=13000011)
            if call.Done() and GetGenericDialogButtonResult() == DialogResult.Left:
                """State 8,12"""
                assert GetCurrentStateElapsedTime() > 1
                """State 9"""
                PlayerEquipmentQuantityChange(ItemType.Goods, goods1, GetWorkValue(0))
                """State 17"""
                assert t000001_x29()
                """State 11"""
                assert GetCurrentStateElapsedTime() > 1
                """State 16"""
                assert t000001_x4(action1=13000012)
            elif call.Done():
                """State 7"""
                pass
    """State 18"""
    return 0

def t000001_x12(z27=_, z28=_, z29=_, z30=_):
    """State 0,15"""
    assert t000001_x18(z31=z27, z32=z28, z33=z29)
    """State 6"""
    if (not ComparePlayerInventoryNumber(ItemType.Goods, 500, CompareType.Equal, GetItemHeldNumLimit(ItemType.Goods,
        500), False)):
        """State 7,1"""
        if not f119() < GetStatus(PlayerStat.SoulsCollected):
            """State 2,10"""
            SetMessageTagValue(0, f119())
            assert t000001_x4(action1=13000020)
        else:
            """State 3,9"""
            SetMessageTagValue(0, f119())
            call = t000001_x0(action2=13000021)
            if call.Done() and GetGenericDialogButtonResult() == DialogResult.Left:
                """State 4,13"""
                ChangePlayerStat(PlayerStat.SoulsCollected, ChangeType.Subtract, f119())
                assert t000001_x15(z35=z27, z36=z28, z37=z29, z38=z30)
                """State 14"""
                assert t000001_x2(lot1=60000)
                """State 11"""
                assert t000001_x4(action1=13000022)
            elif call.Done():
                """State 5"""
                pass
    else:
        """State 8,12"""
        assert t000001_x4(action1=13000023)
    """State 16"""
    return 0

def t000001_x13(z40=_, z41=_, z42=_):
    """State 0,1"""
    ClearTalkListData()
    """State 2"""
    AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, z40, CompareType.Greater, 0, False), 100, 15000401,
                      6001)
    AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, z41, CompareType.Greater, 0, False), 101, 15000402,
                      6001)
    AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, z42, CompareType.Greater, 0, False), 102, 15000403,
                      6001)
    AddTalkListData(199, 15000006, 6001)
    assert GetCurrentStateElapsedFrames() > 1
    """State 3"""
    OpenBonfireMenu(0)
    if GetTalkListEntryResult() == 100:
        """State 4,8"""
        EquipNinjutsu(z40)
        """State 11"""
        assert t000001_x4(action1=13000030)
    elif GetTalkListEntryResult() == 101:
        """State 5,9"""
        EquipNinjutsu(z41)
        """State 12"""
        assert t000001_x4(action1=13000031)
    elif GetTalkListEntryResult() == 102:
        """State 6,10"""
        EquipNinjutsu(z42)
        """State 13"""
        assert t000001_x4(action1=13000032)
    elif not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0)):
        """State 7"""
        pass
    """State 14"""
    return 0

def t000001_x14():
    """State 0,1"""
    if GetEventFlag(6225) or GetEventFlag(6226) or GetEventFlag(6227) or GetEventFlag(6228) or GetEventFlag(6229):
        """State 2,3"""
        SetEventFlag(6219, FlagState.On)
    else:
        """State 4"""
        pass
    """State 5"""
    return 0

def t000001_x15(z35=_, z36=_, z37=_, z38=_):
    """State 0,1"""
    if (GetEventFlag(9802) or GetEventFlag(51) or GetEventFlag(52) or GetEventFlag(53) or GetEventFlag(54) or GetEventFlag(55)
        or GetEventFlag(56) or GetEventFlag(57) or GetEventFlag(58)):
        """State 5,8"""
        assert t000001_x16(z39=z38)
    elif GetEventFlag(9801):
        """State 4,9"""
        assert t000001_x16(z39=z37)
    elif GetEventFlag(9800):
        """State 3,7"""
        assert t000001_x16(z39=z36)
    else:
        """State 2,6"""
        assert t000001_x16(z39=z35)
    """State 10"""
    return 0

def t000001_x16(z39=_):
    """State 0,2"""
    if ComparePlayerStat(39, CompareType.NotEqual, z39):
        """State 3,1"""
        ChangePlayerStat(39, ChangeType.Add, 1)
    else:
        """State 4"""
        pass
    """State 5"""
    return 0

def t000001_x17(z34=1):
    """State 0,1"""
    if ComparePlayerStat(39, CompareType.NotEqual, z34):
        """State 2,3"""
        ChangePlayerStat(39, ChangeType.Set, z34)
    else:
        pass
    """State 4"""
    return 0

def t000001_x18(z31=_, z32=_, z33=_):
    """State 0,1"""
    if (GetEventFlag(9802) or GetEventFlag(51) or GetEventFlag(52) or GetEventFlag(53) or GetEventFlag(54) or GetEventFlag(55)
        or GetEventFlag(56) or GetEventFlag(57) or GetEventFlag(58)):
        """State 5,8"""
        assert t000001_x17(z34=z33)
    elif GetEventFlag(9801):
        """State 4,7"""
        assert t000001_x17(z34=z32)
    elif GetEventFlag(9800):
        """State 3,6"""
        assert t000001_x17(z34=z31)
    else:
        """State 2,9"""
        assert t000001_x17(z34=1)
    """State 10"""
    return 0

def t000001_x19():
    """State 0,3"""
    call = t000001_x0(action2=12090000)
    if call.Get() == 1:
        """State 4"""
        return 0
    elif call.Done():
        """State 2"""
        SetEventFlag(9520, FlagState.On)
        """State 1"""
        Quit()

def t000001_x20():
    """State 0,1"""
    if (GetEventFlag(9802) or GetEventFlag(51) or GetEventFlag(52) or GetEventFlag(53) or GetEventFlag(54) or GetEventFlag(55)
        or GetEventFlag(56) or GetEventFlag(57) or GetEventFlag(58)):
        """State 5,9"""
        OpenRegularShop(1030, 1039)
    elif GetEventFlag(9801):
        """State 4,8"""
        OpenRegularShop(1020, 1029)
    elif GetEventFlag(9800):
        """State 3,7"""
        OpenRegularShop(1010, 1019)
    else:
        """State 2,6"""
        OpenRegularShop(1000, 1009)
    """State 10"""
    return 0

def t000001_x21(goods34=5200, goods35=5201, goods36=5202, goods37=5203, goods38=5204, goods39=5205, goods40=5206,
                goods41=5207, goods42=5208, goods43=5209, goods44=5210, goods45=5211, goods46=5212, z13=5300, z14=5301,
                z15=5302, z16=5303, z17=5304, z18=5305, z19=5306, z20=5307, z21=5308, z22=5309, z23=5310, z24=5311,
                z25=5312, goods47=5213, z26=5313, goods48=5220, goods49=5221, goods50=5222):
    """State 0,1"""
    if ComparePlayerInventoryNumber(ItemType.Goods, goods34, CompareType.GreaterOrEqual, 1, False):
        pass
    else:
        """State 2"""
        if ComparePlayerInventoryNumber(ItemType.Goods, goods35, CompareType.GreaterOrEqual, 1, False):
            pass
        else:
            """State 3"""
            if ComparePlayerInventoryNumber(ItemType.Goods, goods36, CompareType.GreaterOrEqual, 1, False):
                pass
            else:
                """State 4"""
                if ComparePlayerInventoryNumber(ItemType.Goods, goods37, CompareType.GreaterOrEqual, 1, False):
                    pass
                else:
                    """State 5"""
                    if ComparePlayerInventoryNumber(ItemType.Goods, goods38, CompareType.GreaterOrEqual, 1, False):
                        pass
                    else:
                        """State 6"""
                        if (ComparePlayerInventoryNumber(ItemType.Goods, goods39, CompareType.GreaterOrEqual, 1,
                            False)):
                            pass
                        else:
                            """State 7"""
                            if (ComparePlayerInventoryNumber(ItemType.Goods, goods40, CompareType.GreaterOrEqual,
                                1, False)):
                                pass
                            else:
                                """State 8"""
                                if (ComparePlayerInventoryNumber(ItemType.Goods, goods41, CompareType.GreaterOrEqual,
                                    1, False)):
                                    pass
                                else:
                                    """State 9"""
                                    if (ComparePlayerInventoryNumber(ItemType.Goods, goods42, CompareType.GreaterOrEqual,
                                        1, False)):
                                        pass
                                    else:
                                        """State 10"""
                                        if (ComparePlayerInventoryNumber(ItemType.Goods, goods43, CompareType.GreaterOrEqual,
                                            1, False)):
                                            pass
                                        else:
                                            """State 11"""
                                            if (ComparePlayerInventoryNumber(ItemType.Goods, goods44, CompareType.GreaterOrEqual,
                                                1, False)):
                                                pass
                                            else:
                                                """State 12"""
                                                if (ComparePlayerInventoryNumber(ItemType.Goods, goods45, CompareType.GreaterOrEqual,
                                                    1, False)):
                                                    pass
                                                else:
                                                    """State 13"""
                                                    if (ComparePlayerInventoryNumber(ItemType.Goods, goods46, CompareType.GreaterOrEqual,
                                                        1, False)):
                                                        pass
                                                    else:
                                                        """State 14"""
                                                        if (ComparePlayerInventoryNumber(ItemType.Goods, goods47,
                                                            CompareType.GreaterOrEqual, 1, False)):
                                                            pass
                                                        else:
                                                            """State 15"""
                                                            if (ComparePlayerInventoryNumber(ItemType.Goods, goods48,
                                                                CompareType.GreaterOrEqual, 1, False)):
                                                                pass
                                                            else:
                                                                """State 16"""
                                                                if (ComparePlayerInventoryNumber(ItemType.Goods,
                                                                    goods49, CompareType.GreaterOrEqual, 1, False)):
                                                                    pass
                                                                else:
                                                                    """State 17"""
                                                                    if (ComparePlayerInventoryNumber(ItemType.Goods,
                                                                        goods50, CompareType.GreaterOrEqual, 1, False)):
                                                                        pass
                                                                    else:
                                                                        """State 19"""
                                                                        return 1
    """State 18"""
    return 0

def t000001_x22(goods34=5200, goods35=5201, goods36=5202, goods37=5203, goods38=5204, goods39=5205, goods40=5206,
                goods41=5207, goods42=5208, goods43=5209, goods44=5210, goods45=5211, goods46=5212, z13=5300, z14=5301,
                z15=5302, z16=5303, z17=5304, z18=5305, z19=5306, z20=5307, z21=5308, z22=5309, z23=5310, z24=5311,
                z25=5312, goods47=5213, z26=5313, goods48=5220, goods49=5221, goods50=5222):
    """State 0,37"""
    call = t000001_x21(goods34=goods34, goods35=goods35, goods36=goods36, goods37=goods37, goods38=goods38, goods39=goods39,
                       goods40=goods40, goods41=goods41, goods42=goods42, goods43=goods43, goods44=goods44, goods45=goods45,
                       goods46=goods46, z13=z13, z14=z14, z15=z15, z16=z16, z17=z17, z18=z18, z19=z19, z20=z20,
                       z21=z21, z22=z22, z23=z23, z24=z24, z25=z25, goods47=goods47, z26=z26, goods48=goods48,
                       goods49=goods49, goods50=goods50)
    if call.Get() == 1:
        """State 38"""
        assert t000001_x4(action1=13000042)
    elif call.Done():
        while True:
            """State 1"""
            ClearTalkListData()
            """State 2"""
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods34, CompareType.GreaterOrEqual, 1, False),
                              1, 15000710, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods35, CompareType.GreaterOrEqual, 1, False),
                              2, 15000711, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods36, CompareType.GreaterOrEqual, 1, False),
                              3, 15000712, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods37, CompareType.GreaterOrEqual, 1, False),
                              4, 15000713, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods38, CompareType.GreaterOrEqual, 1, False),
                              5, 15000714, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods47, CompareType.GreaterOrEqual, 1, False),
                              14, 15000723, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods39, CompareType.GreaterOrEqual, 1, False),
                              6, 15000715, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods42, CompareType.GreaterOrEqual, 1, False),
                              9, 15000718, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods40, CompareType.GreaterOrEqual, 1, False),
                              7, 15000716, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods41, CompareType.GreaterOrEqual, 1, False),
                              8, 15000717, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods43, CompareType.GreaterOrEqual, 1, False),
                              10, 15000719, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods46, CompareType.GreaterOrEqual, 1, False),
                              13, 15000722, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods45, CompareType.GreaterOrEqual, 1, False),
                              12, 15000721, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods44, CompareType.GreaterOrEqual, 1, False),
                              11, 15000720, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods48, CompareType.GreaterOrEqual, 1, False),
                              15, 15000730, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods49, CompareType.GreaterOrEqual, 1, False),
                              16, 15000731, -1)
            AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, goods50, CompareType.GreaterOrEqual, 1, False),
                              17, 15000732, -1)
            """State 3"""
            OpenBonfireSubmenu(0)
            assert not (CheckSpecificPersonMenuIsOpen(21, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
            """State 4"""
            if GetTalkListEntryResult() == 1:
                """State 6,24"""
                assert t000001_x23(goods34=goods34, lot2=60210, lot3=60510)
            elif GetTalkListEntryResult() == 2:
                """State 7,25"""
                assert t000001_x23(goods34=goods35, lot2=60220, lot3=60520)
            elif GetTalkListEntryResult() == 3:
                """State 8,26"""
                assert t000001_x23(goods34=goods36, lot2=60230, lot3=60530)
            elif GetTalkListEntryResult() == 4:
                """State 9,27"""
                assert t000001_x23(goods34=goods37, lot2=60240, lot3=60540)
            elif GetTalkListEntryResult() == 5:
                """State 10,28"""
                assert t000001_x23(goods34=goods38, lot2=60250, lot3=60550)
            elif GetTalkListEntryResult() == 6:
                """State 11,29"""
                assert t000001_x23(goods34=goods39, lot2=60260, lot3=60560)
            elif GetTalkListEntryResult() == 7:
                """State 12,30"""
                assert t000001_x23(goods34=goods40, lot2=60270, lot3=60570)
            elif GetTalkListEntryResult() == 8:
                """State 13,31"""
                assert t000001_x23(goods34=goods41, lot2=60280, lot3=60580)
            elif GetTalkListEntryResult() == 9:
                """State 14,32"""
                assert t000001_x23(goods34=goods42, lot2=60290, lot3=60590)
            elif GetTalkListEntryResult() == 10:
                """State 15,33"""
                assert t000001_x23(goods34=goods43, lot2=60300, lot3=60600)
            elif GetTalkListEntryResult() == 11:
                """State 16,34"""
                assert t000001_x23(goods34=goods44, lot2=60310, lot3=60610)
            elif GetTalkListEntryResult() == 12:
                """State 17,35"""
                assert t000001_x23(goods34=goods45, lot2=60320, lot3=60620)
            elif GetTalkListEntryResult() == 13:
                """State 18,36"""
                assert t000001_x23(goods34=goods46, lot2=60330, lot3=60630)
            elif GetTalkListEntryResult() == 14:
                """State 20,40"""
                assert t000001_x23(goods34=goods47, lot2=60340, lot3=60640)
            elif GetTalkListEntryResult() == 15:
                """State 21,41"""
                assert t000001_x23(goods34=goods48, lot2=60350, lot3=60650)
            elif GetTalkListEntryResult() == 16:
                """State 22,42"""
                assert t000001_x23(goods34=goods49, lot2=60360, lot3=60660)
            elif GetTalkListEntryResult() == 17:
                """State 23,43"""
                assert t000001_x23(goods34=goods50, lot2=60370, lot3=60670)
            else:
                """State 5"""
                break
            """State 19,39"""
            call = t000001_x21(goods34=goods34, goods35=goods35, goods36=goods36, goods37=goods37, goods38=goods38,
                               goods39=goods39, goods40=goods40, goods41=goods41, goods42=goods42, goods43=goods43,
                               goods44=goods44, goods45=goods45, goods46=goods46, z13=z13, z14=z14, z15=z15, z16=z16,
                               z17=z17, z18=z18, z19=z19, z20=z20, z21=z21, z22=z22, z23=z23, z24=z24, z25=z25,
                               goods47=goods47, z26=z26, goods48=goods48, goods49=goods49, goods50=goods50)
            if call.Get() == 1:
                break
            elif call.Done():
                pass
    """State 44"""
    return 0

def t000001_x23(goods34=_, lot2=_, lot3=_):
    """State 0,5"""
    if ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 98, False):
        """State 13"""
        call = t000001_x0(action2=12001040)
        if call.Get() == 0:
            """State 6"""
            assert GetCurrentStateElapsedTime() > 1
            """State 8"""
            PlayerEquipmentQuantityChange(ItemType.Goods, goods34, -1)
            PlayerEquipmentQuantityChange(ItemType.Goods, 5400, -1)
            """State 14"""
            assert t000001_x2(lot1=lot3) and GetCurrentStateElapsedTime() > 1
            """State 9"""
        elif call.Done():
            """State 7"""
            pass
    else:
        """State 3"""
        assert GetCurrentStateElapsedTime() > 1
        """State 1"""
        PlayerEquipmentQuantityChange(ItemType.Goods, goods34, -1)
        PlayerEquipmentQuantityChange(ItemType.Goods, 5400, -1)
        """State 11"""
        def ExitPause():
            GiveSpEffectToPlayer(130)
        assert t000001_x2(lot1=lot2)
        """State 2"""
        assert GetCurrentStateElapsedTime() > 1
        """State 4"""
        if ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 98, False):
            """State 12"""
            assert t000001_x4(action1=13000052)
            """State 16"""
            assert GetCurrentStateElapsedTime() > 1
            """State 17"""
            GiveSpEffectToPlayer(159998)
        else:
            """State 10"""
            assert t000001_x4(action1=13000040)
            """State 18"""
            assert GetCurrentStateElapsedTime() > 1
            """State 19"""
            GiveSpEffectToPlayer(159998)
    """State 15"""
    return 0

def t000001_x24(goods3=5200, goods4=5201, goods5=5202, goods6=5203, goods7=5204, goods8=5205, goods9=5206, goods10=5207,
                goods11=5208, goods12=5209, goods13=5210, goods14=5211, goods15=5212, goods16=5300, goods17=5301,
                goods18=5302, goods19=5303, goods20=5304, goods21=5305, goods22=5306, goods23=5307, goods24=5308,
                goods25=5309, goods26=5310, goods27=5311, goods28=5312, goods29=5213, goods30=5313, goods31=5220,
                goods32=5221, goods33=5222):
    """State 0,1"""
    if (ComparePlayerInventoryNumber(ItemType.Goods, goods3, CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods,
        goods16, CompareType.GreaterOrEqual, 1, False)):
        pass
    else:
        """State 2"""
        if (ComparePlayerInventoryNumber(ItemType.Goods, goods4, CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods,
            goods17, CompareType.GreaterOrEqual, 1, False)):
            pass
        else:
            """State 3"""
            if (ComparePlayerInventoryNumber(ItemType.Goods, goods5, CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods,
                goods18, CompareType.GreaterOrEqual, 1, False)):
                pass
            else:
                """State 4"""
                if (ComparePlayerInventoryNumber(ItemType.Goods, goods6, CompareType.GreaterOrEqual, 1, False)
                    or ComparePlayerInventoryNumber(ItemType.Goods, goods19, CompareType.GreaterOrEqual, 1, False)):
                    pass
                else:
                    """State 5"""
                    if (ComparePlayerInventoryNumber(ItemType.Goods, goods7, CompareType.GreaterOrEqual, 1, False)
                        or ComparePlayerInventoryNumber(ItemType.Goods, goods20, CompareType.GreaterOrEqual, 1,
                        False)):
                        pass
                    else:
                        """State 6"""
                        if (ComparePlayerInventoryNumber(ItemType.Goods, goods8, CompareType.GreaterOrEqual, 1,
                            False) or ComparePlayerInventoryNumber(ItemType.Goods, goods21, CompareType.GreaterOrEqual,
                            1, False)):
                            pass
                        else:
                            """State 7"""
                            if (ComparePlayerInventoryNumber(ItemType.Goods, goods9, CompareType.GreaterOrEqual,
                                1, False) or ComparePlayerInventoryNumber(ItemType.Goods, goods22, CompareType.GreaterOrEqual,
                                1, False)):
                                pass
                            else:
                                """State 8"""
                                if (ComparePlayerInventoryNumber(ItemType.Goods, goods10, CompareType.GreaterOrEqual,
                                    1, False) or ComparePlayerInventoryNumber(ItemType.Goods, goods23, CompareType.GreaterOrEqual,
                                    1, False)):
                                    pass
                                else:
                                    """State 9"""
                                    if (ComparePlayerInventoryNumber(ItemType.Goods, goods11, CompareType.GreaterOrEqual,
                                        1, False) or ComparePlayerInventoryNumber(ItemType.Goods, goods24, CompareType.GreaterOrEqual,
                                        1, False)):
                                        pass
                                    else:
                                        """State 10"""
                                        if (ComparePlayerInventoryNumber(ItemType.Goods, goods12, CompareType.GreaterOrEqual,
                                            1, False) or ComparePlayerInventoryNumber(ItemType.Goods, goods25,
                                            CompareType.GreaterOrEqual, 1, False)):
                                            pass
                                        else:
                                            """State 11"""
                                            if (ComparePlayerInventoryNumber(ItemType.Goods, goods13, CompareType.GreaterOrEqual,
                                                1, False) or ComparePlayerInventoryNumber(ItemType.Goods, goods26,
                                                CompareType.GreaterOrEqual, 1, False)):
                                                pass
                                            else:
                                                """State 12"""
                                                if (ComparePlayerInventoryNumber(ItemType.Goods, goods14, CompareType.GreaterOrEqual,
                                                    1, False) or ComparePlayerInventoryNumber(ItemType.Goods, goods27,
                                                    CompareType.GreaterOrEqual, 1, False)):
                                                    pass
                                                else:
                                                    """State 13"""
                                                    if (ComparePlayerInventoryNumber(ItemType.Goods, goods15, CompareType.GreaterOrEqual,
                                                        1, False) or ComparePlayerInventoryNumber(ItemType.Goods,
                                                        goods28, CompareType.GreaterOrEqual, 1, False)):
                                                        pass
                                                    else:
                                                        """State 14"""
                                                        if (ComparePlayerInventoryNumber(ItemType.Goods, goods29,
                                                            CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods,
                                                            goods30, CompareType.GreaterOrEqual, 1, False)):
                                                            pass
                                                        else:
                                                            """State 15"""
                                                            if (ComparePlayerInventoryNumber(ItemType.Goods, goods31,
                                                                CompareType.GreaterOrEqual, 1, False) or ComparePlayerInventoryNumber(ItemType.Goods,
                                                                5320, CompareType.GreaterOrEqual, 1, False)):
                                                                pass
                                                            else:
                                                                """State 16"""
                                                                if (ComparePlayerInventoryNumber(ItemType.Goods,
                                                                    goods32, CompareType.GreaterOrEqual, 1, False)
                                                                    or ComparePlayerInventoryNumber(ItemType.Goods,
                                                                    5321, CompareType.GreaterOrEqual, 1, False)):
                                                                    pass
                                                                else:
                                                                    """State 17"""
                                                                    if (ComparePlayerInventoryNumber(ItemType.Goods,
                                                                        goods33, CompareType.GreaterOrEqual, 1, False)
                                                                        or ComparePlayerInventoryNumber(ItemType.Goods,
                                                                        5322, CompareType.GreaterOrEqual, 1, False)):
                                                                        pass
                                                                    else:
                                                                        """State 19"""
                                                                        return 1
    """State 18"""
    return 0

def t000001_x25():
    """State 0,1"""
    if ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 98, False):
        """State 2"""
        assert t000001_x4(action1=13000041)
    else:
        """State 3"""
        assert t000001_x26(val2=5, z7=14, z8=5, z9=26, z10=6, z11=51, z12=7)
    """State 4"""
    return 0

def t000001_x26(val2=5, z7=14, z8=5, z9=26, z10=6, z11=51, z12=7):
    """State 0,1,2,6"""
    assert t000001_x27(val2=val2)
    """State 10"""
    return 0

def t000001_x27(val2=5):
    """State 0,1"""
    SetMessageTagValue(0, val2)
    """State 7"""
    call = t000001_x0(action2=12001000)
    if call.Get() == 1:
        pass
    elif call.Done():
        """State 2"""
        if ComparePlayerInventoryNumber(ItemType.Goods, 1200, CompareType.GreaterOrEqual, val2, False):
            """State 5"""
            assert GetCurrentStateElapsedTime() > 1
            """State 3"""
            PlayerEquipmentQuantityChange(ItemType.Goods, 1200, -1 * val2)
            """State 10"""
            def ExitPause():
                GiveSpEffectToPlayer(130)
            assert t000001_x2(lot1=60200)
            """State 4"""
            assert GetCurrentStateElapsedTime() > 1
            """State 6"""
            if ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 98, False):
                """State 11"""
                assert t000001_x4(action1=13000052)
            else:
                """State 9"""
                assert t000001_x4(action1=13000051)
                """State 13"""
                assert GetCurrentStateElapsedTime() > 1
                """State 14"""
                GiveSpEffectToPlayer(159998)
        else:
            """State 8"""
            assert t000001_x4(action1=13000050)
    """State 12"""
    return 0

def t000001_x28(goods2=_, lot1=_):
    """State 0,1"""
    if ComparePlayerInventoryNumber(ItemType.Goods, goods2, CompareType.GreaterOrEqual, 1, False):
        """State 4"""
        return 1
    else:
        """State 2"""
        def ExitPause():
            GiveSpEffectToPlayer(130)
        assert t000001_x2(lot1=lot1)
        """State 3"""
        return 0

def t000001_x29():
    """State 0,2"""
    call = t000001_x28(goods2=4100, lot1=60100)
    if call.Get() == 0:
        pass
    elif call.Done():
        """State 3"""
        call = t000001_x28(goods2=4101, lot1=60110)
        if call.Get() == 0:
            pass
        elif call.Done():
            """State 4"""
            call = t000001_x28(goods2=4102, lot1=60120)
            if call.Get() == 0:
                pass
            elif call.Done():
                """State 5"""
                call = t000001_x28(goods2=4103, lot1=60130)
                if call.Get() == 0:
                    pass
                elif call.Done():
                    """State 6"""
                    call = t000001_x28(goods2=4104, lot1=60140)
                    if call.Get() == 0:
                        pass
                    elif call.Done():
                        """State 7"""
                        call = t000001_x28(goods2=4105, lot1=60150)
                        if call.Get() == 0:
                            pass
                        elif call.Done():
                            """State 8"""
                            call = t000001_x28(goods2=4106, lot1=60160)
                            if call.Get() == 0:
                                pass
                            elif call.Done():
                                """State 9"""
                                call = t000001_x28(goods2=4107, lot1=60170)
                                if call.Get() == 0:
                                    pass
                                elif call.Done():
                                    """State 11"""
                                    call = t000001_x28(goods2=4108, lot1=60180)
                                    if call.Get() == 0:
                                        pass
                                    elif call.Done():
                                        """State 1"""
                                        RequestUnlockTrophy(Trophy.PeakPhysicalStrength)
                                        """State 10"""
                                        def ExitPause():
                                            GiveSpEffectToPlayer(130)
                                        assert t000001_x2(lot1=60190)
    """State 12"""
    return 0

def t000001_x30():
    """State 0,11"""
    call = t000001_x31()
    if call.Get() == 1:
        """State 7"""
        assert t000001_x4(action1=13000080)
    elif call.Done():
        """State 8"""
        call = t000001_x0(action2=12001010)
        if call.Get() == 1:
            pass
        elif call.Done():
            """State 1"""
            if ComparePlayerInventoryNumber(ItemType.Goods, 5600, CompareType.Equal, 0, False):
                """State 9"""
                assert t000001_x4(action1=13000070)
            else:
                """State 4"""
                TurnCharacterToFaceEntity(710370, 10000, -1)
                assert GetCurrentStateElapsedTime() > 2.5
                """State 3"""
                PlayerEquipmentQuantityChange(ItemType.Goods, 5600, -1)
                """State 6"""
                SetEventFlag(627, FlagState.On)
                """State 10"""
                assert t000001_x32()
                """State 2"""
                assert GetEventFlag(624)
                """State 5"""
                SetEventFlag(624, FlagState.Off)
                """State 12"""
                assert t000001_x4(action1=13000060)
    """State 13"""
    return 0

def t000001_x31():
    """State 0,1"""
    call = t000001_x33(flag1=70002000)
    if call.Get() == 1:
        pass
    elif call.Done():
        """State 2"""
        call = t000001_x33(flag1=70002005)
        if call.Get() == 1:
            pass
        elif call.Done():
            """State 3"""
            call = t000001_x33(flag1=70002010)
            if call.Get() == 1:
                pass
            elif call.Done():
                """State 4"""
                call = t000001_x33(flag1=70002015)
                if call.Get() == 1:
                    pass
                elif call.Done():
                    """State 5"""
                    call = t000001_x33(flag1=70002020)
                    if call.Get() == 1:
                        pass
                    elif call.Done():
                        """State 6"""
                        call = t000001_x33(flag1=70002025)
                        if call.Get() == 1:
                            pass
                        elif call.Done():
                            """State 7"""
                            call = t000001_x33(flag1=70002030)
                            if call.Get() == 1:
                                pass
                            elif call.Done():
                                """State 8"""
                                call = t000001_x33(flag1=70002035)
                                if call.Get() == 1:
                                    pass
                                elif call.Done():
                                    """State 9"""
                                    call = t000001_x33(flag1=70002040)
                                    if call.Get() == 1:
                                        pass
                                    elif call.Done():
                                        """State 10"""
                                        call = t000001_x33(flag1=70002045)
                                        if call.Get() == 1:
                                            pass
                                        elif call.Done():
                                            """State 11"""
                                            call = t000001_x33(flag1=70002050)
                                            if call.Get() == 1:
                                                pass
                                            elif call.Done():
                                                """State 12"""
                                                call = t000001_x33(flag1=70002055)
                                                if call.Get() == 1:
                                                    pass
                                                elif call.Done():
                                                    """State 13"""
                                                    call = t000001_x33(flag1=70002060)
                                                    if call.Get() == 1:
                                                        pass
                                                    elif call.Done():
                                                        """State 14"""
                                                        call = t000001_x33(flag1=70002065)
                                                        if call.Get() == 1:
                                                            pass
                                                        elif call.Done():
                                                            """State 15"""
                                                            call = t000001_x33(flag1=70002070)
                                                            if call.Get() == 1:
                                                                pass
                                                            elif call.Done():
                                                                """State 16"""
                                                                call = t000001_x33(flag1=70002075)
                                                                if call.Get() == 1:
                                                                    pass
                                                                elif call.Done():
                                                                    """State 17"""
                                                                    call = t000001_x33(flag1=70002080)
                                                                    if call.Get() == 1:
                                                                        pass
                                                                    elif call.Done():
                                                                        """State 19"""
                                                                        return 1
    """State 18"""
    return 0

def t000001_x32():
    """State 0,17"""
    assert t000001_x35(flag1=70002000, flag2=70003300, z4=9500)
    """State 1"""
    assert t000001_x34(flag3=70002005, flag4=70003301, z5=9515)
    """State 2"""
    assert t000001_x34(flag3=70002010, flag4=70003302, z5=9510)
    """State 3"""
    assert t000001_x34(flag3=70002015, flag4=70003303, z5=9501)
    """State 4"""
    assert t000001_x34(flag3=70002020, flag4=70003304, z5=9516)
    """State 5"""
    assert t000001_x34(flag3=70002025, flag4=70003305, z5=9503)
    """State 6"""
    assert t000001_x34(flag3=70002030, flag4=70003306, z5=9504)
    """State 7"""
    assert t000001_x34(flag3=70002035, flag4=70003307, z5=9505)
    """State 8"""
    assert t000001_x34(flag3=70002040, flag4=70003308, z5=9511)
    """State 9"""
    assert t000001_x34(flag3=70002045, flag4=70003309, z5=9502)
    """State 10"""
    assert t000001_x34(flag3=70002050, flag4=70003310, z5=9520)
    """State 11"""
    assert t000001_x34(flag3=70002055, flag4=70003311, z5=9521)
    """State 12"""
    assert t000001_x34(flag3=70002060, flag4=70003312, z5=9522)
    """State 13"""
    assert t000001_x34(flag3=70002065, flag4=70003313, z5=9523)
    """State 14"""
    assert t000001_x34(flag3=70002070, flag4=70003314, z5=9524)
    """State 15"""
    assert t000001_x34(flag3=70002075, flag4=70003315, z5=9525)
    """State 16"""
    assert t000001_x34(flag3=70002080, flag4=70003316, z5=9526)
    """State 18"""
    return 0

def t000001_x33(flag1=_):
    """State 0,1"""
    if GetEventFlag(flag1):
        """State 3"""
        return 1
    else:
        """State 2"""
        return 0

def t000001_x34(flag3=_, flag4=_, z5=_):
    """State 0,2"""
    call = t000001_x33(flag1=flag3)
    if call.Get() == 0:
        pass
    elif call.Done():
        """State 1"""
        SetEventFlag(flag3, FlagState.Off)
        SetEventFlagIf(not GetEventFlag(9803), flag4, FlagState.On)
    """State 3"""
    return 0

def t000001_x35(flag1=70002000, flag2=70003300, z4=9500):
    """State 0,2"""
    call = t000001_x33(flag1=flag1)
    if call.Get() == 0:
        pass
    elif call.Done():
        """State 1"""
        SetEventFlag(flag1, FlagState.Off)
        SetEventFlagIf(not GetEventFlag(9803), flag2, FlagState.On)
        SetEventFlag(71100147, FlagState.On)
    """State 3"""
    return 0

def t000001_x36():
    """State 0,14"""
    MainBonfireMenuFlag()
    while True:
        """State 1"""
        ClearTalkListData()
        """State 2"""
        AddTalkListDataIf(f124(1) == True, 1, 15001001, 6001)
        AddTalkListDataIf(f124(2) == True, 2, 15001002, 6001)
        AddTalkListDataIf(f124(3) == True, 3, 15001003, 6001)
        AddTalkListDataIf(f124(4) == True, 4, 15001004, 6001)
        """State 3"""
        OpenBonfireSubmenu(1)
        assert not (CheckSpecificPersonMenuIsOpen(21, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
        """State 4"""
        if GetTalkListEntryResult() == 1:
            """State 5"""
            c1_130(1)
        elif GetTalkListEntryResult() == 2:
            """State 6"""
            c1_130(2)
        elif GetTalkListEntryResult() == 3:
            """State 7"""
            c1_130(3)
        elif GetTalkListEntryResult() == 4:
            """State 8"""
            c1_130(4)
        else:
            """State 9,13"""
            MainBonfireMenuFlag()
            """State 15"""
            return 0
        """State 10"""
        assert GetCurrentStateElapsedFrames() > 1
        """State 11"""
        if f126() == True:
            break
        elif not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0)):
            pass
    """State 12"""
    Quit()

def t000001_x37():
    while True:
        """State 0"""
        ClearTalkListData()
        AddTalkListDataIf(not GetEventFlag(9830), 3, 15000451, -1)
        AddTalkListDataIf(not GetEventFlag(6911), 2, 14011000, -1)
        AddTalkListData(5, 15017004, -1)
        AddTalkListData(4, 15023002, -1)
        AddTalkListDataIf(GetEventFlag(6911), 1, 14010010, -1)
        OpenBonfireSubmenu(0)
        assert not (CheckSpecificPersonMenuIsOpen(21, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
        """State 1"""
        if GetTalkListEntryResult() == 1:
            """State 2"""
            EnableCharmHardships(False)
            if not ComparePlayerInventoryNumber(ItemType.Goods, 9003, CompareType.Greater, 0, False):
                """State 3"""
                SetEventFlag(50006106, FlagState.Off)
                assert t000001_x2(lot1=61006)
            else:
                pass
            """State 4"""
            assert t000001_x4(action1=13010100)
        elif GetTalkListEntryResult() == 2:
            """State 5"""
            if not GetEventFlag(6910):
                """State 6"""
                SetEventFlag(8899, FlagState.On)
            else:
                pass
            """State 7"""
            PlayerEquipmentQuantityChange(ItemType.Goods, 9003, -1)
            EnableCharmHardships(True)
            assert t000001_x4(action1=13011100)
        elif GetTalkListEntryResult() == 3:
            """State 8"""
            SetEventFlag(9830, FlagState.On)
            assert t000001_x2(lot1=3400)
        elif GetTalkListEntryResult() == 4:
            """State 9"""
            assert t000001_x8(goods51=3000, goods52=4400, z43=30)
        elif GetTalkListEntryResult() == 5:
            """State 10"""
            OpenSellShop(-1, -1)
            assert not (CheckSpecificPersonMenuIsOpen(6, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
        elif GetTalkListEntryResult() == 10:
            """State 11"""
            OpenTranspositionShop(1101000, 1101009)
            assert not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
        elif GetTalkListEntryResult() == 11:
            """State 12"""
            UpgradeProstheticsMenu()
            assert not (CheckSpecificPersonMenuIsOpen(-1, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
        else:
            """State 13"""
            return 0

def t000001_x38():
    while True:
        """State 0"""
        ClearTalkListData()
        AddTalkListData(1, 88999999, -1)
        AddTalkListData(2, 89000001, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 1, False),
                          3, 89000002, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 2, False),
                          4, 89000003, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 3, False),
                          5, 89000004, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 4, False),
                          6, 89000005, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 5, False),
                          7, 89000006, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 6, False),
                          8, 89000007, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 7, False),
                          9, 89000008, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 8, False),
                          10, 89000009, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 9, False),
                          11, 89000010, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 10, False),
                          12, 89000011, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 11, False),
                          13, 89000012, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 12, False),
                          14, 89000013, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 13, False),
                          15, 89000014, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 14, False),
                          16, 89000015, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 15, False),
                          17, 89000016, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 16, False),
                          18, 89000017, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 17, False),
                          19, 89000018, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 18, False),
                          20, 89000019, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 19, False),
                          21, 89000020, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 20, False),
                          22, 89000021, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 21, False),
                          23, 89000022, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 22, False),
                          24, 89000023, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 23, False),
                          25, 89000024, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 24, False),
                          26, 89000025, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 25, False),
                          27, 89000026, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 26, False),
                          28, 89000027, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 27, False),
                          29, 89000028, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 28, False),
                          30, 89000029, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 29, False),
                          31, 89000030, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 30, False),
                          32, 89000031, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 31, False),
                          33, 89000032, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 32, False),
                          34, 89000033, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 33, False),
                          35, 89000034, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 34, False),
                          36, 89000035, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 35, False),
                          37, 89000036, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 36, False),
                          38, 89000037, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 37, False),
                          39, 89000038, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 38, False),
                          40, 89000039, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 39, False),
                          41, 89000040, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 40, False),
                          42, 89000041, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 41, False),
                          43, 89000042, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 42, False),
                          44, 89000043, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 43, False),
                          45, 89000044, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 44, False),
                          46, 89000045, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 45, False),
                          47, 89000046, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 46, False),
                          48, 89000047, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 47, False),
                          49, 89000048, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 48, False),
                          50, 89000049, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 49, False),
                          51, 89000050, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 59, False),
                          61, 89000060, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 69, False),
                          71, 89000070, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 79, False),
                          81, 89000080, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 89, False),
                          91, 89000090, -1)
        AddTalkListDataIf(ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.GreaterOrEqual, 98, False),
                          100, 89000099, -1)
        OpenBonfireSubmenu(0)
        assert not (CheckSpecificPersonMenuIsOpen(21, 0) and not CheckSpecificPersonGenericDialogIsOpen(0))
        """State 1"""
        if GetTalkListEntryResult() == 1:
            """State 304"""
            SetEventFlag(1000601, FlagState.Off)
            SetEventFlag(1000602, FlagState.Off)
            SetEventFlag(1000603, FlagState.Off)
            SetEventFlag(1000604, FlagState.Off)
            SetEventFlag(1000605, FlagState.Off)
            SetEventFlag(1000606, FlagState.Off)
            SetEventFlag(1000607, FlagState.Off)
            SetEventFlag(1000608, FlagState.Off)
            SetEventFlag(1000609, FlagState.Off)
            SetEventFlag(1000610, FlagState.Off)
            SetEventFlag(1000611, FlagState.Off)
            SetEventFlag(1000612, FlagState.Off)
            SetEventFlag(1000613, FlagState.Off)
            SetEventFlag(1000614, FlagState.Off)
            SetEventFlag(1000615, FlagState.Off)
            SetEventFlag(1000616, FlagState.Off)
            SetEventFlag(1000617, FlagState.Off)
            SetEventFlag(1000618, FlagState.Off)
            SetEventFlag(1000619, FlagState.Off)
            SetEventFlag(1000620, FlagState.Off)
            SetEventFlag(1000621, FlagState.Off)
            SetEventFlag(1000622, FlagState.Off)
            SetEventFlag(1000623, FlagState.Off)
            SetEventFlag(1000624, FlagState.Off)
            SetEventFlag(1000625, FlagState.Off)
            SetEventFlag(1000626, FlagState.Off)
            SetEventFlag(1000627, FlagState.Off)
            SetEventFlag(1000628, FlagState.Off)
            SetEventFlag(1000629, FlagState.Off)
            SetEventFlag(1000630, FlagState.Off)
            SetEventFlag(1000631, FlagState.Off)
            SetEventFlag(1000632, FlagState.Off)
            SetEventFlag(1000633, FlagState.Off)
            SetEventFlag(1000634, FlagState.Off)
            SetEventFlag(1000635, FlagState.Off)
            SetEventFlag(1000636, FlagState.Off)
            SetEventFlag(1000637, FlagState.Off)
            SetEventFlag(1000638, FlagState.Off)
            SetEventFlag(1000639, FlagState.Off)
            SetEventFlag(1000640, FlagState.Off)
            SetEventFlag(1000641, FlagState.Off)
            SetEventFlag(1000642, FlagState.Off)
            SetEventFlag(1000643, FlagState.Off)
            SetEventFlag(1000644, FlagState.Off)
            SetEventFlag(1000645, FlagState.Off)
            SetEventFlag(1000646, FlagState.Off)
            SetEventFlag(1000647, FlagState.Off)
            SetEventFlag(1000648, FlagState.Off)
            SetEventFlag(1000649, FlagState.Off)
            SetEventFlag(1000650, FlagState.Off)
            SetEventFlag(1000651, FlagState.Off)
            SetEventFlag(1000652, FlagState.Off)
            SetEventFlag(1000653, FlagState.Off)
            SetEventFlag(1000654, FlagState.Off)
            SetEventFlag(1000655, FlagState.Off)
            SetEventFlag(1000656, FlagState.Off)
            SetEventFlag(1000657, FlagState.Off)
            SetEventFlag(1000658, FlagState.Off)
            SetEventFlag(1000659, FlagState.Off)
            SetEventFlag(1000660, FlagState.Off)
            SetEventFlag(1000661, FlagState.Off)
            SetEventFlag(1000662, FlagState.Off)
            SetEventFlag(1000663, FlagState.Off)
            SetEventFlag(1000664, FlagState.Off)
            SetEventFlag(1000665, FlagState.Off)
            SetEventFlag(1000666, FlagState.Off)
            SetEventFlag(1000667, FlagState.Off)
            SetEventFlag(1000668, FlagState.Off)
            SetEventFlag(1000669, FlagState.Off)
            SetEventFlag(1000670, FlagState.Off)
            SetEventFlag(1000671, FlagState.Off)
            SetEventFlag(1000672, FlagState.Off)
            SetEventFlag(1000673, FlagState.Off)
            SetEventFlag(1000674, FlagState.Off)
            SetEventFlag(1000675, FlagState.Off)
            SetEventFlag(1000676, FlagState.Off)
            SetEventFlag(1000677, FlagState.Off)
            SetEventFlag(1000678, FlagState.Off)
            SetEventFlag(1000679, FlagState.Off)
            SetEventFlag(1000680, FlagState.Off)
            SetEventFlag(1000681, FlagState.Off)
            SetEventFlag(1000682, FlagState.Off)
            SetEventFlag(1000683, FlagState.Off)
            SetEventFlag(1000684, FlagState.Off)
            SetEventFlag(1000685, FlagState.Off)
            SetEventFlag(1000686, FlagState.Off)
            SetEventFlag(1000687, FlagState.Off)
            SetEventFlag(1000688, FlagState.Off)
            SetEventFlag(1000689, FlagState.Off)
            SetEventFlag(1000690, FlagState.Off)
            SetEventFlag(1000691, FlagState.Off)
            SetEventFlag(1000692, FlagState.Off)
            SetEventFlag(1000693, FlagState.Off)
            SetEventFlag(1000694, FlagState.Off)
            SetEventFlag(1000695, FlagState.Off)
            SetEventFlag(1000696, FlagState.Off)
            SetEventFlag(1000697, FlagState.Off)
            SetEventFlag(1000698, FlagState.Off)
            SetEventFlag(1000699, FlagState.Off)
            """State 2"""
            assert GetCurrentStateElapsedFrames() > 1
            """State 3"""
            SetEventFlag(1000599, FlagState.Off)
            GiveSpEffectToPlayer(159996)
            GiveSpEffectToPlayer(159998)
            assert GetCurrentStateElapsedFrames() > 5
            """State 4"""
            if ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 98, False):
                """State 5"""
                GiveSpEffectToPlayer(160099)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 97, False):
                """State 6"""
                GiveSpEffectToPlayer(160098)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 96, False):
                """State 7"""
                GiveSpEffectToPlayer(160097)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 95, False):
                """State 8"""
                GiveSpEffectToPlayer(160096)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 94, False):
                """State 9"""
                GiveSpEffectToPlayer(160095)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 93, False):
                """State 10"""
                GiveSpEffectToPlayer(160094)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 92, False):
                """State 11"""
                GiveSpEffectToPlayer(160093)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 91, False):
                """State 12"""
                GiveSpEffectToPlayer(160092)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 90, False):
                """State 13"""
                GiveSpEffectToPlayer(160091)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 89, False):
                """State 14"""
                GiveSpEffectToPlayer(160090)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 88, False):
                """State 15"""
                GiveSpEffectToPlayer(160089)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 87, False):
                """State 16"""
                GiveSpEffectToPlayer(160088)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 86, False):
                """State 17"""
                GiveSpEffectToPlayer(160087)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 85, False):
                """State 18"""
                GiveSpEffectToPlayer(160086)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 84, False):
                """State 19"""
                GiveSpEffectToPlayer(160085)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 83, False):
                """State 20"""
                GiveSpEffectToPlayer(160084)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 82, False):
                """State 21"""
                GiveSpEffectToPlayer(160083)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 81, False):
                """State 22"""
                GiveSpEffectToPlayer(160082)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 80, False):
                """State 23"""
                GiveSpEffectToPlayer(160081)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 79, False):
                """State 24"""
                GiveSpEffectToPlayer(160080)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 78, False):
                """State 25"""
                GiveSpEffectToPlayer(160079)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 77, False):
                """State 26"""
                GiveSpEffectToPlayer(160078)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 76, False):
                """State 27"""
                GiveSpEffectToPlayer(160077)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 75, False):
                """State 28"""
                GiveSpEffectToPlayer(160076)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 74, False):
                """State 29"""
                GiveSpEffectToPlayer(160075)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 73, False):
                """State 30"""
                GiveSpEffectToPlayer(160074)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 72, False):
                """State 31"""
                GiveSpEffectToPlayer(160073)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 71, False):
                """State 32"""
                GiveSpEffectToPlayer(160072)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 70, False):
                """State 33"""
                GiveSpEffectToPlayer(160071)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 69, False):
                """State 34"""
                GiveSpEffectToPlayer(160070)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 68, False):
                """State 35"""
                GiveSpEffectToPlayer(160069)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 67, False):
                """State 36"""
                GiveSpEffectToPlayer(160068)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 66, False):
                """State 37"""
                GiveSpEffectToPlayer(160067)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 65, False):
                """State 38"""
                GiveSpEffectToPlayer(160066)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 64, False):
                """State 39"""
                GiveSpEffectToPlayer(160065)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 63, False):
                """State 40"""
                GiveSpEffectToPlayer(160064)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 62, False):
                """State 41"""
                GiveSpEffectToPlayer(160063)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 61, False):
                """State 42"""
                GiveSpEffectToPlayer(160062)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 60, False):
                """State 43"""
                GiveSpEffectToPlayer(160061)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 59, False):
                """State 44"""
                GiveSpEffectToPlayer(160060)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 58, False):
                """State 45"""
                GiveSpEffectToPlayer(160059)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 57, False):
                """State 46"""
                GiveSpEffectToPlayer(160058)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 56, False):
                """State 47"""
                GiveSpEffectToPlayer(160057)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 55, False):
                """State 48"""
                GiveSpEffectToPlayer(160056)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 54, False):
                """State 49"""
                GiveSpEffectToPlayer(160055)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 53, False):
                """State 50"""
                GiveSpEffectToPlayer(160054)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 52, False):
                """State 51"""
                GiveSpEffectToPlayer(160053)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 51, False):
                """State 52"""
                GiveSpEffectToPlayer(160052)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 50, False):
                """State 53"""
                GiveSpEffectToPlayer(160051)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 49, False):
                """State 54"""
                GiveSpEffectToPlayer(160050)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 48, False):
                """State 55"""
                GiveSpEffectToPlayer(160049)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 47, False):
                """State 56"""
                GiveSpEffectToPlayer(160048)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 46, False):
                """State 57"""
                GiveSpEffectToPlayer(160047)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 45, False):
                """State 58"""
                GiveSpEffectToPlayer(160046)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 44, False):
                """State 59"""
                GiveSpEffectToPlayer(160045)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 43, False):
                """State 60"""
                GiveSpEffectToPlayer(160044)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 42, False):
                """State 61"""
                GiveSpEffectToPlayer(160043)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 41, False):
                """State 62"""
                GiveSpEffectToPlayer(160042)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 40, False):
                """State 63"""
                GiveSpEffectToPlayer(160041)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 39, False):
                """State 64"""
                GiveSpEffectToPlayer(160040)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 38, False):
                """State 65"""
                GiveSpEffectToPlayer(160039)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 37, False):
                """State 66"""
                GiveSpEffectToPlayer(160038)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 36, False):
                """State 67"""
                GiveSpEffectToPlayer(160037)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 35, False):
                """State 68"""
                GiveSpEffectToPlayer(160036)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 34, False):
                """State 69"""
                GiveSpEffectToPlayer(160035)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 33, False):
                """State 70"""
                GiveSpEffectToPlayer(160034)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 32, False):
                """State 71"""
                GiveSpEffectToPlayer(160033)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 31, False):
                """State 72"""
                GiveSpEffectToPlayer(160032)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 30, False):
                """State 73"""
                GiveSpEffectToPlayer(160031)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 29, False):
                """State 74"""
                GiveSpEffectToPlayer(160030)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 28, False):
                """State 75"""
                GiveSpEffectToPlayer(160029)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 27, False):
                """State 76"""
                GiveSpEffectToPlayer(160028)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 26, False):
                """State 77"""
                GiveSpEffectToPlayer(160027)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 25, False):
                """State 78"""
                GiveSpEffectToPlayer(160026)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 24, False):
                """State 79"""
                GiveSpEffectToPlayer(160025)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 23, False):
                """State 80"""
                GiveSpEffectToPlayer(160024)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 22, False):
                """State 81"""
                GiveSpEffectToPlayer(160023)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 21, False):
                """State 82"""
                GiveSpEffectToPlayer(160022)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 20, False):
                """State 83"""
                GiveSpEffectToPlayer(160021)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 19, False):
                """State 84"""
                GiveSpEffectToPlayer(160020)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 18, False):
                """State 85"""
                GiveSpEffectToPlayer(160019)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 17, False):
                """State 86"""
                GiveSpEffectToPlayer(160018)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 16, False):
                """State 87"""
                GiveSpEffectToPlayer(160017)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 15, False):
                """State 88"""
                GiveSpEffectToPlayer(160016)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 14, False):
                """State 89"""
                GiveSpEffectToPlayer(160015)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 13, False):
                """State 90"""
                GiveSpEffectToPlayer(160014)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 12, False):
                """State 91"""
                GiveSpEffectToPlayer(160013)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 11, False):
                """State 92"""
                GiveSpEffectToPlayer(160012)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 10, False):
                """State 93"""
                GiveSpEffectToPlayer(160011)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 9, False):
                """State 94"""
                GiveSpEffectToPlayer(160010)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 8, False):
                """State 95"""
                GiveSpEffectToPlayer(160009)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 7, False):
                """State 96"""
                GiveSpEffectToPlayer(160008)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 6, False):
                """State 97"""
                GiveSpEffectToPlayer(160007)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 5, False):
                """State 98"""
                GiveSpEffectToPlayer(160006)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 4, False):
                """State 99"""
                GiveSpEffectToPlayer(160005)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 3, False):
                """State 100"""
                GiveSpEffectToPlayer(160004)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 2, False):
                """State 101"""
                GiveSpEffectToPlayer(160003)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 1, False):
                """State 102"""
                GiveSpEffectToPlayer(160002)
            elif ComparePlayerInventoryNumber(ItemType.Goods, 5100, CompareType.Equal, 0, False):
                """State 103"""
                GiveSpEffectToPlayer(160001)
            """State 104"""
            TurnCharacterToFaceEntity(710340, 10000, -1)
            GiveSpEffectToPlayer(131)
            assert GetCurrentStateElapsedTime() > 2.85
        elif GetTalkListEntryResult() == 2:
            """State 105"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 106"""
            GiveSpEffectToPlayer(160001)
            SetEventFlag(1000601, FlagState.On)
        elif GetTalkListEntryResult() == 3:
            """State 107"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 108"""
            GiveSpEffectToPlayer(160002)
            SetEventFlag(1000602, FlagState.On)
        elif GetTalkListEntryResult() == 4:
            """State 109"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 110"""
            GiveSpEffectToPlayer(160003)
            SetEventFlag(1000603, FlagState.On)
        elif GetTalkListEntryResult() == 5:
            """State 111"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 112"""
            GiveSpEffectToPlayer(160004)
            SetEventFlag(1000604, FlagState.On)
        elif GetTalkListEntryResult() == 6:
            """State 113"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 114"""
            GiveSpEffectToPlayer(160005)
            SetEventFlag(1000605, FlagState.On)
        elif GetTalkListEntryResult() == 7:
            """State 115"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 116"""
            GiveSpEffectToPlayer(160006)
            SetEventFlag(1000606, FlagState.On)
        elif GetTalkListEntryResult() == 8:
            """State 117"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 118"""
            GiveSpEffectToPlayer(160007)
            SetEventFlag(1000607, FlagState.On)
        elif GetTalkListEntryResult() == 9:
            """State 119"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 120"""
            GiveSpEffectToPlayer(160008)
            SetEventFlag(1000608, FlagState.On)
        elif GetTalkListEntryResult() == 10:
            """State 121"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 122"""
            GiveSpEffectToPlayer(160009)
            SetEventFlag(1000609, FlagState.On)
        elif GetTalkListEntryResult() == 11:
            """State 123"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 124"""
            GiveSpEffectToPlayer(160010)
            SetEventFlag(1000610, FlagState.On)
        elif GetTalkListEntryResult() == 12:
            """State 125"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 126"""
            GiveSpEffectToPlayer(160011)
            SetEventFlag(1000611, FlagState.On)
        elif GetTalkListEntryResult() == 13:
            """State 127"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 128"""
            GiveSpEffectToPlayer(160012)
            SetEventFlag(1000612, FlagState.On)
        elif GetTalkListEntryResult() == 14:
            """State 129"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 130"""
            GiveSpEffectToPlayer(160013)
            SetEventFlag(1000613, FlagState.On)
        elif GetTalkListEntryResult() == 15:
            """State 131"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 132"""
            GiveSpEffectToPlayer(160014)
            SetEventFlag(1000614, FlagState.On)
        elif GetTalkListEntryResult() == 16:
            """State 133"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 134"""
            GiveSpEffectToPlayer(160015)
            SetEventFlag(1000615, FlagState.On)
        elif GetTalkListEntryResult() == 17:
            """State 135"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 136"""
            GiveSpEffectToPlayer(160016)
            SetEventFlag(1000616, FlagState.On)
        elif GetTalkListEntryResult() == 18:
            """State 137"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 138"""
            GiveSpEffectToPlayer(160017)
            SetEventFlag(1000617, FlagState.On)
        elif GetTalkListEntryResult() == 19:
            """State 139"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 140"""
            GiveSpEffectToPlayer(160018)
            SetEventFlag(1000618, FlagState.On)
        elif GetTalkListEntryResult() == 20:
            """State 141"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 142"""
            GiveSpEffectToPlayer(160019)
            SetEventFlag(1000619, FlagState.On)
        elif GetTalkListEntryResult() == 21:
            """State 143"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 144"""
            GiveSpEffectToPlayer(160020)
            SetEventFlag(1000620, FlagState.On)
        elif GetTalkListEntryResult() == 22:
            """State 145"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 146"""
            GiveSpEffectToPlayer(160021)
            SetEventFlag(1000621, FlagState.On)
        elif GetTalkListEntryResult() == 23:
            """State 147"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 148"""
            GiveSpEffectToPlayer(160022)
            SetEventFlag(1000622, FlagState.On)
        elif GetTalkListEntryResult() == 24:
            """State 149"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 150"""
            GiveSpEffectToPlayer(160023)
            SetEventFlag(1000623, FlagState.On)
        elif GetTalkListEntryResult() == 25:
            """State 151"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 152"""
            GiveSpEffectToPlayer(160024)
            SetEventFlag(1000624, FlagState.On)
        elif GetTalkListEntryResult() == 26:
            """State 153"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 154"""
            GiveSpEffectToPlayer(160025)
            SetEventFlag(1000625, FlagState.On)
        elif GetTalkListEntryResult() == 27:
            """State 155"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 156"""
            GiveSpEffectToPlayer(160026)
            SetEventFlag(1000626, FlagState.On)
        elif GetTalkListEntryResult() == 28:
            """State 157"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 158"""
            GiveSpEffectToPlayer(160027)
            SetEventFlag(1000627, FlagState.On)
        elif GetTalkListEntryResult() == 29:
            """State 159"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 160"""
            GiveSpEffectToPlayer(160028)
            SetEventFlag(1000628, FlagState.On)
        elif GetTalkListEntryResult() == 30:
            """State 161"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 162"""
            GiveSpEffectToPlayer(160029)
            SetEventFlag(1000629, FlagState.On)
        elif GetTalkListEntryResult() == 31:
            """State 163"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 164"""
            GiveSpEffectToPlayer(160030)
            SetEventFlag(1000630, FlagState.On)
        elif GetTalkListEntryResult() == 32:
            """State 165"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 166"""
            GiveSpEffectToPlayer(160031)
            SetEventFlag(1000631, FlagState.On)
        elif GetTalkListEntryResult() == 33:
            """State 167"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 168"""
            GiveSpEffectToPlayer(160032)
            SetEventFlag(1000632, FlagState.On)
        elif GetTalkListEntryResult() == 34:
            """State 169"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 170"""
            GiveSpEffectToPlayer(160033)
            SetEventFlag(1000633, FlagState.On)
        elif GetTalkListEntryResult() == 35:
            """State 171"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 172"""
            GiveSpEffectToPlayer(160034)
            SetEventFlag(1000634, FlagState.On)
        elif GetTalkListEntryResult() == 36:
            """State 173"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 174"""
            GiveSpEffectToPlayer(160035)
            SetEventFlag(1000635, FlagState.On)
        elif GetTalkListEntryResult() == 37:
            """State 175"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 176"""
            GiveSpEffectToPlayer(160036)
            SetEventFlag(1000636, FlagState.On)
        elif GetTalkListEntryResult() == 38:
            """State 177"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 178"""
            GiveSpEffectToPlayer(160037)
            SetEventFlag(1000637, FlagState.On)
        elif GetTalkListEntryResult() == 39:
            """State 179"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 180"""
            GiveSpEffectToPlayer(160038)
            SetEventFlag(1000638, FlagState.On)
        elif GetTalkListEntryResult() == 40:
            """State 181"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 182"""
            GiveSpEffectToPlayer(160039)
            SetEventFlag(1000639, FlagState.On)
        elif GetTalkListEntryResult() == 41:
            """State 183"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 184"""
            GiveSpEffectToPlayer(160040)
            SetEventFlag(1000640, FlagState.On)
        elif GetTalkListEntryResult() == 42:
            """State 185"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 186"""
            GiveSpEffectToPlayer(160041)
            SetEventFlag(1000641, FlagState.On)
        elif GetTalkListEntryResult() == 43:
            """State 187"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 188"""
            GiveSpEffectToPlayer(160042)
            SetEventFlag(1000642, FlagState.On)
        elif GetTalkListEntryResult() == 44:
            """State 189"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 190"""
            GiveSpEffectToPlayer(160043)
            SetEventFlag(1000643, FlagState.On)
        elif GetTalkListEntryResult() == 45:
            """State 191"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 192"""
            GiveSpEffectToPlayer(160044)
            SetEventFlag(1000644, FlagState.On)
        elif GetTalkListEntryResult() == 46:
            """State 193"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 194"""
            GiveSpEffectToPlayer(160045)
            SetEventFlag(1000645, FlagState.On)
        elif GetTalkListEntryResult() == 47:
            """State 195"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 196"""
            GiveSpEffectToPlayer(160046)
            SetEventFlag(1000646, FlagState.On)
        elif GetTalkListEntryResult() == 48:
            """State 197"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 198"""
            GiveSpEffectToPlayer(160047)
            SetEventFlag(1000647, FlagState.On)
        elif GetTalkListEntryResult() == 49:
            """State 199"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 200"""
            GiveSpEffectToPlayer(160048)
            SetEventFlag(1000648, FlagState.On)
        elif GetTalkListEntryResult() == 50:
            """State 201"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 202"""
            GiveSpEffectToPlayer(160049)
            SetEventFlag(1000649, FlagState.On)
        elif GetTalkListEntryResult() == 51:
            """State 203"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 204"""
            GiveSpEffectToPlayer(160050)
            SetEventFlag(1000650, FlagState.On)
        elif GetTalkListEntryResult() == 52:
            """State 205"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 206"""
            GiveSpEffectToPlayer(160051)
            SetEventFlag(1000651, FlagState.On)
        elif GetTalkListEntryResult() == 53:
            """State 207"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 208"""
            GiveSpEffectToPlayer(160052)
            SetEventFlag(1000652, FlagState.On)
        elif GetTalkListEntryResult() == 54:
            """State 209"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 210"""
            GiveSpEffectToPlayer(160053)
            SetEventFlag(1000653, FlagState.On)
        elif GetTalkListEntryResult() == 55:
            """State 211"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 212"""
            GiveSpEffectToPlayer(160054)
            SetEventFlag(1000654, FlagState.On)
        elif GetTalkListEntryResult() == 56:
            """State 213"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 214"""
            GiveSpEffectToPlayer(160055)
            SetEventFlag(1000655, FlagState.On)
        elif GetTalkListEntryResult() == 57:
            """State 215"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 216"""
            GiveSpEffectToPlayer(160056)
            SetEventFlag(1000656, FlagState.On)
        elif GetTalkListEntryResult() == 58:
            """State 217"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 218"""
            GiveSpEffectToPlayer(160057)
            SetEventFlag(1000657, FlagState.On)
        elif GetTalkListEntryResult() == 59:
            """State 219"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 220"""
            GiveSpEffectToPlayer(160058)
            SetEventFlag(1000658, FlagState.On)
        elif GetTalkListEntryResult() == 60:
            """State 221"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 222"""
            GiveSpEffectToPlayer(160059)
            SetEventFlag(1000659, FlagState.On)
        elif GetTalkListEntryResult() == 61:
            """State 223"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 224"""
            GiveSpEffectToPlayer(160060)
            SetEventFlag(1000660, FlagState.On)
        elif GetTalkListEntryResult() == 62:
            """State 225"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 226"""
            GiveSpEffectToPlayer(160061)
            SetEventFlag(1000661, FlagState.On)
        elif GetTalkListEntryResult() == 63:
            """State 227"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 228"""
            GiveSpEffectToPlayer(160062)
            SetEventFlag(1000662, FlagState.On)
        elif GetTalkListEntryResult() == 64:
            """State 229"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 230"""
            GiveSpEffectToPlayer(160063)
            SetEventFlag(1000663, FlagState.On)
        elif GetTalkListEntryResult() == 65:
            """State 231"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 232"""
            GiveSpEffectToPlayer(160064)
            SetEventFlag(1000664, FlagState.On)
        elif GetTalkListEntryResult() == 66:
            """State 233"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 234"""
            GiveSpEffectToPlayer(160065)
            SetEventFlag(1000665, FlagState.On)
        elif GetTalkListEntryResult() == 67:
            """State 235"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 236"""
            GiveSpEffectToPlayer(160066)
            SetEventFlag(1000666, FlagState.On)
        elif GetTalkListEntryResult() == 68:
            """State 237"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 238"""
            GiveSpEffectToPlayer(160067)
            SetEventFlag(1000667, FlagState.On)
        elif GetTalkListEntryResult() == 69:
            """State 239"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 240"""
            GiveSpEffectToPlayer(160068)
            SetEventFlag(1000668, FlagState.On)
        elif GetTalkListEntryResult() == 70:
            """State 241"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 242"""
            GiveSpEffectToPlayer(160069)
            SetEventFlag(1000669, FlagState.On)
        elif GetTalkListEntryResult() == 71:
            """State 243"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 244"""
            GiveSpEffectToPlayer(160070)
            SetEventFlag(1000670, FlagState.On)
        elif GetTalkListEntryResult() == 72:
            """State 245"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 246"""
            GiveSpEffectToPlayer(160071)
            SetEventFlag(1000671, FlagState.On)
        elif GetTalkListEntryResult() == 73:
            """State 247"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 248"""
            GiveSpEffectToPlayer(160072)
            SetEventFlag(1000672, FlagState.On)
        elif GetTalkListEntryResult() == 74:
            """State 249"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 250"""
            GiveSpEffectToPlayer(160073)
            SetEventFlag(1000673, FlagState.On)
        elif GetTalkListEntryResult() == 75:
            """State 251"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 252"""
            GiveSpEffectToPlayer(160074)
            SetEventFlag(1000674, FlagState.On)
        elif GetTalkListEntryResult() == 76:
            """State 253"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 254"""
            GiveSpEffectToPlayer(160075)
            SetEventFlag(1000675, FlagState.On)
        elif GetTalkListEntryResult() == 77:
            """State 255"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 256"""
            GiveSpEffectToPlayer(160076)
            SetEventFlag(1000676, FlagState.On)
        elif GetTalkListEntryResult() == 78:
            """State 257"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 258"""
            GiveSpEffectToPlayer(160077)
            SetEventFlag(1000677, FlagState.On)
        elif GetTalkListEntryResult() == 79:
            """State 259"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 260"""
            GiveSpEffectToPlayer(160078)
            SetEventFlag(1000678, FlagState.On)
        elif GetTalkListEntryResult() == 80:
            """State 261"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 262"""
            GiveSpEffectToPlayer(160079)
            SetEventFlag(1000679, FlagState.On)
        elif GetTalkListEntryResult() == 81:
            """State 263"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 264"""
            GiveSpEffectToPlayer(160080)
            SetEventFlag(1000680, FlagState.On)
        elif GetTalkListEntryResult() == 82:
            """State 265"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 266"""
            GiveSpEffectToPlayer(160081)
            SetEventFlag(1000681, FlagState.On)
        elif GetTalkListEntryResult() == 83:
            """State 267"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 268"""
            GiveSpEffectToPlayer(160082)
            SetEventFlag(1000682, FlagState.On)
        elif GetTalkListEntryResult() == 84:
            """State 269"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 270"""
            GiveSpEffectToPlayer(160083)
            SetEventFlag(1000683, FlagState.On)
        elif GetTalkListEntryResult() == 85:
            """State 271"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 272"""
            GiveSpEffectToPlayer(160084)
            SetEventFlag(1000684, FlagState.On)
        elif GetTalkListEntryResult() == 86:
            """State 273"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 274"""
            GiveSpEffectToPlayer(160085)
            SetEventFlag(1000685, FlagState.On)
        elif GetTalkListEntryResult() == 87:
            """State 275"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 276"""
            GiveSpEffectToPlayer(160086)
            SetEventFlag(1000686, FlagState.On)
        elif GetTalkListEntryResult() == 88:
            """State 277"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 278"""
            GiveSpEffectToPlayer(160087)
            SetEventFlag(1000687, FlagState.On)
        elif GetTalkListEntryResult() == 89:
            """State 279"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 280"""
            GiveSpEffectToPlayer(160088)
            SetEventFlag(1000688, FlagState.On)
        elif GetTalkListEntryResult() == 90:
            """State 281"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 282"""
            GiveSpEffectToPlayer(160089)
            SetEventFlag(1000689, FlagState.On)
        elif GetTalkListEntryResult() == 91:
            """State 283"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 284"""
            GiveSpEffectToPlayer(160090)
            SetEventFlag(1000690, FlagState.On)
        elif GetTalkListEntryResult() == 92:
            """State 285"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 286"""
            GiveSpEffectToPlayer(160091)
            SetEventFlag(1000691, FlagState.On)
        elif GetTalkListEntryResult() == 93:
            """State 287"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 288"""
            GiveSpEffectToPlayer(160092)
            SetEventFlag(1000692, FlagState.On)
        elif GetTalkListEntryResult() == 94:
            """State 289"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 290"""
            GiveSpEffectToPlayer(160093)
            SetEventFlag(1000693, FlagState.On)
        elif GetTalkListEntryResult() == 95:
            """State 291"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 292"""
            GiveSpEffectToPlayer(160094)
            SetEventFlag(1000694, FlagState.On)
        elif GetTalkListEntryResult() == 96:
            """State 293"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 294"""
            GiveSpEffectToPlayer(160095)
            SetEventFlag(1000695, FlagState.On)
        elif GetTalkListEntryResult() == 97:
            """State 295"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 296"""
            GiveSpEffectToPlayer(160096)
            SetEventFlag(1000696, FlagState.On)
        elif GetTalkListEntryResult() == 98:
            """State 297"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 298"""
            GiveSpEffectToPlayer(160097)
            SetEventFlag(1000697, FlagState.On)
        elif GetTalkListEntryResult() == 99:
            """State 299"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 300"""
            GiveSpEffectToPlayer(160098)
            SetEventFlag(1000698, FlagState.On)
        elif GetTalkListEntryResult() == 100:
            """State 301"""
            GiveSpEffectToPlayer(159999)
            assert GetCurrentStateElapsedTime() > 1
            """State 302"""
            GiveSpEffectToPlayer(160099)
            SetEventFlag(1000699, FlagState.On)
        else:
            """State 303"""
            return 0



def t000001_x99():
    """State 0"""
    while True:
        """State 1"""
        ClearTalkListData()
        if not GetEventFlag(1000710):
            SetEventFlag(1000701, FlagState.Off)
            SetEventFlag(1000702, FlagState.Off)
            SetEventFlag(1000703, FlagState.Off)
            SetEventFlag(1000710, FlagState.On)
        else:
            pass
        AddTalkListData(1, 89000052, 6001)
        AddTalkListData(2, 89000053, 6001)
        AddTalkListData(3, 89000057, 6001)
        OpenBonfireSubmenu(0)
        assert not (CheckSpecificPersonMenuIsOpen(21, 0) == 1 and not CheckSpecificPersonGenericDialogIsOpen(0))
        """State 2"""
        if GetTalkListEntryResult() == 1:
            """State 3"""
            if GetEventFlag(1000701):
                """State 4"""
                SetEventFlag(1000701, FlagState.Off)
                assert t000001_x4(action1=89000054)
            else:
                """State 5"""
                SetEventFlag(1000701, FlagState.On)
                assert t000001_x4(action1=89000055)
            return 0
        elif GetTalkListEntryResult() == 2:
            """State 7"""
            if GetEventFlag(1000702):
                """State 8"""
                SetEventFlag(1000702, FlagState.Off)
                assert t000001_x4(action1=89000054)
            else:
                """State 9"""
                SetEventFlag(1000702, FlagState.On)
                assert t000001_x4(action1=89000055)
            return 0
        elif GetTalkListEntryResult() == 3:
            """State 11"""
            if GetEventFlag(1000703):
                """State 12"""
                SetEventFlag(1000703, FlagState.Off)
                assert t000001_x4(action1=89000054)
            else:
                """State 13"""
                SetEventFlag(1000703, FlagState.On)
                assert t000001_x4(action1=89000055)
            return 0
        else:
            """State 15"""
            return 0