use proptest::prelude::*;

use super::*;
use crate::fixed3d::stage::STAGES;
use crate::fixed3d::texgen::Read;

/// NaN はどれも同じとして比べる値。
fn bits(value: f32) -> u32 {
    if value.is_nan() { f32::NAN.to_bits() } else { value.to_bits() }
}

fn corner() -> impl Strategy<Value = Values> {
    let color = || prop::array::uniform4(-2.0f32..2.0);
    ((-1.0f32..1.0, 0.01f32..4.0), color(), color(), prop::array::uniform3(-8.0f32..8.0), any::<bool>()).prop_map(|((z, rhw), diffuse, specular, [u, v, q], plain)| {
        let set: Read = [u, v, if plain { rhw } else { q }, 0.0, 0.0];
        Values::new((z, rhw), 0.0, (diffuse, specular), [set; STAGES])
    })
}

proptest! {
    #[test]
    fn four_pixels_read_the_planes_as_one_pixel_does(
        places in prop::array::uniform3(prop::array::uniform2(-64.0f32..64.0)),
        corners in [corner(), corner(), corner()],
        near in prop::sample::select(vec![Near::Even, Near::Divided, Near::Scaled]),
        flat in prop::option::of(prop::array::uniform4(0.0f32..1.0)),
        column in 0u16..200,
        row in 0u16..200,
    ) {
        let places = Places::new(places);
        let [a, b, c] = &corners;
        let surface = Slopes { planes: Values::gathered([a, b, c], |values| places.plane(values)), near, flat };
        let spots = surface.spots([column, row]);
        let diffuse = spots.diffuse().map(f32x4::to_array);
        let coordinates = spots.coordinates(0).map(f64x4::to_array);
        for (lane, offset) in (0u16..4).enumerate() {
            let spot = surface.spot([column.wrapping_add(offset), row], [0, 0]);
            prop_assert_eq!(diffuse.map(|channel| bits(channel[lane])), spot.diffuse().map(bits));
            let alone = spot.coordinates(0);
            let together = coordinates.map(|axis| axis[lane]);
            prop_assert!(together.into_iter().zip(alone).all(|(one, two)| one.to_bits() == two.to_bits() || (one.is_nan() && two.is_nan())), "{:?} {:?}", together, alone);
        }
    }
}
