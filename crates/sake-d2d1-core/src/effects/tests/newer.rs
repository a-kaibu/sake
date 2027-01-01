//! 拡大縮小、切り出し、ノイズの SetValue。

use super::*;

proptest! {
    #[test]
    fn noise_values_are_checked(index in 0u32..8, seed in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[seed]);
        let mut world = World { effect: Effect::Noise(Turbulence::DEFAULT), shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(4)));
        let taken = match index {
            3 => true,
            4 => i32::try_from(seed).is_ok(),
            5 | 6 => seed < 2,
            _ => false,
        };
        prop_assert_eq!(answer.is_ok(), taken);
        if index == 4 && taken {
            prop_assert_eq!(world.effect, Effect::Noise(Turbulence { seed, ..Turbulence::DEFAULT }));
        }
    }

    #[test]
    fn scale_and_atlas_values_are_checked(number in 0u32..6, left in -2i16..3, nearest in any::<bool>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[number]);
        let fresh = Effect::Scale { scaling: Scaling::IDENTITY, nearest, hard: false, input: 7 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(2), EnumNumber(0), DATA, Capacity(4)));
        prop_assert_eq!(answer.is_ok(), number < 2);
        let kept = Effect::Scale { scaling: Scaling::IDENTITY, nearest: if number < 2 { number == 0 } else { nearest }, hard: false, input: 7 };
        prop_assert_eq!(world.effect, kept);
        let area = [f32::from(left), 0.0, 4.0, 4.0].map(f32::to_bits);
        put(&mut memory, 0x100, &area);
        world.effect = Effect::Atlas { area: [0; 4], input: 7 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(16)));
        prop_assert_eq!(answer.is_ok(), left >= 0);
    }
}
