//! 乱数の入力で性質を確かめる。

use sake_geom::Size;
use proptest::prelude::*;

use super::{Axis, Paint};
use crate::format::{Kind, Number};
use crate::image::{Element, Image, Packing, PixelFormat};
use crate::context::Context;
use crate::pixel::Store;

fn axes() -> impl Strategy<Value = Axis> {
    (-40.0f64..40.0, prop_oneof![Just(0.0), -4.0f64..4.0], any::<bool>(), 0u32..16, 0u32..16).prop_map(|(origin, zoom, upper, low, more)| Axis { origin, zoom, upper, limits: Size { width: low, height: low.saturating_add(more) } })
}

fn image(format: PixelFormat, width: usize) -> Image {
    Image { width: u32::try_from(width).unwrap(), height: 1, format, packing: Packing::Elements(Element::UnsignedByte) }
}

proptest! {
    #[test]
    fn pixels_stay_in_the_limits_and_the_reach(axis in axes(), size in 0u32..48) {
        let Size { width: low, height: high } = axis.limits;
        let reach = axis.reach(size);
        for at in 0..size {
            let cells = axis.cells(at);
            prop_assert!(cells.is_empty() || (cells.start >= low && cells.end <= high));
            prop_assert!(reach.contains(&at) || cells.is_empty());
        }
    }

    #[test]
    fn byte_colors_become_texels(pixels in proptest::collection::vec(any::<[u8; 4]>(), 1..8)) {
        let context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
        let bytes: Vec<u8> = pixels.iter().flatten().copied().collect();
        let count = u32::try_from(pixels.len()).unwrap();
        let texels = context.change().texels(&image(PixelFormat::Rgba, pixels.len()), &Store::START, &bytes, 0, count);
        prop_assert_eq!(texels.len(), pixels.len());
        for (texel, pixel) in texels.iter().zip(&pixels) {
            for (part, byte) in texel.iter().zip(pixel) {
                prop_assert!((part - f32::from(*byte) / 255.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn stencil_bytes_are_painted_as_given(bytes in proptest::collection::vec(any::<u8>(), 1..16)) {
        let context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
        let count = u32::try_from(bytes.len()).unwrap();
        let paints = context.change().paints(&image(PixelFormat::StencilIndex, bytes.len()), &Store::START, Kind::Rgba, &bytes, 0, count);
        prop_assert_eq!(paints, bytes.iter().map(|byte| Paint::Stencil(*byte)).collect::<Vec<_>>());
    }
}
