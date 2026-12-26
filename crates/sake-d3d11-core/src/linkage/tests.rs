use super::{Names, Offsets, copied};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

const NONE: Offsets = Offsets { buffer: 0, vector: 0, texture: 0, sampler: 0 };

#[test]
fn offsets_stop_at_the_slot_counts() {
    let most = Offsets { buffer: 13, vector: 4095, texture: 127, sampler: 15 };
    assert!(most.fits());
    for past in [Offsets { buffer: 14, ..most }, Offsets { vector: 4096, ..most }, Offsets { texture: 128, ..most }, Offsets { sampler: 16, ..most }] {
        assert!(!past.fits(), "{past:?}");
        assert_eq!(Names::default().created(b"Red", past), None);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 名前の番号は初めて使った順で変わらず、型の名前とインスタンスの名前は別々に数える。拒んだ呼び出しは数えない。
    #[test]
    fn a_name_keeps_its_first_number(asked in vec((0u8..4, any::<bool>(), 0u32..0x2_0000), 0..24)) {
        let mut names = Names::default();
        let (mut types, mut instances) = (Vec::new(), Vec::new());
        for (name, kind, index) in asked {
            let text = [name];
            let (made, known): (_, &mut Vec<u8>) = if kind {
                (names.created(&text, Offsets { buffer: index & 15, ..NONE }), &mut types)
            } else {
                (names.looked(&text, index), &mut instances)
            };
            let refused = if kind { index & 15 >= 14 } else { index >= 0xFFFF };
            prop_assert_eq!(made.is_none(), refused);
            let Some(made) = made else { continue };
            if !known.contains(&name) {
                known.push(name);
            }
            let number = known.iter().position(|one| *one == name).map(|at| u32::try_from(at).expect("小さい番号"));
            prop_assert_eq!(Some(made.desc[if kind { 2 } else { 0 }]), number);
        }
    }

    /// 写すバイトはバッファに収まり、名前の初めと 0。
    #[test]
    fn a_copy_ends_with_zero_and_stays_in_the_room(name in vec(1u8.., 0..8), room in 0u32..12) {
        let written = copied(&name, room);
        prop_assert!(written.len() <= usize::try_from(room).expect("小さい数"));
        if room == 0 {
            prop_assert!(written.is_empty());
        } else {
            let (last, text) = written.split_last().expect("0 がある");
            prop_assert_eq!(*last, 0);
            prop_assert!(name.starts_with(text));
            prop_assert_eq!(text.len(), name.len().min(usize::try_from(room).expect("小さい数").saturating_sub(1)));
        }
    }
}
