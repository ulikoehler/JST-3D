# JST-3D

Unofficial JST VH 3D models (parametrically modeled in Fusion360).
Modeled after the official [datasheet](https://datasheet.lcsc.com/lcsc/2304140030_JST-Sales-America-B2P-VH-LF-SN_C160315.pdf) and my own 

### Why not use the official models?

JST provides some official models, for links see [this blogpost](https://techoverflow.net/2023/10/29/where-to-find-3d-models-for-jst-vh-connectors/). However, those models are a) not very detailed and b) they force you to agree to an EULA, including having to fill name & company details for every single model you use.

My goal with this series of 3D models is to provide liberally licensed (CC0 1.0 is as liberal as it gets :-) ) and parametric models so that anyone can freely adjust them to their needs.
Additionally, I want them to look at least realistic (even though some angles and measurements need to be estimated).


### CadQuery conversion

The Fusion models can be converted without a local Fusion installation. The repository-owned Rust tool in [`tools/f3d2cq`](tools/f3d2cq) uses cadmpeg to extract STEP geometry and CADIR parameters, generates native parametric CadQuery scripts in [`models/VH/CadQuery/generated`](models/VH/CadQuery/generated), and validates the reconstructed solids against the reference STEP files. All 12 current VH variants pass validation; see [`docs/f3d-to-cadquery.md`](docs/f3d-to-cadquery.md) for installation, usage, format-analysis, verification results, and limitations.

### What do the models look like?

![B2P-VH](./models/VH/B2P-VH/B2P-VH.png)
![B4P-VH](./models/VH/B4P-VH/B4P-VH.png)
![B4PS-VH](./models/VH/B4PS-VH/B4PS-VH.png)
