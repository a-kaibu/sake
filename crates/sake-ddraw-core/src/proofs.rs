//! 頂点の列の分け方と Blt の計画の証明。

use sake_raster::surface::proofs::any_color;

/// 三角形の並びは (n + 1) / 3 個の三角形の頂点を使い、渡した数より多く使うのは 3 で割って 2 余るときの一つだけ。索引つきの点は描かない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lists_read_whole_triangles() {
    use crate::figures::Reading;
    let (kind, count, picks, at): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(count < u32::MAX && picks < u32::MAX);
    let used = |given: u32| if kind == 4 { if given % 3 == 2 { given + 1 } else { given - given % 3 } } else { given };
    match Reading::of(kind, count, None) {
        Some(reading) => assert!((1..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, used(count), None)),
        None => assert!(!(1..=6).contains(&kind)),
    }
    match Reading::of(kind, count, Some((at, picks))) {
        Some(reading) => assert!((2..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, count, Some((at, used(picks))))),
        None => assert!(!(2..=6).contains(&kind)),
    }
}

/// Blt の計画: 任意の旗と DDBLTFX で、転送元の無い写しは無く、写しのキーは差し替えの値か面のキーだけで、キーの旗が無ければキーも無い。
/// 塗りの旗で塗れるのは転送元の無いときだけで、値は渡された値。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_blt_plan() {
    use crate::blt::{Asked, Onto, Paint, SourceKey, Work, plan};
    let flags: u32 = kani::any();
    let (effects, fill, low): (u32, u32, u32) = kani::any();
    let asked = Asked { flags, effects, operation: kani::any(), fill, source_key: low };
    let onto = Onto { depth: kani::any(), format: any_color() };
    let from: Option<Option<u32>> = kani::any();
    let fills = flags & 0x200_0400;
    match plan(&asked, onto, from.map(SourceKey)) {
        Ok(Work::Copy { mirror, key }) => {
            assert!(from.is_some() && fills == 0);
            let expected = if flags & 0x1_0000 != 0 { Some(low) } else if flags & 0x8000 != 0 { from.unwrap() } else { None };
            assert_eq!(key, expected);
            assert_eq!((mirror.across, mirror.down), (flags & 0x800 != 0 && effects & 2 != 0, flags & 0x800 != 0 && effects & 4 != 0));
        }
        Ok(Work::Paint(Paint(value))) => {
            if fills != 0 {
                assert!(from.is_none() && value == fill);
                assert_eq!(onto.depth, fills == 0x200_0000);
            } else {
                assert!(flags & 0x2_0000 != 0 && (value == 0 || value == u32::MAX || value == 0xff_ffff));
            }
        }
        Ok(Work::MirrorOfNothing) => assert!(from.is_none() && flags & 0x800 != 0 && effects & 6 != 0),
        Err(refusal) => assert!(refusal.code() & 0x8000_0000 != 0),
    }
    // 転送先のキーはどの組でも受けない。
    if flags & 0x6000 != 0 {
        assert!(plan(&asked, onto, from.map(SourceKey)).is_err());
    }
}

/// ミップマップの段: 任意の辺で、数え終わりの段の辺は 1 画素で、その次は 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mipmaps_end_at_one_pixel() {
    let side: u32 = kani::any();
    let levels = crate::creation::levels_of(side);
    assert_eq!(levels == 0, side == 0);
    if side > 0 {
        assert_eq!(side >> (levels - 1), 1);
    }
}
