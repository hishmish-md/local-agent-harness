"""Exact pixel comparison for directories of CDP screenshot PNGs (requires Pillow)."""

import argparse
import json
from pathlib import Path
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory

from PIL import Image, ImageChops, ImageDraw


PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PNG_ERRORS = (OSError, SyntaxError, ValueError, EOFError, struct.error,
              Image.DecompressionBombError)


def load_png(path):
    if not path.is_file():
        raise ValueError("not a regular file")
    with path.open("rb") as stream:
        header = stream.read(29)
        if (len(header) != 29 or header[:8] != PNG_SIGNATURE
                or header[8:16] != b"\x00\x00\x00\x0dIHDR"):
            raise ValueError("not a PNG with a valid IHDR header")
        if header[24] == 16:
            raise ValueError("16-bit PNG is unsupported; RGBA conversion would lose precision")
        stream.seek(0)
        with Image.open(stream, formats=("PNG",)) as image:
            if image.get_format_mimetype() == "image/apng":
                raise ValueError("animated PNG is not a screenshot")
            image.verify()
        stream.seek(0)
        with Image.open(stream, formats=("PNG",)) as image:
            # Expand palettes, grayscale and transparency without compositing,
            # resizing, or applying color-profile/gamma transforms.
            return image.convert("RGBA")


def png_cases(directory):
    return {path.name: path for path in directory.iterdir()
            if path.suffix.lower() == ".png"}


def change_mask(before, after):
    red, green, blue, alpha = ImageChops.difference(before, after).split()
    return ImageChops.lighter(ImageChops.lighter(red, green),
                              ImageChops.lighter(blue, alpha))


def compare(before_dir, after_dir, diff_dir=None):
    report = {"schema_version": 1, "passed": False, "images": [], "errors": []}
    try:
        before_dir = before_dir.resolve(strict=True)
        after_dir = after_dir.resolve(strict=True)
        before_cases, after_cases = png_cases(before_dir), png_cases(after_dir)
        if diff_dir is not None:
            diff_dir = diff_dir.resolve()
            if any(diff_dir.is_relative_to(source) or source.is_relative_to(diff_dir)
                   for source in (before_dir, after_dir)):
                raise ValueError("diff directory must not overlap either input directory")
    except (OSError, RuntimeError, ValueError) as exc:
        report["errors"].append(str(exc))
        return report, 2

    names = sorted(before_cases.keys() | after_cases.keys())
    if not names:
        report["errors"].append("no PNG cases found")
    for name in names:
        case = {"name": name, "status": None, "before_size": None, "after_size": None,
                "changed_pixels": None, "diff_bounds": None, "diff_png": None}
        report["images"].append(case)
        if name not in before_cases or name not in after_cases:
            case["status"] = "missing_before" if name not in before_cases else "missing_after"
            continue
        decoded = []
        for side, cases in (("before", before_cases), ("after", after_cases)):
            try:
                image = load_png(cases[name])
                decoded.append(image)
                case[f"{side}_size"] = image.size
            except PNG_ERRORS as exc:
                case.update(status="invalid_png", error=f"{side}: {exc}")
                break
        else:
            before, after = decoded
            if before.size != after.size:
                case["status"] = "size_mismatch"
                continue
            mask = change_mask(before, after)
            bounds = mask.getbbox()
            case.update(status="pixel_mismatch" if bounds else "match",
                        changed_pixels=sum(mask.histogram()[1:]) if bounds else 0,
                        diff_bounds=bounds)
            if bounds and diff_dir is not None:
                try:
                    diff_dir.mkdir(parents=True, exist_ok=True)
                    visible = mask.point([0] + [255] * 255)
                    diff = Image.new("RGB", mask.size, "black")
                    diff.paste((255, 0, 255), (0, 0, *mask.size), visible)
                    # Exclusive creation also protects any user files already here.
                    with (diff_dir / name).open("xb") as stream:
                        diff.save(stream, format="PNG")
                    case["diff_png"] = name
                except (OSError, ValueError) as exc:
                    report["errors"].append(f"could not write diff for {name}: {exc}")
                    case["diff_write_failed"] = True

    report["passed"] = bool(names) and not report["errors"] and all(
        case["status"] == "match" for case in report["images"])
    if any(case.get("diff_write_failed") for case in report["images"]):
        return report, 2
    return report, 0 if report["passed"] else 1


