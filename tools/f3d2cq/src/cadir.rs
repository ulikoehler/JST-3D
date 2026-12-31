use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ExtractedModel {
    pub name: String,
    pub family: String,
    pub parameters: BTreeMap<String, f64>,
    pub feature_kinds: Vec<String>,
    pub feature_counts: BTreeMap<String, usize>,
}

const BASE_PARAMETERS: &[&str] = &[
    "n", "P", "C1", "H1", "O1", "D1", "Pw", "D2", "Wx1", "Hx1", "alpha", "beta", "WL1", "Dlatch",
];

pub fn parse_cadir(model_name: &str, text: &str) -> Result<ExtractedModel> {
    let root: Value = serde_json::from_str(text).context("CADIR is not valid JSON")?;
    let parameters = root
        .pointer("/design/parameters")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("CADIR has no design.parameters array"))?;
    let features = root
        .pointer("/design/features")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("CADIR has no design.features array"))?;

    let mut values = BTreeMap::new();
    let mut ids = BTreeMap::new();
    for parameter in parameters {
        let Some(name) = parameter.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(id) = parameter.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(value) = numeric_parameter_value(parameter) else {
            continue;
        };
        let value = canonicalize(value);
        values.insert(name.to_owned(), value);
        ids.insert(id.to_owned(), value);
    }

    let mut feature_kinds = Vec::new();
    let mut feature_counts = BTreeMap::new();
    let mut saw_sweep = false;
    let mut saw_extrude = false;
    for feature in features {
        let kind = feature
            .pointer("/definition/operation/kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if kind.is_empty() {
            continue;
        }
        saw_sweep |= kind == "sweep";
        saw_extrude |= kind == "extrude";
        *feature_counts.entry(kind.clone()).or_insert(0) += 1;
        feature_kinds.push(kind);
    }

    let family = if saw_sweep {
        "right_angle"
    } else if saw_extrude {
        "straight"
    } else {
        bail!("{model_name}: neither sweep nor extrude features were found")
    };

    let mut output = BTreeMap::new();
    for key in BASE_PARAMETERS {
        output.insert(
            (*key).to_owned(),
            *values
                .get(*key)
                .ok_or_else(|| anyhow!("{model_name}: required parameter {key} is missing"))?,
        );
    }

    let pin_top = required_value(&values, model_name, "LPinTop")?;
    let pin_bottom = required_value(&values, model_name, "LPinBottom")?;
    output.insert("pin_total_length".to_owned(), pin_top + pin_bottom);

    if family == "right_angle" {
        output.insert(
            "pin_right_angle_length".to_owned(),
            required_value(&values, model_name, "LPinRightAngle")?,
        );
        output.insert(
            "pin_bend_radius".to_owned(),
            required_value(&values, model_name, "PinBendRadius")?,
        );
    }

    let mut found_chamfer = false;
    let mut found_fillet = false;
    for feature in features {
        match feature
            .pointer("/definition/operation/kind")
            .and_then(Value::as_str)
        {
            Some("chamfer") => {
                let distance_ref = feature
                    .pointer("/definition/operation/value/sets/0/size/value/distance")
                    .and_then(parameter_reference)
                    .ok_or_else(|| {
                        anyhow!("{model_name}: chamfer distance parameter is unreadable")
                    })?;
                let angle_ref = feature
                    .pointer("/definition/operation/value/sets/0/size/value/angle")
                    .and_then(parameter_reference)
                    .ok_or_else(|| {
                        anyhow!("{model_name}: chamfer angle parameter is unreadable")
                    })?;
                output.insert(
                    "chamfer_distance".to_owned(),
                    lookup_id(&ids, model_name, distance_ref)?,
                );
                output.insert(
                    "chamfer_angle".to_owned(),
                    lookup_id(&ids, model_name, angle_ref)?,
                );
                found_chamfer = true;
            }
            Some("fillet") => {
                let radius_ref = feature
                    .pointer("/definition/operation/value/sets/0/section/size/value")
                    .and_then(parameter_reference)
                    .ok_or_else(|| {
                        anyhow!("{model_name}: fillet radius parameter is unreadable")
                    })?;
                output.insert(
                    "fillet_radius".to_owned(),
                    lookup_id(&ids, model_name, radius_ref)?,
                );
                found_fillet = true;
            }
            _ => {}
        }
    }
    if !found_chamfer {
        bail!("{model_name}: no chamfer feature found");
    }
    if !found_fillet {
        bail!("{model_name}: no fillet feature found");
    }

    feature_kinds.sort();
    feature_kinds.dedup();
    Ok(ExtractedModel {
        name: model_name.to_owned(),
        family: family.to_owned(),
        parameters: output,
        feature_kinds,
        feature_counts,
    })
}

