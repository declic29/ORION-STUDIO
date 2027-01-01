#!/usr/bin/env python3
"""As `orion.py`, for the plug-ins that come from the repository they all share now
(https://github.com/hamelatoire-plugins/open-plugins, GPL-3.0-or-later): Orion-Studio's logo before a title without "Open",
and no update check. Their sound, their ids and their authors stay.

    orion_family.py <its clone> <new folder for the changed sources>
    cargo build --release --lib -p ir_loader -p convolution_reverb
"""
import pathlib
import re
import shutil
import sys

from orion import BRAND, HERE

PLUGINS = {"open-ir-loader": "IR Loader", "open-convolution-reverb": "Convolution Reverb"}


def once(pattern, new, text):
    text, n = re.subn(pattern, lambda _: new, text, flags=re.M)
    assert n == 1, (pattern, n)
    return text


def change(folder, name):
    lib = once(rf'const NAME: &\'static str = "Open {name}";', f'const NAME: &\'static str = "{name}";', (folder / "src/lib.rs").read_text())
    lib = once(r"^mod editor;", "mod editor;\nmod orion;", lib)
    (folder / "src/lib.rs").write_text(lib)
    editor = (folder / "src/editor.rs").read_text()
    title = f'title(ui, &THEME, "OPEN {name.upper()}");'
    editor = once(re.escape(title), f'crate::orion::logo(ui);\n                    title(ui, &THEME, "{name.upper()}");', editor)
    # The menu that looks for newer releases, and what it is made of.
    editor = once(r"^use update_notice::.*;\n", "", editor)
    editor = once(r"^/// What the update notice needs[^\n]*\nconst PRODUCT: [^\n]*\n", "", editor)
    editor = once(r"^ */// The opt-in update [^\n]*\n *updates: [^\n]*\n", "", editor)
    editor = once(r", updates: (?:Mutex::new\(Updates::new\(PRODUCT\)\)|Updates::new\(PRODUCT\))", "", editor)
    editor = once(r"^ *// Only does anything if the (?:player|user) has turned the update check on[^\n]*\n(?: *if let Ok\(mut updates\) = self\.updates\.lock\(\) \{\n *updates\.start\(\);\n *\}\n| *self\.updates\.start\(\);\n)", "", editor)
    editor = once(r"^(?: *if let Ok\(mut updates\) = self\.updates\.lock\(\) \{\n *updates\.menu\(ui\);\n *\}\n| *self\.updates\.menu\(ui\);\n)", "", editor)
    if editor.count("Mutex") == 1:
        editor = editor.replace("use std::sync::{Arc, Mutex};", "use std::sync::Arc;")
    (folder / "src/editor.rs").write_text(editor)
    (folder / "src/orion.rs").write_text(BRAND)
    shutil.copy(HERE / "orion-logo.rgba", folder / "src/orion-logo.rgba")
    cargo = (folder / "Cargo.toml").read_text()
    cargo = once(r"^(?:#[^\n]*update notice[^\n]*\n)?update_notice = [^\n]*\n", "", cargo)
    cargo = once(r'^\[\[bin\]\]\nname = [^\n]*\npath = [^\n]*\n', "", cargo)
    cargo = cargo.replace('"assert_process_allocs", "standalone", "unsafe_standalone_dpi_fix"', '"assert_process_allocs"')
    (folder / "Cargo.toml").write_text(cargo)
    (folder / "src/main.rs").unlink()
    print(name)


if __name__ == "__main__":
    clone, made = map(pathlib.Path, sys.argv[1:3])
    made.mkdir(parents=True)
    shutil.copytree(clone / "crates", made / "crates")
    for one in ("COPYING", "Cargo.lock"):
        shutil.copy(clone / one, made / one)
    workspace = (clone / "Cargo.toml").read_text()
    workspace = once(r"^members = \[.*\]", 'members = ["plugins/*", "crates/*"]', workspace)
    workspace = workspace.replace('features = ["assert_process_allocs", "standalone"]', 'features = ["assert_process_allocs"]')
    (made / "Cargo.toml").write_text(workspace)
    for folder, name in PLUGINS.items():
        shutil.copytree(clone / "plugins" / folder, made / "plugins" / folder)
        change(made / "plugins" / folder, name)