def self_test():
    results = {}

    def check(condition, message):
        if not condition:
            raise AssertionError(message)

    with TemporaryDirectory(prefix="build23-pixel-") as temp:
        root = Path(temp)
        before, after, diffs = (root / name for name in ("before", "after", "diffs"))
        before.mkdir()
        after.mkdir()
        name = "fixture.png"
        reference = Image.new("RGB", (1920, 1080), "#222222")
        ImageDraw.Draw(reference).rectangle((0, 0, 239, 1079), fill="#303030")
        reference.save(before / name, compress_level=1)
        original = (before / name).read_bytes()

        def run(label, expected, *options, left=before, right=after):
            proc = subprocess.run([sys.executable, str(Path(__file__).resolve()),
                                   str(left), str(right), *map(str, options)],
                                  capture_output=True, text=True, encoding="utf-8")
            check(proc.returncode == expected, (label, proc.returncode, proc.stdout, proc.stderr))
            report = json.loads(proc.stdout)
            check(report["passed"] == (expected == 0), (label, report))
            results[label] = {"exit": proc.returncode}
            if len(report["images"]) == 1:
                case = report["images"][0]
                results[label].update({key: case[key] for key in
                                       ("status", "changed_pixels", "diff_bounds")})
            check((before / name).read_bytes() == original, "reference was modified")
            return report["images"]

        run("missing_directory", 2, right=root / "missing")
        check(run("missing_after", 1)[0]["status"] == "missing_after", "missing after")
        reference.convert("RGBA").save(after / name, compress_level=9)
        check(run("unchanged", 0)[0]["changed_pixels"] == 0, "unchanged count")

        for label, rectangle, count, bounds in (
            ("localized_3px_bar", (300, 200, 302, 239), 120, [300, 200, 303, 240]),
            ("changed_rail_region", (0, 480, 239, 485), 1440, [0, 480, 240, 486]),
        ):
            edited = reference.copy()
            ImageDraw.Draw(edited).rectangle(rectangle, fill="#323232")
            edited.save(after / name)
            candidate = (after / name).read_bytes()
            output = diffs / label
            case = run(label, 1, "--diff-dir", output)[0]
            check((after / name).read_bytes() == candidate, "candidate was modified")
            check(case["status"] == "pixel_mismatch" and case["changed_pixels"] == count
                  and case["diff_bounds"] == bounds and case["diff_png"] == name, case)
            check(count * 1000 < reference.width * reference.height, "regression is not tiny")
            with Image.open(output / name) as visible:
                check(visible.getbbox() == tuple(bounds)
                      and visible.getpixel((bounds[0], bounds[1])) == (255, 0, 255), label)

        run("output_overlap", 2, "--diff-dir", before / "diffs")
        output = diffs / "changed_rail_region"
        saved_diff = (output / name).read_bytes()
        run("existing_diff_not_overwritten", 2, "--diff-dir", output)
        check((output / name).read_bytes() == saved_diff, "existing diff was overwritten")

        alpha = reference.convert("RGBA")
        channel = alpha.getchannel("A")
        channel.putpixel((5, 7), 254)
        alpha.putalpha(channel)
        alpha.save(after / name)
        case = run("alpha_only", 1)[0]
        check(case["changed_pixels"] == 1 and case["diff_bounds"] == [5, 7, 6, 8], case)
        reference.crop((0, 0, 200, 200)).save(after / name)
        check(run("size_mismatch", 1)[0]["status"] == "size_mismatch", "wrong size")
        (after / name).write_bytes(b"not a PNG")
        check(run("invalid_png", 1)[0]["status"] == "invalid_png", "invalid PNG")
        Image.new("I;16", (1, 1), 256).save(after / name)
        case = run("reject_lossy_16bit_conversion", 1)[0]
        check(case["status"] == "invalid_png" and "16-bit" in case["error"], case)
        (after / name).rename(after / "other.png")
        cases = run("different_names", 1)
        check([case["status"] for case in cases] == ["missing_after", "missing_before"], cases)
        (after / "other.png").unlink()
        empty = root / "empty"
        empty.mkdir()
        check(not run("empty_directories", 1, left=empty), "empty directories must fail")
    print(json.dumps({"passed": True, "tests": results}, indent=2))
    return 0


def main():
    parser = argparse.ArgumentParser(
        description="Compare identically named PNGs in two directories (nonrecursive). "
                    "Any changed RGBA pixel fails. Prints a JSON verdict; bounds are "
                    "[left, top, right, bottom] with exclusive right/bottom edges.",
        epilog="Exit codes: 0 match, 1 comparison failed, 2 setup or diff-write error.")
    parser.add_argument("before", nargs="?", type=Path)
    parser.add_argument("after", nargs="?", type=Path)
    parser.add_argument("--diff-dir", type=Path,
                        help="write mismatch PNGs (magenta on black); never overwrite")
    parser.add_argument("--self-test", action="store_true", help="exercise the CLI with disposable PNGs")
    args = parser.parse_args()
    if args.self_test:
        if any(option is not None for option in (args.before, args.after, args.diff_dir)):
            parser.error("--self-test does not take directories")
        return self_test()
    if args.before is None or args.after is None:
        parser.error("before and after directories are required")
    report, status = compare(args.before, args.after, args.diff_dir)
    print(json.dumps(report, indent=2))
    return status


if __name__ == "__main__":
    sys.exit(main())
