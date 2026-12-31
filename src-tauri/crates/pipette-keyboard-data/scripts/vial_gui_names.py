# SPDX-License-Identifier: GPL-2.0-or-later
"""Records which of Pipette's keycode names vial-gui reads back as the same
number, by running vial-gui's own `Keycode.deserialize` on them.

Run by scripts/port-goldens/pipette-keyboard-data-vial-gui.ts, which writes
the names. Usage: vial_gui_names.py <names.json> <vial-gui python dir> <crate>
"""

import ast
import json
import operator
import sys
import types

sys.dont_write_bytecode = True


def simple_eval(text, names, functions, operators):
    """What vial-gui takes from `simpleeval`: names, calls and int operators."""
    tree = ast.parse(text.strip(), mode="eval")
    allowed = (ast.Expression, ast.Call, ast.Name, ast.Constant, ast.BinOp, ast.BitOr, ast.BitAnd,
               ast.BitXor, ast.Add, ast.Sub, ast.Mult, ast.Load)
    for node in ast.walk(tree):
        if not isinstance(node, allowed):
            raise ValueError(text)
    return eval(compile(tree, "keycode", "eval"), {"__builtins__": {}}, {**names, **functions})


simpleeval = types.ModuleType("simpleeval")
simpleeval.DEFAULT_OPERATORS = {ast.Add: operator.add}
simpleeval.simple_eval = simple_eval
sys.modules["simpleeval"] = simpleeval

names_path, vial_gui, crate = sys.argv[1:]
sys.path.insert(0, vial_gui)

import keycodes.keycodes as keycodes  # noqa: E402
from keycodes.keycodes import Keycode  # noqa: E402

STATIC = dict(Keycode.qmk_id_to_keycode)


def connect(context):
    """A keyboard of vial-gui with what `context` says, in a fresh session."""
    Keycode.qmk_id_to_keycode.clear()
    Keycode.qmk_id_to_keycode.update(STATIC)
    Keycode.protocol = context["vialProtocol"]
    keycodes.recreate_keyboard_keycodes(types.SimpleNamespace(
        layers=context["layers"], macro_count=context["macroCount"],
        tap_dance_count=context["tapDanceCount"], custom_keycodes=context["customKeycodes"],
        midi=context["midi"], supported_features=set(context["supportedFeatures"]),
        vial_protocol=context["vialProtocol"]))


def read(name):
    try:
        return Keycode.deserialize(name)
    except Exception:
        return None


def ranges(codes):
    out = []
    for code in sorted(codes):
        if out and code == out[-1][1] + 1:
            out[-1][1] = code
        else:
            out.append([code, code])
    return out


with open(names_path, encoding="utf-8") as file:
    recorded = json.load(file)

unknown = {5: set(), 6: set()}
contexts = []
for entry in recorded:
    context = entry["context"]
    connect(context)
    misread = {code for code, name in entry["names"] if read(name) != code}
    unknown[context["vialProtocol"]] |= misread
    contexts.append({"context": context, "misread": ranges(misread)})

with open(f"{crate}/tests/fixtures/vial-gui.json", "w", encoding="utf-8") as file:
    json.dump(contexts, file, separators=(",", ":"))
    file.write("\n")

lines = [
    "// SPDX-License-Identifier: GPL-2.0-or-later",
    "// The keycodes whose names vial-gui does not read back as the same number,",
    "// as ranges with both ends. Recorded by scripts/vial_gui_names.py; included",
    "// by src/vial_gui_names.rs.",
    "",
]
for protocol in (5, 6):
    lines.append(f"const UNKNOWN_V{protocol}: &[(u32, u32)] = &[")
    lines += [f"    ({low:#x}, {high:#x})," for low, high in ranges(unknown[protocol])]
    lines.append("];")
    print(f"protocol {protocol}: {len(unknown[protocol])} codes", file=sys.stderr)
with open(f"{crate}/data/vial_gui_names.rs", "w", encoding="utf-8") as file:
    file.write("\n".join(lines) + "\n")
