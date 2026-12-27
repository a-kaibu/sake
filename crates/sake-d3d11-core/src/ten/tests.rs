//! D3D10 の資源の説明の確かめ方の性質。

use super::{Profile, buffer, described, flags_seen, linear, plane, shader_model, vertex_slots, volume};
use crate::describe::{Refused, Unmeasured, plane as plane11};
use crate::resource::{Resource, Shape};
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

#[test]
fn only_the_two_direct3d_10_levels_have_profiles() {
    assert_eq!(Profile::of(0xA000), Some(Profile::Ten));
    assert_eq!(Profile::of(0xA100), Some(Profile::TenOne));
    for level in [0x9100, 0x9200, 0x9300, 0xB000, 0] {
        assert_eq!(Profile::of(level), None);
    }
}

#[test]
fn the_flags_of_a_resource() {
    let texture = |misc| plane([8, 8, 1, 1, 28, 1, 0, 0, 0x28, 0, misc], Profile::Ten);
    for bad in [0x10, 0x40, 0x100, 0x200] {
        assert_eq!(texture(bad).map(|_| ()), Err(Refused::Bad), "{bad:#x}");
    }
    assert_eq!(texture(0x20).map(|_| ()), Err(Refused::Unmeasured(Unmeasured::TextureFlags)));
    assert!(texture(3).is_ok());
    assert_eq!(buffer([64, 0, 1, 0, 1], Profile::Ten).map(|_| ()), Err(Refused::Bad));
    assert_eq!(buffer([64, 0, 1, 0, 4], Profile::Ten).map(|_| ()), Err(Refused::Unmeasured(Unmeasured::BufferFlags)));
}

#[test]
fn unordered_access_is_refused() {
    assert_eq!(buffer([64, 0, 0x80, 0, 0], Profile::Ten).map(|_| ()), Err(Refused::Bad));
    assert_eq!(volume([4, 4, 4, 1, 28, 0, 0x80, 0, 0], Profile::TenOne).map(|_| ()), Err(Refused::Bad));
    assert_eq!(linear([8, 1, 1, 28, 0, 0x80, 0, 0], Profile::Ten).map(|_| ()), Err(Refused::Bad));
}

#[test]
fn a_buffer_is_the_direct3d_11_buffer() {
    let made = buffer([64, 0, 1, 0, 0], Profile::Ten).map(|made| (made.shape, made.desc, made.misc));
    assert_eq!(made, Ok((Shape::Buffer, vec![64, 0, 1, 0, 0, 0], 0)));
}

#[test]
fn a_shared_resource_keeps_its_flag() {
    for made in [buffer([64, 0, 1, 0, 2], Profile::Ten), plane([8, 8, 1, 1, 28, 1, 0, 0, 0x28, 0, 2], Profile::Ten), linear([8, 1, 1, 28, 0, 8, 0, 2], Profile::Ten)] {
        let made = made.map(|made| (made.misc, described(&made).last().copied()));
        assert_eq!(made, Ok((2, Some(2))));
    }
}

#[test]
fn cube_arrays_need_ten_one() {
    let cube = |array, profile| plane([8, 8, 1, array, 28, 1, 0, 0, 8, 0, 4], profile).map(|made| (made.array, made.misc));
    assert_eq!(cube(6, Profile::Ten), Ok((6, 4)));
    assert_eq!(cube(12, Profile::Ten), Err(Refused::Bad));
    assert_eq!(cube(12, Profile::TenOne), Ok((12, 4)));
    assert_eq!(cube(7, Profile::Ten), Err(Refused::Bad));
    assert_eq!(cube(7, Profile::TenOne), Ok((7, 4)));
}

#[test]
fn direct3d_11_flags_turn_into_direct3d_10_flags() {
    assert_eq!(flags_seen(0x100), 0x10);
    assert_eq!(flags_seen(0x200), 0x20);
    assert_eq!(flags_seen(7), 7);
    for dropped in [0x10, 0x20, 0x80] {
        assert_eq!(flags_seen(dropped), 0, "{dropped:#x}");
    }
}

