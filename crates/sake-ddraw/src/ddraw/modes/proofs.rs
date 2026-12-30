//! 表示モードの列挙の、旗・絞り込み・記述・呼び返しの深さの性質。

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

