"""Rebuild the desktop fallback for maintainers. Cargo consumes the checked-in OTF."""
import argparse
import hashlib
from io import BytesIO
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


SRC = Path(__file__).resolve().parents[2]
DESKTOP = SRC / "Board/Presentation/WorkflowBoard.Desktop.Rust"
OUTPUT = DESKTOP / "assets/BoardTC-Regular.otf"
ORIGINAL = "b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a"


def characters():
    # Big5 level 1, A440 to C67E. Also cover the phonetic alphabet, tones,
    # punctuation and all non-ASCII labels in the desktop views and core.
    points = {
        ord(bytes([first, last]).decode("big5"))
        for first in range(0xA4, 0xC7)
        for last in range(0x40, 0xFF)
        if last < 0x7F or (first < 0xC6 and last >= 0xA1)
    }
    if len(points) != 5401:
        raise ValueError("Unexpected Big5 mapping")
    points.update(range(0x3105, 0x312A))
    points.update(map(ord, "ˉˊˇˋ˙、。：「」『』（）！？；，．《》〈〉【】…—·〜"))
    for pattern in ["*/*/*.Rust/src/**/*.rs", "BuildingBlocks/*.Rust/src/**/*.rs"]:
        for file in SRC.glob(pattern):
            if file.relative_to(SRC).parts[0] not in ("Tests", "target"):
                # Some unit tests use supplementary-plane emoji, outside this font.
                points.update(ord(c) for c in file.read_text(encoding="utf-8") if 127 < ord(c) <= 0xFFFF)
    return points


def rename(font):
    family = "Board TC"
    postscript = "BoardTC-Regular"
    terms = OUTPUT.with_name("OFL.txt").read_text(encoding="utf-8")
    names = {1: family, 2: "Regular", 3: "1.000;BoardTC-Regular", 4: family + " Regular",
             5: "Version 1.000", 6: postscript, 13: terms}
    font["head"].fontRevision = 1.0
    for key, value in names.items():
        font["name"].setName(value, key, 3, 1, 0x409)
    cff = font["CFF "].cff
    cff.fontNames = [postscript]
    main = cff.topDictIndex[0]
    main.FamilyName = family
    main.FullName = names[4]
    main.CIDFontVersion = 1.0
    for index, subfont in enumerate(main.FDArray):
        subfont.FontName = f"{postscript}-{index}"


def build(path):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != ORIGINAL:
        raise ValueError("Expected Debian fonts-noto-cjk 1:20240730+repack1-1, Regular TTC")
    font = TTFont(BytesIO(data), fontNumber=3, recalcTimestamp=False)
    if font["name"].getDebugName(1) != "Noto Sans CJK TC":
        raise ValueError("Expected the Traditional Chinese face")
    points = characters()
    options = subset.Options()
    options.name_IDs = [0, 7, 8, 9, 10, 12, 13, 14]
    options.layout_features = []
    options.hinting = False
    options.recalc_timestamp = False
    options.drop_tables += ["BASE", "GDEF", "GPOS", "GSUB", "VORG", "vhea", "vmtx"]
    job = subset.Subsetter(options)
    job.populate(unicodes=points)
    job.subset(font)
    rename(font)
    output = BytesIO()
    font.save(output)
    result = TTFont(BytesIO(output.getvalue()))
    missing = points.difference(result.getBestCmap())
    if missing:
        raise ValueError(f"Missing characters: {sorted(missing)}")
    print(f"{len(points)} codepoints, {len(output.getvalue())} bytes")
    return output.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    asset = build(args.source)
    if args.check:
        if asset != OUTPUT.read_bytes():
            raise SystemExit("Font differs from committed asset")
    else:
        OUTPUT.parent.mkdir(exist_ok=True)
        OUTPUT.write_bytes(asset)
