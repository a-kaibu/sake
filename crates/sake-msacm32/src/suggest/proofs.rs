//! 形式の勧めの証明。Windows 実機との照合は guest/acmedge.c の縦断試験。

use super::{Filled, Refusal, Source, Wish, compare, search};
use sake_msacm32_core::format::Fields;

/// どれかの求め。
fn any_wish() -> Wish {
    Wish { tag: kani::any(), channels: kani::any(), rate: kani::any(), bits: kani::any(), other: kani::any(), room: kani::any() }
}

/// 求めは、決めた欄が全て同じ形式にだけ合い、決めていない欄は見ない。比べて断るときは、違う欄より前の決めていない欄だけを、形式の値で書く。
#[kani::proof]
#[kani::unwind(1)]
fn acm_wish_fits() {
    let shape = Fields::new([kani::any(), kani::any(), kani::any(), kani::any()]);
    let wish = any_wish();
    let same = |own: u32, asked: Option<u32>| asked.is_none() || asked == Some(own);
    let expected = same(u32::from(shape.tag), wish.tag.map(u32::from))
        && same(u32::from(shape.channels), wish.channels.map(u32::from))
        && same(shape.rate, wish.rate)
        && same(u32::from(shape.bits), wish.bits.map(u32::from));
    assert_eq!(wish.fits(&shape), expected);
    assert_eq!(compare(&wish, &shape).is_ok(), expected);
    if let Err(Refusal { answer, filled }) = compare(&wish, &shape) {
        assert_eq!(answer, 512);
        assert!(filled.bits.is_none());
        let tagged = same(u32::from(shape.tag), wish.tag.map(u32::from));
        let counted = tagged && same(u32::from(shape.channels), wish.channels.map(u32::from));
        assert_eq!(filled.tag, (tagged && wish.tag.is_none()).then_some(shape.tag));
        assert_eq!(filled.channels, (counted && wish.channels.is_none()).then_some(shape.channels));
        assert_eq!(filled.rate, (counted && same(shape.rate, wish.rate) && wish.rate.is_none()).then_some(shape.rate));
    }
    let answer: u32 = kani::any();
    assert!(Refusal::new(answer) == Refusal { answer, filled: Filled::default() });
}

/// 後の駆動部が書いた欄はその値、書かない欄は前の駆動部の値のまま。
#[kani::proof]
#[kani::unwind(1)]
fn acm_filled_over() {
    let any = || Filled { tag: kani::any(), channels: kani::any(), rate: kani::any(), bits: kani::any() };
    let (after, before) = (any(), any());
    let both = after.over(before);
    assert_eq!(both.tag, if after.tag.is_some() { after.tag } else { before.tag });
    assert_eq!(both.channels, if after.channels.is_some() { after.channels } else { before.channels });
    assert_eq!(both.rate, if after.rate.is_some() { after.rate } else { before.rate });
    assert_eq!(both.bits, if after.bits.is_some() { after.bits } else { before.bits });
}

/// どの駆動部も扱わない元には、求めが何でも、何も書かずに断る。答えは、扱う駆動部の無い種類の求めと、足りない写す先の他は MMSYSERR_NODRIVER。
#[kani::proof]
#[kani::unwind(8)]
fn acm_foreign_source() {
    let wish = any_wish();
    let Err(Refusal { answer, filled }) = search(&Source::Foreign, &wish) else { panic!("勧めた") };
    assert!(filled == Filled::default());
    assert!(answer == 6 || (answer == 11 && wish.tag.is_some() && wish.room < 50) || (answer == 512 && wish.tag.is_some()));
}
