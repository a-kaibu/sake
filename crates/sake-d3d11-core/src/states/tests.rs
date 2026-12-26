//! 状態の説明の直し方の性質: 直した説明はもう直らず、使わない欄は答えを変えず、使う欄の誤りは拒む。

use super::{blend, blend1, blend10, depth, described10, described101, raster, raster2, sampler};
use crate::describe::Refused;
use proptest::array::{uniform8, uniform10};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};

/// 小さな番号を多く、どの語も混ぜる。
fn word() -> impl Strategy<Value = u32> {
    prop_oneof![8 => 0u32..6, 1 => 0u32..24, 1 => any::<u32>()]
}

/// 受ける番号 (1 から `most`) を多く混ぜる。
fn number(most: u32) -> impl Strategy<Value = u32> {
    prop_oneof![30 => 1..=most, 1 => word()]
}

/// 真偽の語。
fn flag() -> impl Strategy<Value = u32> {
    prop_oneof![2 => Just(0u32), 2 => Just(1), 1 => any::<u32>()]
}

/// 版 0 の一つの描く先。
fn target() -> impl Strategy<Value = [u32; 8]> {
    let color = || prop_oneof![20 => 1u32..12, 1 => word()];
    let alpha = || prop_oneof![20 => prop_oneof![Just(1u32), Just(2), Just(5), Just(6), Just(7), Just(8), Just(19)], 1 => word()];
    // 書く色の語は、下のバイトだけを使う。
    let mask = (prop_oneof![40 => 0u32..16, 1 => 0u32..256], any::<u32>()).prop_map(|(low, high)| low | high << 8);
    (flag(), (color(), color(), number(5)), (alpha(), alpha(), number(5)), mask).prop_map(|(enable, (from, to, op), (from_alpha, to_alpha, op_alpha), mask)| [enable, from, to, op, from_alpha, to_alpha, op_alpha, mask])
}

/// 二つの旗と描く先を並べた説明。
fn listed<const N: usize, const T: usize>(coverage: u32, apart: u32, targets: &[[u32; T]; 8]) -> [u32; N] {
    let words: Vec<u32> = [coverage, apart].into_iter().chain(targets.iter().flatten().copied()).collect();
    words.try_into().expect("語の数")
}

