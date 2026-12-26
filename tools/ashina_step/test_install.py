"""Exercise the packaged installer in temporary game directories, never live files."""
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from zipfile import ZipFile

game, base = (Path(arg).resolve() for arg in sys.argv[1:3])
script = Path("action/script/c0000_transition.hks")
files = [Path("chr/" + file) for file in (
    "c0000_a000_hi.anibnd.dcx", "c0000.anibnd.dcx", "c0000.behbnd.dcx")] + [script]


def snapshot(folder):
    return {file.relative_to(folder): file.read_bytes() for file in folder.rglob("*") if file.is_file()}


with tempfile.TemporaryDirectory() as d:
    root = Path(d)
    (root / "sekiro.exe").touch()
    shutil.copy2(game / "oo2core_6_win64.dll", root)
    for lang in ("zh", "en"):
        for suffix in ("", "ashina-step_"):
            with ZipFile(f"SpiritJutsu_{suffix}{lang}.zip") as archive:
                assert archive.testzip() is None
                assert not any(name.replace("\\", "/").startswith(("mods/chr/", "mods/action/")) or "keybinds" in name
                               for name in archive.namelist())
                assert archive.read("AshinaStep.exe") == Path("dist", lang, "AshinaStep.exe").read_bytes()
                if suffix:
                    assert len(archive.namelist()) == 2
                    archive.extract("AshinaStep.exe", root)
                else:
                    assert {item.filename for item in archive.infolist() if not item.is_dir()} == {
                        "mods/param/gameparam/gameparam.parambnd.dcx", "AshinaStep.exe", "README.txt", "auto_alt_tab.ps1", "battle_instinct.cfg",
                        "dinput8.dll", "dinput8_modengine.dll", "modengine.ini", "version.dll",
                    }
                    assert archive.read("mods/param/gameparam/gameparam.parambnd.dcx") == Path("third_party/gameparam/gameparam.parambnd.dcx").read_bytes()
                    assert archive.read("dinput8.dll") == Path("dist", lang, "dinput8.dll").read_bytes()

    def run(mode="--apply", success=True):
        result = subprocess.run([root / "AshinaStep.exe", mode, root], capture_output=True)
        assert (result.returncode == 0) == success, (result.stdout, result.stderr)
        return result.stdout

    empty = root / "mods"
    run("--check")
    assert not empty.exists()
    run()
    clean = snapshot(empty)
    expected = snapshot(Path("third_party/ashina_step"))
    step = b'                FireEvent("W_GroundStepAttack")'
    nl = b"\r\n" if b"\r\n" in expected[script] else b"\n"
    route = nl.join([
        b'                -- BI left sidestep attack',
        b'                if current_hkb_state == HKB_STATE_GROUND_STEP and hkbGetVariable("Selector_GroundJumpType") == 6 then',
        b'                    _BI_FireLeftAttack()',
        b'                elseif current_hkb_state == HKB_STATE_GROUND_STEP and hkbGetVariable("Selector_GroundJumpType") == 7 then',
        b'                    SetVariable("Selector_DeflectedDir", SELECTOR_DEFLECTED_DIR_R)',
        b'                    FireEvent("W_EasyDeflectedAtk")',
        b'                else',
        b'    ' + step,
        b'                end',
    ])
    assert expected[script].count(step) == 2
    expected[script] = expected[script].replace(step, route)
    helper = Path(__file__).with_name("left_attack.hks").read_bytes().replace(b"\r\n", b"\n").replace(b"\n", nl)
    validate = b"function Validate(current_hkb_state)"
    pick = b"        local nextBehavior = f2_local0()"
    press = b"[BEH_A_GROUND_ATTACK] = function (current_hkb_state)" + nl + b"    if (env(1106, ACTION_ARM_ATTACK) == TRUE or "
    expected[script] = (expected[script].replace(validate, helper + nl + validate)
        .replace(pick, pick + nl + b"        nextBehavior = _BI_LeftAttackDecision(current_hkb_state, nextBehavior)")
        .replace(press, press + b"_BI_LeftAttackPending and _BI_LeftAttackWindow(current_hkb_state) or "))
    assert clean == expected
    assert b"Pending: 0" in run()
    print("Clean install and repeat passed")

    custom = root / "custom"
    (root / "modengine.ini").write_text('modOverrideDirectory="\\custom"\n')
    for rel in files:
        if (base / rel).exists():
            (custom / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(base / rel, custom / rel)
    (custom / "untouched.dat").write_bytes(b"game data")
    (custom / script).write_bytes(b"-- unknown script\n")
    before = snapshot(root)
    run(success=False)
    assert snapshot(root) == before
    print("Conflicting script stopped without writes")

    original = (base / script).read_bytes()
    (custom / script).write_bytes(original)
    before = snapshot(root)
    run("--check")
    assert snapshot(root) == before
    run()
    backups = list((root / "BI-step-backup").glob("*/action/script/c0000_transition.hks"))
    assert len(backups) == 1 and backups[0].read_bytes() == original
    assert (custom / "untouched.dat").read_bytes() == b"game data"
    assert snapshot(empty) == clean
    before = snapshot(root)
    assert b"Pending: 0" in run()
    assert snapshot(root) == before
    print("Modded folder, backup and repeat passed")
