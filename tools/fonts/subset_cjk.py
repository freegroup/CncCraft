"""Cut Noto Sans SC down to the characters the interface needs, for assets/fonts/.

The full font is ~8 MB; the program ships the GB2312 characters (the 6763 common
simplified Hanzi and their punctuation) plus every character of locales/zh-CN.json.

    python3 -m venv /tmp/ft && /tmp/ft/bin/pip install fonttools
    /tmp/ft/bin/python tools/fonts/subset_cjk.py NotoSansSC-Regular.otf

Source: https://github.com/notofonts/noto-cjk (Sans/SubsetOTF/SC), SIL Open Font License 1.1.
"""

import json
import pathlib
import sys

from fontTools import subset

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/fonts/NotoSansSC-Subset.otf"


def gb2312() -> set[str]:
    chars = set()
    for hi in range(0xA1, 0xF8):
        for lo in range(0xA1, 0xFF):
            try:
                chars.add(bytes([hi, lo]).decode("gb2312"))
            except UnicodeDecodeError:
                pass
    return chars


def main(source: str) -> None:
    chars = gb2312()
    chars |= {chr(c) for c in range(0x3000, 0x3040)}  # CJK punctuation
    chars |= {chr(c) for c in range(0xFF00, 0xFFF0)}  # full-width forms
    zh = ROOT / "locales/zh-CN.json"
    if zh.exists():
        for text in json.loads(zh.read_text(encoding="utf-8")).values():
            if isinstance(text, str):  # not `_version`
                chars |= set(text)
    chars = {c for c in chars if ord(c) > 0x7F}  # Latin comes from the interface's own font
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    font = subset.load_font(source, options)
    subsetter = subset.Subsetter(options)
    subsetter.populate(text="".join(sorted(chars)))
    subsetter.subset(font)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    subset.save_font(font, str(OUT), options)
    print(f"{OUT}: {len(chars)} characters, {OUT.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main(sys.argv[1])