/// 版 0 の描く先に、版 1 の論理の演算の二つの語を足す。
fn wide([enable, from, to, op, from_alpha, to_alpha, op_alpha, mask]: [u32; 8], logic: u32) -> [u32; 10] {
    [enable, 0, from, to, op, from_alpha, to_alpha, op_alpha, logic, mask]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 版 0 と版 1 の同じ混ぜ方は同じ説明になり、もう一度直しても変わらない。
    #[test]
    fn both_blend_versions_agree(coverage in flag(), apart in flag(), targets in vec(target(), 8), logic in word()) {
        let targets: [[u32; 8]; 8] = targets.try_into().expect("8 つの描く先");
        let old = blend(&listed(coverage, apart, &targets));
        prop_assert_eq!(&old, &blend1(&listed(coverage, apart, &targets.map(|target| wide(target, logic)))));
        if let Ok(desc) = old {
            let again: [u32; 82] = desc.clone().try_into().expect("82 語");
            prop_assert_eq!(blend1(&again), Ok(desc));
            prop_assert_eq!([again[0], again[1]], [u32::from(coverage != 0), u32::from(apart != 0)]);
            for (at, written) in again[2..].chunks(10).enumerate() {
                let [enable, from, .., mask] = targets[if apart == 0 { 0 } else { at }];
                prop_assert_eq!((written[0], written[9]), (u32::from(enable != 0), mask & 0xFF));
                prop_assert_eq!(written[2], if enable == 0 { 2 } else { from });
            }
        }
    }

    /// 描く先ごとに分けない混ぜ方は、二つ目からの描く先を見ない。
    #[test]
    fn a_shared_blend_ignores_the_other_targets(targets in vec(target(), 8), others in vec(word(), 80)) {
        let targets: Vec<u32> = targets.into_iter().flat_map(|target| wide(target, 0)).collect();
        let whole = |rest: &[u32]| [0, 0].iter().chain(&targets[..10]).chain(&rest[10..]).copied().collect::<Vec<u32>>().try_into().expect("82 語");
        prop_assert_eq!(blend1(&whole(&targets)), blend1(&whole(&others)));
    }

    /// 深さとステンシルの使わない欄は答えを変えず、直した説明はもう直らない。
    #[test]
    fn unused_depth_words_do_not_matter(enable in flag(), write in 0u32..3, func in number(8), stencil in flag(), masks in any::<u32>(), faces in uniform8(number(8)), other in uniform10(word())) {
        let [a0, a1, a2, a3, b0, b1, b2, b3] = faces;
        let desc = [enable, write, func, stencil, masks, a0, a1, a2, a3, b0, b1, b2, b3];
        let found = depth(desc);
        let mut changed = desc;
        if enable == 0 {
            changed[1..3].copy_from_slice(&other[..2]);
        }
        if stencil == 0 {
            changed[5..].copy_from_slice(&other[2..]);
            changed[4] = other[0];
        }
        changed[4] ^= other[1] << 16;
        prop_assert_eq!(&depth(changed), &found);
        let known = |value: &u32| (1..=8).contains(value);
        prop_assert_eq!(found.is_ok(), (enable == 0 || (write < 2 && known(&func))) && (stencil == 0 || faces.iter().all(known)));
        if let Ok(words) = found {
            let again: [u32; 13] = words.clone().try_into().expect("13 語");
            prop_assert_eq!((again[3], again[4]), if stencil == 0 { (0, 0xFFFF) } else { (1, masks & 0xFFFF) });
            prop_assert_eq!(depth(again), Ok(words));
        }
    }

    /// 標本の取り方の使わない欄は答えを変えず、直した説明はもう直らない。
    #[test]
    fn unused_sampler_words_do_not_matter(low in prop_oneof![Just(0u32), Just(1), Just(4), Just(5), Just(0x10), Just(0x11), Just(0x14), Just(0x15), Just(0x55), 0u32..0x80], reduction in 0u32..5, address in [number(5), number(5), number(5)], anisotropy in 0u32..18, func in number(8), rest in uniform10(any::<u32>())) {
        let kind = low | reduction << 7;
        let ([u, v, w], [bias, r, g, b, a, least, most, x, y, z]) = (address, rest);
        let desc = [kind, u, v, w, bias, anisotropy, func, r, g, b, a, least, most];
        let found = sampler(desc);
        let mut changed = desc;
        if low != 0x55 {
            changed[5] = x;
        }
        if reduction != 1 {
            changed[6] = y;
        }
        if !address.contains(&4) {
            changed[7..11].copy_from_slice(&[x, y, z, x]);
        }
        prop_assert_eq!(&sampler(changed), &found);
        // 拡大・縮小・段の三つの線の旗 (1・4・0x10) の組か、非等方。
        let known = (low & !0x15 == 0 || low == 0x55) && reduction < 4 && address.iter().all(|address| (1..=5).contains(address));
        prop_assert_eq!(found.is_ok(), known && (low & 0x55 != 0x55 || (1..=16).contains(&anisotropy)) && (reduction != 1 || (1..=8).contains(&func)));
        if let Ok(words) = found {
            let again: [u32; 13] = words.clone().try_into().expect("13 語");
            prop_assert_eq!([again[4], again[11], again[12]], [bias, least, most]);
            prop_assert_eq!(sampler(again), Ok(words));
        }
    }

    /// 塗り方の真偽の欄は 0 か 1 になり、数の欄はそのまま残る。
    #[test]
    fn raster_flags_become_zero_or_one(fill in number(3), cull in number(3), numbers in [any::<u32>(), any::<u32>(), any::<u32>()], flags in [flag(), flag(), flag(), flag(), flag()]) {
        let ([bias, clamp, slope], [front, clip, scissor, many, line]) = (numbers, flags);
        let found = raster([fill, cull, front, bias, clamp, slope, clip, scissor, many, line, 0]);
        let [front, clip, scissor, many, line] = flags.map(|flag| u32::from(flag != 0));
        let known = (2..=3).contains(&fill) && (1..=3).contains(&cull);
        prop_assert_eq!(found, if known { Ok(vec![fill, cull, front, bias, clamp, slope, clip, scissor, many, line, 0]) } else { Err(Refused::Bad) });
    }
}

