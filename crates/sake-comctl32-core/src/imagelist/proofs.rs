//! 画像の並びの作り方と描き方の証明。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::{Grain, Share};
use sake_gdi32_core::surface::Depth;

use crate::imagelist::Blend;
use crate::imagelist::drawing::{Paint, Way, blend_kept, share_of, way_of};
use crate::imagelist::icons::{Cover, Dab, painted};
use crate::imagelist::making::shape_of;
use crate::pixels::{CLR_NONE, under};

/// 任意の印で、下の 8 ビットの外の印を断り、ILC_MASK だけがマスクの有無を決めること。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_flags() {
    let flags: u32 = kani::any();
    match shape_of(flags) {
        Err(_) => assert!(flags > 0xFF),
        Ok(None) => assert!(flags <= 0xFF && !matches!(flags & 0xFE, 0 | 4 | 8 | 0x10 | 0x18 | 0x20 | 0xFE)),
        Ok(Some((grain, masked))) => {
            assert!(flags <= 0xFF && masked == (flags & 1 != 0));
            assert_eq!(grain == Grain::Screen, flags & 0xFE == 0xFE);
            assert_eq!(grain == Grain::Section(Depth::Indexed4), matches!(flags & 0xFE, 0 | 4));
            assert_eq!(grain == Grain::Section(Depth::Rgb32), flags & 0xFE == 0x20);
        }
    }
}

/// 任意の印と背景の色で、マスクの無い並びはいつもそのまま写し、背景の色を使うのは、色があって ILD_TRANSPARENT も ILD_MASK も ILD_IMAGE も
/// 無いときだけであること。混ぜる割合が半分なのは ILD_BLEND50 だけのときであること。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_ways() {
    let (style, back): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(way_of(Paint { style, back }, None), Way::Whole);
    let clear = back == CLR_NONE || style & 1 != 0;
    let own = Hgdi(kani::any());
    match way_of(Paint { style, back }, Some(own)) {
        Way::Whole => assert!(style & 0x20 != 0 && style & 0x10 == 0),
        Way::MaskCopy(mask) => assert!(mask == own && style & 0x10 != 0 && !clear),
        Way::MaskOnly(mask) => assert!(mask == own && style & 0x10 != 0 && clear),
        Way::Clear(mask) => assert!(mask == own && style & 0x30 == 0 && clear),
        Way::Back(mask, color) => assert!(mask == own && style & 0x30 == 0 && !clear && color == under(back)),
    }
    assert_eq!(share_of(style) == Share::Half, style & 4 != 0 && style & 2 == 0);
}

/// 任意の覚えた色表と前の色と割合で、使う色表の前の色がいつも頼まれた色で (始めの黒は CLR_NONE)、色が同じなら割合を替えないこと。
#[kani::proof]
#[kani::unwind(1)]
fn imagelist_blend_kept() {
    let share = |half: bool| if half { Share::Half } else { Share::Quarter };
    let known = if kani::any() { Some(Blend { fore: kani::any(), share: share(kani::any()) }) } else { None };
    let (fore, asked) = (kani::any::<u32>(), share(kani::any()));
    let used = blend_kept(known, fore, asked);
    assert_eq!(used.map_or(CLR_NONE, |blend| blend.fore), fore);
    if known.map_or(CLR_NONE, |blend| blend.fore) == fore {
        assert_eq!(used, known);
    } else {
        assert_eq!(used, Some(Blend { fore, share: asked }));
    }
}

/// 上の 8 ビットの無い色の面は、透けない画素が色のまま、透ける画素が背景との排他的論理和 (二度で元に戻る)。
#[kani::proof]
#[kani::unwind(5)]
fn imagelist_icon_over() {
    let (color, back): ([u8; 4], [u8; 4]) = (kani::any(), kani::any());
    assert!(painted(Dab { color, cover: Cover::Solid, back }) == color);
    let mixed = painted(Dab { color, cover: Cover::Clear, back });
    assert!(painted(Dab { color: mixed, cover: Cover::Clear, back }) == color);
}
