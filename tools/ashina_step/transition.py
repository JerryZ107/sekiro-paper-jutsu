"""Generate the one player script that needs a step selector branch."""
from pathlib import Path
import argparse
import re


def patch(source, merge=False):
    # SekiroHKS gives env/act commands symbolic names. Resolve them here so
    # the vanilla compiled c0000_define.hks and c0000.hks remain usable.
    raw = (source / "c0000_transition.hks").read_bytes()
    text = raw.decode("utf-8-sig")
    if "_BI_" in text:
        raise ValueError("Already patched transition script")
    newline = "\r\n" if "\r\n" in text else "\n"
    text = text.replace("\r\n", "\n")
    if not merge:
        definitions = (source / "c0000_define.hks").read_text("utf-8-sig")
        ids = dict(re.findall(r"^(\w+) = (\d+)\b", definitions, re.M))
        text = re.sub(r"\b(env|act)\(([A-Za-z_]\w*)", lambda m: m[1] + "(" + ids[m[2]], text)
    helper = Path(__file__).with_name("ashina_step.hks").read_text("utf-8")
    validate = "end, [BEH_A_GROUND_STEP] = function (current_hkb_state)\n    if ("
    activate = "elseif next_behavior == BEH_A_GROUND_STEP then"
    call = "        else\n            _fireGroundStep(current_hkb_state)"
    if text.count(validate) != 1 or text.count(activate) != 1:
        raise ValueError("Unexpected ground step validator or activation table")
    condition = "_BI_CanSidestep(current_hkb_state) or "
    branch = "        elseif _BI_SidestepRequested() then\n            _BI_FireSidestep()\n"
    text = text.replace(validate, validate + condition)
    pos = text.index(call, text.index(activate))
    if pos > text.index("    elseif next_behavior == BEH_A_WALL_JUMP", text.index(activate)):
        raise ValueError("Unexpected ground step branch")
    text = text[:pos] + branch + text[pos:]
    if merge:
        # The base mod already has matching definitions. Preserve its own calls,
        # comments, formatting, BOM and line endings.
        bom = "\ufeff" if raw.startswith(b"\xef\xbb\xbf") else ""
        restored = text.replace(condition, "", 1).replace(branch, "", 1)
        if (bom + restored.replace("\n", newline)).encode("utf-8") != raw:
            raise ValueError("Original script did not round-trip")
        return bom + (helper + "\n" + text).replace("\n", newline)
    return helper + "\n" + "\n".join(line.rstrip() for line in text.splitlines()) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--merge", action="store_true", help="Preserve the existing mod's script verbatim")
    args = parser.parse_args()
    out = args.output / "action/script/c0000_transition.hks"
    out.parent.mkdir(parents=True, exist_ok=True)
    result = patch(args.source, args.merge)
    with out.open("x", encoding="utf-8", newline="\n") as f:
        f.write(result)
