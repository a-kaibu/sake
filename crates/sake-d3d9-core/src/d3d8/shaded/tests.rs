use super::{counts, partial_colors, shaded};
use crate::common::shader::Fault;
use crate::common::shader::vs::{Output, Outputs};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 座標の組の数は、x から途切れずに書いた成分の数。途切れたものは受けない。色の一部だけを書くかは別に答える。
    #[test]
    fn coordinate_counts_are_the_prefix_length(written in 0_u8..16, color in 0_u8..16) {
        let mut outputs = Outputs::default();
        outputs.coordinates[2].written = written;
        outputs.colors[0].written = color;
        let prefix = (0..4).take_while(|lane| written >> lane & 1 != 0).count();
        let contiguous = written.count_ones() == u32::try_from(prefix).unwrap();
        let answer = counts(&outputs);
        prop_assert_eq!(partial_colors(&outputs), [color != 0 && color != 15, false]);
        if contiguous {
            prop_assert_eq!(answer.map(|counts| counts[2]), Ok((prefix > 0).then(|| u32::try_from(prefix).unwrap())));
        } else {
            prop_assert_eq!(answer.err(), Some(Fault::Unmeasured));
        }
    }

    /// 書いていない出力は持たない。
    #[test]
    fn unwritten_outputs_are_absent(written in any::<[bool; 5]>(), value in -10.0_f32..10.0) {
        let output = |is_written| Output { value: [value; 4], written: if is_written { 0xF } else { 0 } };
        let mut coordinates = [Output::default(); 8];
        coordinates[0] = output(written[4]);
        let outputs = Outputs { colors: [output(written[0]), output(written[1])], fog: output(written[2]), point_size: output(written[3]), coordinates, ..Outputs::default() };
        let made = shaded(&outputs, &counts(&outputs).unwrap());
        prop_assert_eq!([made.diffuse.is_some(), made.specular.is_some(), made.fog.is_some(), made.size.is_some(), made.coordinates[0].is_some()], written);
    }
}
