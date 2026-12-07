# Zarr v3 Support in libvips

This document describes the integration of Zarr v3 format support into libvips using the Rust `zarrs` library.

## Overview

libvips now supports saving images in Zarr v3 format through a new `zarrsave` operation. The implementation uses a Rust FFI wrapper around the `zarrs` library, linked into the main libvips shared library.

## Architecture

### Components

1. **Rust FFI Wrapper** (`rust/zarrs_wrapper/`)
   - Provides C-compatible interface to the Rust zarrs library
   - Static library (`libzarrs_wrapper.a`) linked into libvips
   - Dependencies: `zarrs = "0.22"`, `zarrs_filesystem = "0.3"`

2. **C Integration** (`libvips/foreign/zarrsave.c`)
   - Implements `VipsForeignSaveZarr` class
   - Registers `.zarr` file suffix
   - Converts VIPS image formats to Zarr data types

3. **Build System** (`meson.build`, `rust/meson.build`)
   - Cargo integration for Rust library compilation
   - Proper linking order to include Rust dependencies

## Supported Features

### Data Types
- `uint8` (VIPS_FORMAT_UCHAR)
- `uint16` (VIPS_FORMAT_USHORT)
- `uint32` (VIPS_FORMAT_UINT)
- `float32` (VIPS_FORMAT_FLOAT)
- `float64` (VIPS_FORMAT_DOUBLE)

### Image Properties
- Any number of bands (grayscale, RGB, RGBA, etc.)
- Any image dimensions
- Automatic compression using gzip (level 5)

### Zarr v3 Format
- Metadata stored in `zarr.json`
- Chunks stored in `c/x/y/z` directory structure  
- Gzip compression applied to chunks
- Optimization: chunks containing only fill values are not written

### OME-Zarr Support
- Optional OME-Zarr (Open Microscopy Environment - Next Generation File Format) v0.6 compatible output
- Proper `multiscales` metadata with `coordinateSystems`, datasets, and coordinate transformations
- Automatic axis detection (channel, spatial y/x)
- Array stored in subdirectory (`0/`) per OME-Zarr specification
- Physical units (micrometers) for spatial axes
- Compatible with OME-Zarr readers and visualization tools

## Usage

### Basic Example
```bash
# Save an image to Zarr format
vips copy input.jpg output.zarr

# Create and save a test image
vips black test.v 256 256 --bands 3
vips invert test.v test_white.v
vips copy test_white.v test.zarr
```

### OME-Zarr Example
```bash
# Save with OME-Zarr metadata
vips copy input.tif output.zarr[ome_zarr]

# Or explicitly set the option
vips copy input.tif output.zarr[ome_zarr=true]

# Regular Zarr without OME metadata
vips copy input.tif output.zarr[ome_zarr=false]
```

### Verify Output
```bash
# Check metadata
cat output.zarr/zarr.json

# For regular Zarr
find output.zarr/c -type f

# For OME-Zarr Zarr
find output.zarr/0/c -type f

# Verify chunk compression
file output.zarr/c/0/0/0  # regular
file output.zarr/0/c/0/0/0  # OME-Zarr

# View OME-Zarr metadata
cat output.zarr/zarr.json | grep -A 30 '"ome"'
```

## Implementation Details

### Array Shape
Regular Zarr images are stored with shape `[height, width, bands]` to match VIPS' memory layout:
- Single-band: `[H, W, 1]`
- RGB: `[H, W, 3]`
- RGBA: `[H, W, 4]`

### OME-Zarr Metadata Structure
When `ome_zarr=true`, the output conforms to OME-Zarr v0.6. Multiband images use channel-first arrays, while single-band images omit the channel axis:

- RGB/RGBA: `[bands, height, width]`
- Grayscale: `[height, width]`
- Optional time and depth axes precede the channel and spatial axes

