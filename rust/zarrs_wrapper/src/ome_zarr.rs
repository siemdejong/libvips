/// OME-Zarr metadata generation for the 0.6 specification.
///
/// Spec: https://ngff.openmicroscopy.org/specifications/0.6/
use serde_json::{json, Value};
use std::error::Error;

fn generate_axes(bands: u64, depth: u64, time: u64) -> Vec<Value> {
    let mut axes = Vec::new();

    if time > 0 {
        axes.push(json!({
            "name": "t",
            "type": "time",
            "unit": "millisecond"
        }));
    }

    if bands > 1 {
        axes.push(json!({
            "name": "c",
            "type": "channel"
        }));
    }

    if depth > 0 {
        axes.push(json!({
            "name": "z",
            "type": "space",
            "unit": "micrometer"
        }));
    }

    axes.push(json!({
        "name": "y",
        "type": "space",
        "unit": "micrometer"
    }));
    axes.push(json!({
        "name": "x",
        "type": "space",
        "unit": "micrometer"
    }));

    axes
}

fn generate_pyramid_scale(bands: u64, depth: u64, time: u64, level: u32) -> Vec<f64> {
    let level_scale = 2.0_f64.powi(level as i32);
    let mut scale = Vec::new();

    if time > 0 {
        scale.push(1.0);
    }
    if bands > 1 {
        scale.push(1.0);
    }
    if depth > 0 {
        scale.push(1.0);
    }
    scale.push(level_scale);
    scale.push(level_scale);

    scale
}

fn validate_data_type(data_type_code: i32) -> Result<(), Box<dyn Error>> {
    match data_type_code {
        0..=11 => Ok(()),
        _ => Err("Unsupported data type".into()),
    }
}

fn generate_dataset(path: String, bands: u64, depth: u64, time: u64, level: u32) -> Value {
    let scale = generate_pyramid_scale(bands, depth, time, level);
    let input = json!({ "path": path });
    let output = json!({ "name": "intrinsic" });
    let transformation = if level == 0 {
        json!({
            "type": "scale",
            "scale": scale,
            "input": input,
            "output": output
        })
    } else {
        let spatial_translation = (scale[scale.len() - 1] - 1.0) / 2.0;
        let mut translation = vec![0.0; scale.len()];
        let last = translation.len();
        translation[last - 2] = spatial_translation;
        translation[last - 1] = spatial_translation;

        json!({
            "type": "sequence",
            "input": input,
            "output": output,
            "transformations": [
                {
                    "type": "scale",
                    "scale": scale
                },
                {
                    "type": "translation",
                    "translation": translation
                }
            ]
        })
    };

    json!({
        "path": path,
        "coordinateTransformations": [transformation]
    })
}

/// Generate OME-Zarr metadata for a single-resolution array.
pub fn generate_ome_zarr_metadata(
    _width: u64,
    _height: u64,
    bands: u64,
    depth: u64,
    time: u64,
    data_type_code: i32,
) -> Result<Value, Box<dyn Error>> {
    validate_data_type(data_type_code)?;

    let dataset = generate_dataset("0".to_string(), bands, depth, time, 0);
    let metadata = json!({
        "multiscales": [{
            "name": "libvips-zarr",
            "coordinateSystems": [{
                "name": "intrinsic",
                "axes": generate_axes(bands, depth, time)
            }],
            "datasets": [dataset],
            "type": "none",
            "metadata": {
                "description": "Created by libvips zarrsave",
                "method": "single resolution"
            }
        }]
    });

    Ok(metadata)
}

/// Generate OME-Zarr metadata for a pyramid with multiple resolution levels.
pub fn generate_ome_zarr_pyramid_metadata(
    num_levels: u32,
    _width: u64,
    _height: u64,
    bands: u64,
    depth: u64,
    time: u64,
    data_type_code: i32,
) -> Result<Value, Box<dyn Error>> {
    if num_levels == 0 {
        return Err("num_levels must be at least 1".into());
    }
    validate_data_type(data_type_code)?;

    let datasets: Vec<Value> = (0..num_levels)
        .map(|level| {
            let path = level.to_string();
            generate_dataset(path, bands, depth, time, level)
        })
        .collect();

    let metadata = json!({
        "multiscales": [{
            "name": "libvips-zarr",
            "coordinateSystems": [{
                "name": "intrinsic",
                "axes": generate_axes(bands, depth, time)
            }],
            "datasets": datasets,
            "type": if num_levels > 1 { "box" } else { "none" },
            "metadata": {
                "description": if num_levels > 1 {
                    "Created by libvips zarrsave with pyramid"
                } else {
                    "Created by libvips zarrsave"
                },
                "method": if num_levels > 1 {
                    "shrink by factor 2"
                } else {
                    "single resolution"
                }
            }
        }]
    });

    Ok(metadata)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_resolution_metadata_uses_ngff_06_axes_and_transform() {
        let metadata = generate_ome_zarr_metadata(20, 10, 3, 0, 0, 0).unwrap();
        let multiscale = &metadata["multiscales"][0];

        assert!(multiscale.get("version").is_none());
        assert_eq!(
            multiscale["coordinateSystems"][0]["axes"],
            json!([
                {"name": "c", "type": "channel"},
                {"name": "y", "type": "space", "unit": "micrometer"},
                {"name": "x", "type": "space", "unit": "micrometer"}
            ])
        );
        assert_eq!(
            multiscale["datasets"][0]["coordinateTransformations"][0],
            json!({
                "type": "scale",
                "scale": [1.0, 1.0, 1.0],
                "input": {"path": "0"},
                "output": {"name": "intrinsic"}
            })
        );
    }

    #[test]
    fn grayscale_metadata_omits_channel_axis() {
        let metadata = generate_ome_zarr_metadata(20, 10, 1, 0, 0, 0).unwrap();
        let axes = &metadata["multiscales"][0]["coordinateSystems"][0]["axes"];

        assert_eq!(axes.as_array().unwrap().len(), 2);
        assert_eq!(axes[0]["name"], "y");
        assert_eq!(axes[1]["name"], "x");
    }

    #[test]
    fn five_dimensional_metadata_orders_axes_as_time_channel_space() {
        let metadata = generate_ome_zarr_metadata(20, 10, 3, 5, 2, 0).unwrap();
        let axes = &metadata["multiscales"][0]["coordinateSystems"][0]["axes"];

        assert_eq!(
            axes.as_array()
                .unwrap()
                .iter()
                .map(|axis| axis["name"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["t", "c", "z", "y", "x"]
        );
    }

    #[test]
    fn pyramid_metadata_aligns_downsampled_levels() {
        let metadata = generate_ome_zarr_pyramid_metadata(2, 20, 10, 3, 0, 0, 0).unwrap();
        let multiscale = &metadata["multiscales"][0];
        let datasets = multiscale["datasets"].as_array().unwrap();

        assert_eq!(multiscale["type"], "box");
        assert_eq!(datasets[1]["path"], "1");
        assert_eq!(
            datasets[1]["coordinateTransformations"][0]["transformations"][0]["scale"],
            json!([1.0, 2.0, 2.0])
        );
        assert_eq!(
            datasets[1]["coordinateTransformations"][0]["input"]["path"],
            "1"
        );
        assert_eq!(
            datasets[1]["coordinateTransformations"][0]["output"]["name"],
            "intrinsic"
        );
        assert_eq!(
            datasets[1]["coordinateTransformations"][0]["transformations"][1],
            json!({
                "type": "translation",
                "translation": [0.0, 0.5, 0.5]
            })
        );
    }
}
