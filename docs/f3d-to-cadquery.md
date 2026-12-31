# Fusion `.f3d` to CadQuery conversion workflow

This repository now has a local, Fusion-free conversion pipeline for the JST VH connector models. It uses two stages:

1. **Extraction:** the open-source, clean-room Rust tool [`cadmpeg`](https://github.com/cadmpeg/cadmpeg) reads each `.f3d` archive, writes the evaluated B-rep as STEP, and dumps the feature/parameter model as CADIR JSON.
2. **Repository conversion:** the Rust program in [`tools/f3d2cq`](../tools/f3d2cq) parses that CADIR JSON, recovers the connector parameters and feature modifiers, generates parametric CadQuery Python scripts, and validates them numerically against the reference STEP solids.

No Autodesk Fusion installation, Autodesk cloud account, or commercial converter is required. The `.f3d` parser is not reimplemented in this repository because cadmpeg already reads these files correctly.

## Software requirements

- Rust 1.89 or newer for building `f3d2cq`.
- cadmpeg. Version **0.7.10** was used for the verification documented here.
- Python 3.13 with CadQuery for generating and validating the reconstructed geometry. CadQuery 2.8.0 and cadquery-ocp 7.9.3.1.1 were used here.

Install the Python dependencies in a virtual environment:

```sh
python3.13 -m venv .venv-cadquery
.venv-cadquery/bin/pip install -r requirements-cadquery.txt
```

Build the repository converter:

```sh
cargo build --release --manifest-path tools/f3d2cq/Cargo.toml
```

Install cadmpeg using any method from its README. For a pinned x86-64 Linux installation, download and verify the release archive before unpacking it:

```sh
curl -fLO https://github.com/cadmpeg/cadmpeg/releases/download/v0.7.10/cadmpeg-x86_64-unknown-linux-gnu.tar.xz
echo 'f5f1718cb5b4e77521cd4ea2d096cb579ec5f6fb187b36c83ac9a8ed24e530f4  cadmpeg-x86_64-unknown-linux-gnu.tar.xz' | sha256sum -c -
tar -xJf cadmpeg-x86_64-unknown-linux-gnu.tar.xz
```

The extracted `cadmpeg` executable in that archive has SHA256 `6402eb7d5123e1b92fca68e13a74e7588d1317775a797548a931b01295109fbe`.

## One-command conversion

From the repository root:

```sh
tools/f3d2cq/target/release/f3d2cq \
  --cadmpeg /path/to/cadmpeg \
  --python .venv-cadquery/bin/python \
  all models/VH build/f3d2cq models/VH/CadQuery/generated \
  --report models/VH/CadQuery/generated/validation-report.json \
  --force
```

The positional arguments are:

```text
f3d2cq all <f3d input file/directory> <extraction workdir> <CadQuery output directory>
```

The `all` command performs the following steps:

1. Recursively finds `.f3d` inputs.
2. Writes extracted STEP files to `<workdir>/step`.
3. Writes CADIR JSON and fidelity sidecars to `<workdir>/cadir`.
4. Writes cadmpeg conversion reports and logs under `<workdir>/reports` and `<workdir>/logs`.
5. Generates `vh_cq.py`, `cq_validate.py`, one `<model>.py` file, and one `<model>.params.json` file in the CadQuery output directory.
6. Builds every generated CadQuery model, loads the corresponding extracted reference STEP, compares the solids, and writes the JSON validation report.

`build/` is ignored by git. `models/VH/CadQuery/generated/` contains the generated, commit-ready CadQuery reconstruction.

The stages can also be run independently:

```sh
f3d2cq extract models/VH build/f3d2cq --force
f3d2cq generate build/f3d2cq/cadir models/VH/CadQuery/generated --force
f3d2cq --python .venv-cadquery/bin/python validate \
  models/VH/CadQuery/generated build/f3d2cq/step \
  --report models/VH/CadQuery/generated/validation-report.json
```

Use `--cadmpeg` and `--python` before the subcommand when the defaults are not appropriate.

## Exact non-parametric STEP fallback

If editability is not required, the extracted STEP files are already directly usable from CadQuery and are the most faithful representation of the evaluated Fusion geometry:

```python
import cadquery as cq

shape = cq.importers.importStep("build/f3d2cq/step/B2P-VH.step")
```

The generated scripts described below are instead a native parametric reconstruction of the connector family.

## Using the generated CadQuery models

Each generated script exposes the reconstructed shape as `result`:

```python
import sys
sys.path.insert(0, "models/VH/CadQuery/generated")

import importlib.util
spec = importlib.util.spec_from_file_location(
    "b2p_vh", "models/VH/CadQuery/generated/B2P-VH.py"
)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
shape = module.result
```

A script can also export itself as STEP:

```sh
.venv-cadquery/bin/python models/VH/CadQuery/generated/B2P-VH.py \
  --export build/B2P-VH.cadquery.step
```

The reusable parametric implementation is `models/VH/CadQuery/generated/vh_cq.py`; the per-part files mostly contain the parameter set extracted from Fusion. To create a custom connector, import `make_model` from `vh_cq.py` or copy a generated file and edit its `PARAMETERS` dictionary. Dimensions are millimetres and angles are radians.

CADIR stores IEEE-754 binary floating-point values, so values such as 6.8 sometimes appear as 6.800000000000001. The generator canonicalizes recovered numeric parameters to 1e-12 to remove that representation noise while remaining far below the validation tolerance. The accompanying `<model>.params.json` files also record the recovered feature-kind inventory and counts.

Important derived dimensions follow the original Fusion design:

- `A1 = (n - 1) * P`
- `B1 = A1 + 2 * 1.95`
- `LLatch = B1 - 2 * WL1`
- `LPinTop = 7.7 + D1`
- `LPinBottom = pin_total_length - LPinTop`
- `Pin1XOffset = (n - 1) * P / 2`

For straight pins, `pin_total_length` is 14.6 mm. For right-angle `PS` pins, it is 14.9 mm. The right-angle reconstruction additionally uses `pin_right_angle_length` and `pin_bend_radius` extracted from the sweep/path design.

## What is inside these `.f3d` files?

All 12 Fusion archives in this repository have the same container shape: 17 ZIP entries, seven of which are directory entries. Eight file entries use ZIP Deflate compression and two small entries are stored uncompressed. A representative `B2P-VH.f3d` contains:

| Archive member | Observed size | Role |
|---|---:|---|
| `Manifest.dat` | 561 B | Fusion document type/version manifest, version `3-2-0-0` |
| `Properties.dat` | 4 B | small property record |
| `FusionAssetName[Active]/Manifest.dat` | 325 B | component/asset manifest |
| `.../Design1/BulkStream.dat` | 136,552 B | Fusion design/history bulk stream |
| `.../Design1/MetaStream.dat` | 41,855 B | Fusion design metadata stream |
| `.../Breps.BlobParts/BREP.*.smb` | 71,516 B | solved Autodesk ShapeManager B-rep |
| `.../Breps.BlobParts/BREP.*.smbh` | 91,003 B | ShapeManager rollback/history B-rep |
| `.../ProteinAssets.BlobParts/*.protein` | 18,319 B | material/appearance data |
| `.../DesignConfigurationTable.BlobParts/*.dsgcfg` | 2 B | empty/minimal design configuration table |
| `.../Previews/small.png` | 9,955 B | thumbnail preview |

The `.smb` and `.smbh` members begin with `ASM BinaryFile4` and identify `ASM 229.7.0.65535 NT` / Autodesk Neutron data. Raw ShapeManager coordinates use centimetres; the connector CAD geometry and generated CadQuery model use millimetres. This is a legacy ZIP/Deflate `.f3d` dialect. Newer Fusion files may use other compression methods or a differently named design folder, so parsers should identify streams semantically rather than depending only on the `Design1` folder name.

## Recovered Fusion feature inventory

cadmpeg's CADIR dump recovered the following feature counts:

| Family | Models | Features | Parameters | Feature kinds |
|---|---|---:|---:|---|
| Straight `B<n>P-VH` | B2P through B10P | 9 | 50 | 3 sketches, 3 extrudes, 1 rectangular pattern, 1 chamfer, 1 fillet |
| Right-angle `B<n>PS-VH` | B2PS, B3PS, B4PS | 11 | 59 | 4 sketches, 2 extrudes, 1 datum plane, 1 sweep, 1 rectangular pattern, 1 chamfer, 1 fillet |

The right-angle pin is reconstructed as a square-profile sweep along a vertical segment, a tangent quarter-circle bend, and a horizontal segment. Both straight and bent pin ends use the recovered chamfer distance and angle. The baseplate edge fillet radius, latch side profile, and latch thickness are also recovered rather than hard-coded separately per part.

The recovered common dimensions include `P = 3.96`, `C1 = 6.8`, `H1 = 9.4`, `O1 = 2.0`, `D1 = 3.2`, `Pw = 1.14`, `D2 = 1.3`, `Wx1 = 1.0`, `Hx1 = 0.5`, `WL1 = 1.27`, `Dlatch = 1.75`, a 15° latch-draft parameter, and a 70° pin-end chamfer angle. The pin row length scales with `n`.

## Verification results

Two independent verification steps were run.

### cadmpeg extraction against repository STEP files

The STEP files produced directly by cadmpeg were compared with the pre-existing Fusion-exported STEP files in the repository. The comparison checked solid count, volume, surface area, bounding box, and center of mass. All 12/12 models matched within `1e-7` in the compared mm/mm²/mm³ units; the largest observed numeric deviation was `6.82e-13`.

| Model | Result | Worst deviation |
|---|---|---:|
| B2P-VH | match | 4.62e-14 |
| B3P-VH | match | 4.97e-14 |
| B4P-VH | match | 2.84e-13 |
| B5P-VH | match | 1.14e-13 |
| B6P-VH | match | 1.14e-13 |
| B7P-VH | match | 2.27e-13 |
| B8P-VH | match | 2.27e-13 |
| B9P-VH | match | 6.82e-13 |
| B10P-VH | match | 4.55e-13 |
| B2PS-VH | match | 4.62e-14 |
| B3PS-VH | match | 4.26e-14 |
| B4PS-VH | match | 2.84e-13 |

### Parametric CadQuery reconstruction against reference STEP

The generated native CadQuery models were then compared with reference STEP solids. All 12/12 passed the validator tolerance of `1e-8`. Solid counts were correct in every model. The committed machine-generated comparison, [`models/VH/CadQuery/generated/validation-report.json`](../models/VH/CadQuery/generated/validation-report.json), uses the repository's original Fusion-exported STEP files as references; its largest observed absolute difference was `2.05e-12` across the compared volume, area, bounding-box, and center-of-mass values.

| Model | Solids | Max absolute reported difference |
|---|---:|---:|
| B2P-VH | 3 | 2.84e-13 |
| B3P-VH | 4 | 3.98e-13 |
| B4P-VH | 5 | 6.82e-13 |
| B5P-VH | 6 | 1.14e-12 |
| B6P-VH | 7 | 1.14e-12 |
| B7P-VH | 8 | 1.93e-12 |
| B8P-VH | 9 | 1.59e-12 |
| B9P-VH | 10 | 1.82e-12 |
| B10P-VH | 11 | 2.05e-12 |
| B2PS-VH | 3 | 2.84e-13 |
| B3PS-VH | 4 | 3.98e-13 |
| B4PS-VH | 5 | 6.82e-13 |

## Limitations

- This is a repository-specific conversion pipeline for the JST VH connector feature set, not a general-purpose Fusion feature-to-CadQuery compiler.
- The generated reconstruction requires the recovered `alpha` latch parameter to remain 90°. The current repository models all satisfy that constraint.
- Validation is numerical (solid count, volume, area, bounding box, center of mass). PNG/visual rendering comparison is not automated.
- cadmpeg's CADIR schema and CLI may change in future releases. The exact verified version is 0.7.10.
- The generated per-part scripts are reproducible artifacts. Edit `tools/f3d2cq/templates/` or the source `.f3d` design and regenerate them instead of treating them as independent handwritten sources.
