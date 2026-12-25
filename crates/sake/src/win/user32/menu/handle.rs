//! メニューのハンドルの番号。どれも 0 にならず、前に返した番号を使い回さない。

use core::num::NonZeroU32;

/// 最初のハンドル (ウィンドウ・アイコン・カーソル・アクセラレータの並びと重ならない奇数)。
const FIRST_MENU: NonZeroU32 = NonZeroU32::MIN.saturating_add(0x0007_0000);
/// ハンドルの間隔。
const STEP: u32 = 2;

/// 次に返すハンドルの控え `next` (0 はまだ返していない) から決まる、新しいハンドルと次の控え。
///
/// # 契約
/// - 拒む: 次の控えが 32 ビットに収まらなければ `None`
/// - 後: 初めは FIRST_MENU、後は控えそのもの。次の控えは返すハンドルより STEP 大きい @kani(menu_handles_never_repeat)
///
/// 篩型で絞らない: 控えはどの値でも (あふれは拒む)
#[flux_rs::spec(fn(u32) -> Option<(NonZeroU32, u32)>)]
pub(super) const fn minted(next: u32) -> Option<(NonZeroU32, u32)> {
    let handle = match NonZeroU32::new(next) {
        Some(next) => next,
        None => FIRST_MENU,
    };
    match handle.get().checked_add(STEP) {
        Some(next) => Some((handle, next)),
        None => None,
    }
}