```json
{
  "zarr_format": 3,
  "node_type": "group",
  "attributes": {
    "ome": {
      "version": "0.6",
      "multiscales": [{
        "name": "libvips-zarr",
        "coordinateSystems": [{
          "name": "intrinsic",
          "axes": [
            {"name": "c", "type": "channel"},
            {"name": "y", "type": "space", "unit": "micrometer"},
            {"name": "x", "type": "space", "unit": "micrometer"}
          ]
        }],
        "datasets": [{
          "path": "0",
          "coordinateTransformations": [{
            "type": "scale",
            "scale": [1.0, 1.0, 1.0],
            "input": {"path": "0"},
            "output": {"name": "intrinsic"}
          }]
        }]
      }]
    }
  }
}
```

**Key differences from regular Zarr:**
- Array stored in `0/` subdirectory instead of root
- Group-level metadata with OME namespace
- Axes definitions with types and units
- Coordinate transformations (scale)
- Compatible with OME-Zarr viewers and analysis tools

### Chunking Strategy
Currently uses the entire image as a single chunk for simplicity:
- Chunk shape: `[height, width, bands]`
- Future enhancement: configurable chunk sizes for better performance with large images

### Fill Values
Fill values match the data type:
- Integer types: `0`
- Float types: `0.0`

### Memory Management
- Full image loaded into memory before writing
- Array explicitly dropped to ensure flush to disk
- No streaming support (limitation of current implementation)

## Testing

Run the test script:
```bash
./test_zarrsave.sh
```

This tests:
1. Single-band uint8 images
2. Multi-band (RGB) uint8 images
3. Single-band float32 images

## Build Instructions

### Prerequisites
- Rust toolchain (cargo)
- Meson ≥ 1.9.1
- Standard libvips build dependencies

### Build Steps
```bash
# Configure
meson setup build

# Build (Rust library is built automatically)
cd build
ninja

# Note: If Rust library doesn't copy correctly, manual step:
cp rust/target/release/libzarrs_wrapper.a rust/
```

### Build System Details
The Rust library is built as part of the Meson build:
1. `rust/meson.build` defines a custom_target that runs `cargo build --release`
2. The static library is copied to the expected location
3. Main `meson.build` adds it to `external_deps` before `libvips_deps`
4. libvips links against the static library

## Known Limitations

1. **No streaming**: Entire image loaded into memory
2. **Fixed chunk size**: Uses full image as one chunk
3. **No chunk cache**: Future optimization opportunity
4. **Gzip only**: No alternative codecs (e.g., blosc, zstd)
5. **No metadata**: Custom VIPS metadata not preserved
6. **Pyramids**: OME-Zarr can include generated multiscale levels with `pyramid=true`

## Future Enhancements

- [ ] Configurable chunk sizes
- [ ] Additional compression codecs
- [ ] Streaming write support for large images
- [ ] Preserve VIPS metadata
- [ ] Read support (zarrload)
- [ ] Support for Zarr v2 format
- [ ] Parallel chunk writing
- [ ] Labels support for OME-Zarr segmentation data

## Files Modified/Added

### New Files
- `rust/zarrs_wrapper/Cargo.toml` - Rust project configuration (with serde_json dependency)
- `rust/zarrs_wrapper/src/lib.rs` - FFI implementation with OME-Zarr support
- `rust/zarrs_wrapper/src/ome_zarr.rs` - OME-Zarr metadata generation
- `rust/zarrs_wrapper.h` - C header for FFI functions
- `rust/meson.build` - Rust build integration
- `libvips/foreign/zarrsave.c` - VipsForeignSave implementation with ome_zarr option
- `test_zarrsave.sh` - Test script

### Modified Files
- `meson.build` - Added zarrs_wrapper_dep to external_deps
- `libvips/foreign/meson.build` - Added zarrsave.c to sources
- `libvips/foreign/foreign.c` - Registered zarrsave operation

## References

- Zarr v3 Specification: https://zarr-specs.readthedocs.io/en/latest/v3/core/v3.0.html
- OME-Zarr Specification v0.6: https://ngff.openmicroscopy.org/specifications/0.6/
- zarrs Rust library: https://github.com/zarrs/zarrs
- libvips: https://www.libvips.org/

## License

This integration follows the same license as libvips (LGPL 2.1+).
