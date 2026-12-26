use super::{Lamp, enable, get, lit, refused, set, sources};
use proptest::prelude::*;
use sake_raster::soft3d::light::Source;
use sake_ordered::BTreeMap;

/// 光の呼び出し。
#[derive(Clone, Debug)]
enum Call {
    Set(u32, u32),
    Enable(u32, bool),
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![(0u32..5, any::<u32>()).prop_map(|(index, word)| Call::Set(index, word)), (0u32..5, any::<bool>()).prop_map(|(index, on)| Call::Enable(index, on))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの呼び出しの列でも、番号ごとの記述と点灯は表のとおりで、番号は重ならない。
    #[test]
    fn the_lamps_follow_a_table_of_numbers(calls in prop::collection::vec(call(), 0..40)) {
        let mut lamps: Vec<Lamp> = Vec::new();
        let mut model: BTreeMap<u32, ([u32; 26], bool)> = BTreeMap::new();
        for call in calls {
            match call {
                Call::Set(index, word) => {
                    set(&mut lamps, index, [word; 26]);
                    model.entry(index).or_insert(([0; 26], false)).0 = [word; 26];
                    prop_assert_eq!(lamps.last().map(|lamp| lamp.0), Some(index));
                }
                Call::Enable(index, on) => {
                    enable(&mut lamps, index, on);
                    model.entry(index).or_insert(([0; 26], false)).1 = on;
                }
            }
            prop_assert_eq!(lamps.len(), model.len());
            for index in 0..5 {
                prop_assert_eq!(get(&lamps, index), model.get(&index).map(|entry| entry.0));
                prop_assert_eq!(lit(&lamps, index), model.get(&index).is_some_and(|entry| entry.1));
            }
        }
    }

    #[test]
    fn only_a_flat_direction_and_an_inverted_cone_are_refused(mut bits in any::<[u32; 26]>(), kind in 0u32..5) {
        bits[0] = kind;
        let flat = bits[16..19] == [0; 3];
        let inverted = f32::from_bits(bits[24]) > f32::from_bits(bits[25]);
        prop_assert_eq!(refused(&bits), (kind == 3 && flat) || (kind == 2 && inverted));
        bits[16..19].copy_from_slice(&[0; 3]);
        prop_assert_eq!(refused(&bits), kind == 3 || (kind == 2 && inverted));
    }

    #[test]
    fn a_vertex_colour_is_a_source_only_when_the_form_has_it(values in any::<[u8; 4]>(), colored in any::<bool>(), fvf in any::<u32>()) {
        let mut states = [0u32; 256];
        states[141] = u32::from(colored);
        for (at, value) in [145, 147, 146, 148].into_iter().zip(values) {
            states[at] = u32::from(value % 4);
        }
        let got = sources(&states, fvf);
        for (source, value) in [got.diffuse, got.ambient, got.specular, got.emissive].into_iter().zip(values) {
            let expected = match value % 4 {
                1 if colored && fvf & 0x40 != 0 => Source::Diffuse,
                2 if colored && fvf & 0x80 != 0 => Source::Specular,
                _ => Source::Material,
            };
            prop_assert_eq!(source, expected);
        }
    }
}