/// 受ける説明を一語だけ崩したときの答え。
#[test]
fn one_wrong_word_breaks_a_state() {
    let good = [1, 0, 5, 6, 1, 2, 1, 1, 0, 15];
    let broken = |at: usize, to: u32| {
        let mut target = good;
        target[at] = to;
        let mut targets = [good; 8];
        targets[7] = target;
        blend1(&listed(0, 1, &targets)).err()
    };
    assert_eq!(broken(0, 1), None);
    for (at, to) in [(2, 0), (2, 12), (2, 13), (2, 20), (3, 0), (4, 0), (4, 6), (5, 3), (5, 17), (6, 9), (7, 0), (7, 6), (9, 16)] {
        assert_eq!(broken(at, to), Some(Refused::Bad), "{at} 番目の語を {to}");
    }
    // 描く先ごとに分けると、論理の演算はどの描く先にも置けない。
    assert_eq!(broken(1, 1), Some(Refused::Bad));
    assert_eq!(raster([3, 1, 0, 0, 0, 0, 0, 0, 0, 0, 4]).map(|desc| desc.get(10).copied()), Ok(Some(4)));
    assert_eq!(raster([3, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2]).err(), Some(Refused::Bad));
    let sampled = [0x55, 1, 1, 1, 0, 16, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(sampler(sampled).err(), None);
    for (at, to) in [(0, 0x56), (0, 0x255), (0, 0xD5), (1, 0), (2, 6), (3, 6), (5, 0), (5, 17)] {
        let mut desc = sampled;
        desc[at] = to;
        assert_eq!(sampler(desc).err(), Some(Refused::Bad), "{at} 番目の語を {to:#x}");
    }
}

/// 深さを使わないステンシルは、深さの失敗の時の操作が KEEP になる (guest/d3d10state.golden)。
#[test]
fn an_unused_depth_keeps_the_stencil_on_depth_failure() {
    let desc = |enable| depth([enable, 1, 2, 1, 0x1234, 2, 3, 4, 5, 6, 7, 8, 1]).map(|words| words[5..].to_vec());
    assert_eq!(desc(0), Ok(vec![2, 1, 4, 5, 6, 1, 8, 1]));
    assert_eq!(desc(1), Ok(vec![2, 3, 4, 5, 6, 7, 8, 1]));
}

/// D3D10_BLEND_DESC は、有効か書く色が描く先で違えば分けた版 1 の説明になり、返す 17 語は入れた説明。
#[test]
fn a_direct3d_10_blend_splits_only_when_targets_differ() {
    let same = [0, 1, 1, 1, 1, 1, 1, 1, 1, 5, 6, 1, 2, 1, 1, 0x0F0F_0F0F, 0x0F0F_0F0F];
    let desc = blend10(&same).map(|desc| (desc[1], described10(&desc)));
    assert_eq!(desc, Ok((0, same)));
    let mut apart = same;
    apart[1] = 0;
    let desc = blend10(&apart).map(|desc| (desc[1], described10(&desc), described101(&desc).len()));
    assert_eq!(desc, Ok((1, apart, 66)));
    apart[15] = 0x1F;
    assert_eq!(blend10(&apart).err(), Some(Refused::Bad));
}

proptest! {
    /// 版 2 の説明は版 1 と同じに直り、保守的な塗り方の 1 だけを後ろに足し、他の値は拒む。
    #[test]
    fn a_conservative_rasterizer_only_adds_a_word(words in uniform10(word()), forced in word(), conservative in word()) {
        let [a, b, c, d, e, f, g, h, i, j] = words;
        let plain = raster([a, b, c, d, e, f, g, h, i, j, forced]);
        let later = raster2([a, b, c, d, e, f, g, h, i, j, forced, conservative]);
        match (conservative, plain) {
            (0, plain) => prop_assert_eq!(later, plain),
            (1, Ok(mut plain)) => {
                plain.push(1);
                prop_assert_eq!(later, Ok(plain));
            }
            (_, plain) => prop_assert_eq!(later, Err(plain.err().unwrap_or(Refused::Bad))),
        }
    }
}

proptest! {
    #[test]
    fn the_old_blend_description_reads_back(coverage in 0u32..2, enables in uniform8(0u32..2), mask in uniform8(0u32..16), from in number(2), to in number(2)) {
        let [e0, e1, e2, e3, e4, e5, e6, e7] = enables;
        let bytes = mask.map(|mask| mask.to_le_bytes()[0]);
        let [m0, m1, m2, m3, m4, m5, m6, m7] = bytes;
        let low = u32::from_le_bytes([m0, m1, m2, m3]);
        let high = u32::from_le_bytes([m4, m5, m6, m7]);
        let desc = [coverage, e0, e1, e2, e3, e4, e5, e6, e7, from.max(1), to.max(1), 1, 1, 1, 1, low, high];
        if let Ok(words) = blend10(&desc) {
            // 読み戻した説明は、同じ状態を作る。
            prop_assert_eq!(blend10(&described10(&words)), Ok(words.clone()));
            // D3D10.1 の形は、覆いと別々の旗に、番ごとの 8 語。
            let later = described101(&words);
            prop_assert_eq!(later.len(), 2 + 8 * 8);
            prop_assert_eq!(later.first().copied(), Some(coverage));
        }
    }
}

/// 論理の演算の混ぜ方は、係数を既定にした説明になる (実機 guest/d3d11logic.golden)。
#[test]
fn a_logic_blend_keeps_only_the_operation_and_the_mask() {
    let described = |target: [u32; 10]| blend1(&listed(0, 0, &[target; 8])).map(|desc| desc[2..12].to_vec());
    let written = Ok(vec![0, 1, 2, 1, 1, 2, 1, 1, 6, 15]);
    assert_eq!(described([0, 1, 2, 1, 1, 2, 1, 1, 6, 15]), written);
    assert_eq!(described([0, 2, 99, 99, 99, 99, 99, 99, 6, 15]), written);
    for bad in [[1, 1, 2, 1, 1, 2, 1, 1, 6, 15], [0, 1, 2, 1, 1, 2, 1, 1, 16, 15], [0, 1, 2, 1, 1, 2, 1, 1, 6, 16]] {
        assert_eq!(described(bad), Err(Refused::Bad), "{bad:?}");
    }
    let unused = described([0, 0, 2, 1, 1, 2, 1, 1, 16, 15]).map(|words| words[8]);
    assert_eq!(unused, Ok(4));
}
