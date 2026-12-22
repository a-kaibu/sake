//! 表示モードの列挙の、旗・絞り込み・記述・呼び返しの深さの性質。範囲は docs/proofs.tsv。

/// 次のモードは、大きさの合う番号のうち `from` 以上で最も小さい (guest/ddvideo.golden の絞り込み)。全ての大きさと番号。
#[kani::proof]
#[kani::unwind(28)]
fn ddraw_next_mode() {
    let size: Option<(u32, u32)> = if kani::any() { Some((kani::any(), kani::any())) } else { None };
    let from: usize = kani::any();
    let other: usize = kani::any();
    let refresh = super::Refresh::Unasked;
    let fits = |at: usize| super::MODES.get(at).is_some_and(|(width, height, _)| size.is_none_or(|size| size == (*width, *height)));
    match super::next_mode(refresh, size, from) {
        Some((at, _)) => {
            assert!(at >= from && fits(at));
            assert!(other < from || other >= at || !fits(other));
        }
        None => assert!(other < from || !fits(other)),
    }
}

/// EnumDisplayModes の旗: 任意の旗で、測った 0 から 3 だけを受け、レートを渡すかは DDEDM_REFRESHRATES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mode_flags() {
    use super::Refresh;
    let flags: u32 = kani::any();
    match Refresh::of_flags(flags) {
        Some(Refresh::Each) => assert!(flags < 4 && flags & 1 == 1),
        Some(Refresh::Unasked) => assert!(flags < 4 && flags & 1 == 0),
        None => assert!(flags >= 4),
    }
}

/// EnumDisplayModes の呼び返しの深さ: どちらの形の記述でも、枠・記述・引数二つと戻り先の和が、実機で測った深さになる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_callback_depth() {
    use super::super::query::DescForm;
    let (form, depth) = if kani::any() { (DescForm::First, 0x280) } else { (DescForm::Second, 0x1c0) };
    assert_eq!(form.frame() + form.size() + 12, depth);
    assert_eq!(form.frame() % 4, 0);
}

/// モードの記述の語: 任意の縦横と周波数で、縦横・行のバイト数・周波数・深さが実機の位置にあり、どの語も短い形 (0x6c) に収まり、
/// 二つの形の違いは大きさの語だけ。
#[kani::proof]
#[kani::unwind(13)]
fn ddraw_mode_words() {
    use super::super::query::{DescForm, mode_words};
    let (width, height, rate): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let second = mode_words((width, height, 32), rate, DescForm::Second);
    let first = mode_words((width, height, 32), rate, DescForm::First);
    assert_eq!((second[0], first[0]), ((0, 0x7c), (0, 0x6c)));
    assert_eq!((second[2], second[3], second[4], second[5]), ((8, height), (12, width), (16, width.wrapping_mul(4)), (24, rate)));
    assert_eq!(second[8], (0x54, 32));
    for index in 1..second.len() {
        assert_eq!(second[index], first[index]);
        assert!(second[index - 1].0 + 4 <= second[index].0 && second[index].0 + 4 <= 0x6c);
    }
}
