"""Measure unscaled client-area pixels and corresponding logical regions."""
import argparse
import json
from pathlib import Path
from PIL import Image, ImageChops, ImageStat

def compare(original: Path, rust: Path, output: Path) -> dict:
    output.mkdir(parents=True, exist_ok=True)
    a_meta = json.loads((original / "geometry.json").read_text(encoding="utf-8"))
    b_meta = json.loads((rust / "geometry.json").read_text(encoding="utf-8"))
    if (a_meta["scenario"], a_meta["theme"], a_meta["rows"]) != (b_meta["scenario"], b_meta["theme"], b_meta["rows"]):
        raise ValueError(f"Different states: {a_meta} versus {b_meta}")
    a = Image.open(original / "window.png").convert("RGB")
    b = Image.open(rust / "window.png").convert("RGB")
    side = Image.new("RGB", (a.width + b.width, max(a.height, b.height)), "#e0e0e0")
    side.paste(a, (0, 0))
    side.paste(b, (a.width, 0))
    side.save(output / "side-by-side.png")
    result = {
        "scenario":a_meta["scenario"], "theme":a_meta["theme"], "python_pixels":a.size,
        "rust_pixels":b.size, "python_scale":a_meta["pixels_per_point"], "rust_scale":b_meta["pixels_per_point"],
        "region_deltas":{key:[round(y-x,2) for x,y in zip(a_meta["regions"][key], b_meta["regions"][key])]
            for key in a_meta["regions"].keys() & b_meta["regions"].keys()},
        "python_only_regions":sorted(a_meta["regions"].keys()-b_meta["regions"].keys()),
        "rust_only_regions":sorted(b_meta["regions"].keys()-a_meta["regions"].keys()),
        "visual_parity_confirmed":False,
    }
    if a.size == b.size and a_meta["pixels_per_point"] == b_meta["pixels_per_point"]:
        diff = ImageChops.difference(a,b)
        diff.save(output / "difference.png")
        changed = sum(pixel != (0,0,0) for pixel in diff.getdata())
        result["changed_pixel_percent"] = 100.0 * changed / (a.width*a.height)
        result["mean_absolute_channel_error"] = sum(ImageStat.Stat(diff).mean)/3
        result["difference_bbox"] = diff.getbbox()
    else:
        result["comparison_error"] = "Client area size or DPI differs; no resized pixel comparison"
    (output / "metrics.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")
    return result

if __name__ == "__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("original",type=Path)
    parser.add_argument("rust",type=Path)
    parser.add_argument("output",type=Path)
    args=parser.parse_args()
    print(json.dumps(compare(args.original,args.rust,args.output),ensure_ascii=False))