fn canonicalize(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let rounded = (value * 1e12).round() / 1e12;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn numeric_parameter_value(parameter: &Value) -> Option<f64> {
    let value = parameter.get("value")?;
    if value.get("kind")?.as_str()? != "number" {
        return None;
    }
    value.get("value")?.as_f64()
}

fn parameter_reference(value: &Value) -> Option<&str> {
    if value.get("kind")?.as_str()? != "parameter" {
        return None;
    }
    value.get("value")?.as_str()
}

fn required_value(values: &BTreeMap<String, f64>, model_name: &str, key: &str) -> Result<f64> {
    values
        .get(key)
        .copied()
        .ok_or_else(|| anyhow!("{model_name}: required parameter {key} is missing"))
}

fn lookup_id(values: &BTreeMap<String, f64>, model_name: &str, id: &str) -> Result<f64> {
    values
        .get(id)
        .copied()
        .ok_or_else(|| anyhow!("{model_name}: referenced parameter id {id} is missing"))
}

pub fn validate_unique_names(models: &[ExtractedModel]) -> Result<()> {
    let mut names = BTreeSet::new();
    for model in models {
        if !names.insert(model.name.clone()) {
            bail!("duplicate model name {}", model.name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parameter(id: &str, name: &str, value: f64) -> Value {
        json!({
            "id": id,
            "name": name,
            "value": {"kind": "number", "value": value}
        })
    }

    #[test]
    fn extracts_straight_parameters() {
        let mut params = vec![
            parameter("pin-top", "LPinTop", 10.9),
            parameter("pin-bottom", "LPinBottom", 3.7),
            parameter("chamfer-distance", "d53", 0.3),
            parameter("chamfer-angle", "d54", 1.22173),
            parameter("fillet-radius", "d52", 0.4),
        ];
        for (index, key) in BASE_PARAMETERS.iter().enumerate() {
            let value = if *key == "n" { 2.0 } else { index as f64 + 1.0 };
            params.push(parameter(&format!("id-{key}"), key, value));
        }
        let extrude = json!({"definition": {"operation": {"kind": "extrude"}}});
        let chamfer = json!({
            "definition": {
                "operation": {
                    "kind": "chamfer",
                    "value": {
                        "sets": [
                            {
                                "size": {
                                    "value": {
                                        "distance": {"kind": "parameter", "value": "chamfer-distance"},
                                        "angle": {"kind": "parameter", "value": "chamfer-angle"}
                                    }
                                }
                            }
                        ]
                    }
                }
            }
        });
        let fillet = json!({
            "definition": {
                "operation": {
                    "kind": "fillet",
                    "value": {
                        "sets": [
                            {
                                "section": {
                                    "size": {
                                        "value": {"kind": "parameter", "value": "fillet-radius"}
                                    }
                                }
                            }
                        ]
                    }
                }
            }
        });
        let cadir = json!({
            "design": {
                "parameters": params,
                "features": [extrude, chamfer, fillet]
            }
        });
        let extracted = parse_cadir("test", &cadir.to_string()).unwrap();
        assert_eq!(extracted.family, "straight");
        assert!((extracted.parameters["pin_total_length"] - 14.6).abs() < 1e-12);
        assert_eq!(extracted.parameters["chamfer_distance"], 0.3);
        assert_eq!(extracted.parameters["fillet_radius"], 0.4);
    }
}
