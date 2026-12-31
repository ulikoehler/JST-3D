import argparse
import importlib.util
import json
import sys
from pathlib import Path

import cadquery as cq


def solids_of(shape):
    if hasattr(shape, "Solids"):
        solids = shape.Solids()
        if solids:
            return solids
    return [shape]


def load_step(path):
    imported = cq.importers.importStep(str(path))
    result = []
    for obj in imported.objects:
        result.extend(solids_of(obj))
    return result


def metrics(shape):
    box = shape.BoundingBox()
    center = shape.Center()
    return {
        "volume": shape.Volume(),
        "area": shape.Area(),
        "center": [center.x, center.y, center.z],
        "bbox": [box.xmin, box.ymin, box.zmin, box.xmax, box.ymax, box.zmax],
    }


def sort_key(shape):
    center = shape.Center()
    return (round(center.x, 9), round(center.y, 9), round(center.z, 9), round(shape.Volume(), 9))


def import_generated(path):
    spec = importlib.util.spec_from_file_location("generated_connector_model", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot import {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def compare_metrics(generated, reference):
    keys = ("volume", "area", "center", "bbox")
    max_diff = 0.0
    differences = []
    for key in keys:
        a = generated[key]
        b = reference[key]
        if isinstance(a, list):
            worst = max(abs(x - y) for x, y in zip(a, b))
        else:
            worst = abs(a - b)
        max_diff = max(max_diff, worst)
        if worst:
            differences.append({"key": key, "max_abs_diff": worst})
    return max_diff, differences


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--module", required=True, type=Path)
    parser.add_argument("--reference", required=True, type=Path)
    parser.add_argument("--tolerance", type=float, default=1e-8)
    args = parser.parse_args()

    try:
        module = import_generated(args.module)
        generated_shape = module.result
        generated = sorted((metrics(shape) for shape in solids_of(generated_shape)), key=lambda item: (
            round(item["center"][0], 9), round(item["center"][1], 9), round(item["center"][2], 9), round(item["volume"], 9)
        ))
        reference = sorted((metrics(shape) for shape in load_step(args.reference)), key=lambda item: (
            round(item["center"][0], 9), round(item["center"][1], 9), round(item["center"][2], 9), round(item["volume"], 9)
        ))
        solid_count_matches = len(generated) == len(reference)
        max_diff = 0.0
        solids = []
        for index, (gen, ref) in enumerate(zip(generated, reference)):
            diff, differences = compare_metrics(gen, ref)
            max_diff = max(max_diff, diff)
            solids.append({"index": index, "max_abs_diff": diff, "differences": differences})
        ok = solid_count_matches and max_diff <= args.tolerance
        report = {
            "ok": ok,
            "module": str(args.module),
            "reference": str(args.reference),
            "generated_solids": len(generated),
            "reference_solids": len(reference),
            "solid_count_matches": solid_count_matches,
            "max_abs_diff": max_diff,
            "tolerance": args.tolerance,
            "solids": solids,
        }
        print(json.dumps(report, sort_keys=True))
        return 0 if ok else 1
    except Exception as exc:
        print(json.dumps({"ok": False, "error": str(exc), "module": str(args.module), "reference": str(args.reference)}, sort_keys=True))
        return 2


if __name__ == "__main__":
    sys.exit(main())