#[test]
fn the_direct3d_10_description_of_a_resource() {
    let words = |made: Result<Resource<()>, Refused>| made.map(|made| described(&made));
    assert_eq!(words(buffer([64, 0, 1, 0, 0], Profile::Ten)), Ok(vec![64, 0, 1, 0, 0]));
    assert_eq!(words(plane11([8, 8, 1, 1, 87, 1, 0, 0, 0x28, 0, 0])), Ok(vec![8, 8, 1, 1, 87, 1, 0, 0, 0x28, 0, 0]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// 受けた 2D のテクスチャは、D3D11 が同じ欄で受けるものと同じ中身で、D3D10 の説明は作った語そのもの。
    #[test]
    fn an_accepted_plane_is_described_as_asked(width in 1u32..64, height in 1u32..64, mips in 0u32..4, array in 1u32..8, format in 0u32..0x64, bind in 0u32..0x80, misc in 0u32..8, ten_one in any::<bool>()) {
        let profile = if ten_one { Profile::TenOne } else { Profile::Ten };
        let desc = [width, height, mips, array, format, 1, 0, 0, bind, 0, misc];
        if let Ok(made) = plane(desc, profile) {
            let mut seen = desc;
            seen[2] = made.mips;
            prop_assert_eq!(described(&made), seen.to_vec());
            prop_assert!(!(0x5E..=0x63).contains(&format));
            prop_assert!(ten_one || format < 0x55);
        }
    }

    /// どんな語でも止まらない。
    #[test]
    fn no_description_panics(words in any::<[u32; 11]>(), ten_one in any::<bool>()) {
        let profile = if ten_one { Profile::TenOne } else { Profile::Ten };
        let [a, b, c, d, e, f, g, h, i, j, k] = words;
        drop((plane(words, profile), volume([a, b, c, d, e, f, g, h, i], profile)));
        drop((linear([a, b, c, d, e, f, g, h], profile), buffer([h, i, j, k, a], profile)));
    }
}

proptest! {
    /// D3D10 の旗は D3D11 の旗から落とすだけで、赤だけでない形の外は 10.1 が 10.0 の旗を全て持つ。
    #[test]
    fn ten_formats_never_gain_uses(format in 0u32..134, uses in any::<u32>()) {
        let [ten, ten_one] = [0xA000, 0xA100].map(|level| super::format_support(super::Support { format, level, uses }));
        if !super::after_ten(format) && format != 67 {
            prop_assert_eq!(ten & !uses, 0);
            prop_assert_eq!(ten_one & !uses, 0);
        }
        prop_assert_eq!(ten & !ten_one, 0);
    }
}

proptest! {
    #[test]
    fn levels_and_flags_match_direct3d_10(level in any::<u32>(), misc in any::<u32>()) {
        prop_assert_eq!(shader_model(level) == (4, 0), vertex_slots(level) == 16);
        prop_assert_eq!(shader_model(level) == (4, 1), vertex_slots(level) == 32);
        let seen = flags_seen(misc);
        prop_assert_eq!(seen & !0x37, 0);
        prop_assert_eq!(seen & 7, misc & 7);
        prop_assert_eq!(seen & 0x10 != 0, misc & 0x100 != 0);
        prop_assert_eq!(seen & 0x20 != 0, misc & 0x200 != 0);
    }
}

#[test]
fn the_emulated_face_takes_what_direct3d_11_takes() {
    let emulated = Profile::Emulated;
    assert!(buffer([64, 0, 0x80, 0, 0], emulated).is_ok());
    assert_eq!(buffer([64, 0, 8, 0, 0x40], emulated).map(|_| ()), Err(Refused::Bad));
    assert!(plane([16384, 1, 1, 1, 28, 1, 0, 0, 8, 0, 0], emulated).is_ok());
    assert!(plane([4, 4, 1, 1, 98, 1, 0, 0, 8, 0, 0], emulated).is_ok());
    assert_eq!(plane([4, 4, 1, 1, 28, 1, 0, 0, 0x28, 0, 0x100], emulated).map(|_| ()), Err(Refused::Bad));
    assert_eq!(plane([4, 4, 1, 1, 28, 1, 0, 0, 0x28, 0, 0x10], emulated).map(|_| ()), Err(Refused::Unmeasured(Unmeasured::TextureFlags)));
}
