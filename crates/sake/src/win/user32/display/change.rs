//! 画面の設定の切り替え: ChangeDisplaySettingsA。
//!
//! 試し (CDS_TEST) は画面を変えずに、番号の順の設定 ([`super::SIZES`] と [`super::DEPTHS`]、周波数 [`FREQUENCY`]) にあるかだけを
//! 答える (guest/cdstest.golden の Windows 実機)。dmFields に無い縦横は今の設定、無い深さと周波数はどれでもよい。24 ビットは 32 ビットの
//! 設定を指す。Windows は dmSize の分だけ DEVMODEA を読む: dmFields まで届かなければ何も求めないので成功、届いて縦横の全てに
//! 届かなければ求めた縦横が 0 になって DISP_CHANGE_BADMODE。周波数の 1 (装置の既定) は今の周波数と同じ。8・16 ビットを求めた試しは
//! 答えに関わらず最後のエラーを ERROR_NO_MORE_FILES にし、他の試しは最後のエラーを変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::args::Flags;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::display::{DEPTHS, DM_BITS, DM_SIZE, SIZES};
use crate::win::gdi32::windowed::refresh::FREQUENCY;

/// CDS_TEST。
const CDS_TEST: u32 = 2;
/// 測った試しの旗: CDS_TEST だけ、CDS_FULLSCREEN (4) との組、意味の無い最上位のビットとの組。どれも同じ答え。
const TESTS: [u32; 3] = [2, 6, 0x8000_0002];
/// 答え: 成功 (DISP_CHANGE_SUCCESSFUL) と、無い設定 (DISP_CHANGE_BADMODE)。
const SUCCESSFUL: i32 = 0;
const BAD_MODE: i32 = -2;
/// dmFields の旗: dmBitsPerPel・dmPelsWidth・dmPelsHeight・dmDisplayFlags・dmDisplayFrequency。
const FIELD_BITS: u32 = 0x0004_0000;
const FIELD_WIDTH: u32 = 0x0008_0000;
const FIELD_HEIGHT: u32 = 0x0010_0000;
const FIELD_FLAGS: u32 = 0x0020_0000;
const FIELD_FREQUENCY: u32 = 0x0040_0000;
const FIELD_PLACE: u32 = FIELD_WIDTH | FIELD_HEIGHT;
/// 画面の答えに効かないと測った旗: プリンタの DM_ORIENTATION と、意味の無い最上位のビット。
const FIELDS_IDLE: u32 = 0x8000_0001;
const FIELDS_KNOWN: u32 = FIELDS_IDLE | FIELD_BITS | FIELD_PLACE | FIELD_FLAGS | FIELD_FREQUENCY;
/// dmDisplayFrequency の装置の既定。
const DEFAULT_FREQUENCY: u32 = 1;
/// dmFields に届かない dmSize の最大と、全ての欄に届く dmSize の最小と、測った最大。
const SIZE_WITHOUT_FIELDS: u32 = 0x26;
const SIZE_WHOLE: u32 = 0x7C;
const SIZE_MOST: u32 = 0xF000;

/// DEVMODEA から読む欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Asked {
    /// dmSize。
    pub(in crate::win::user32) size: u32,
    /// dmFields。
    pub(in crate::win::user32) fields: u32,
    /// dmBitsPerPel。
    pub(in crate::win::user32) bits: u32,
    /// dmPelsWidth と dmPelsHeight。
    pub(in crate::win::user32) place: (u32, u32),
    /// dmDisplayFlags。
    pub(in crate::win::user32) flags: u32,
    /// dmDisplayFrequency。
    pub(in crate::win::user32) frequency: u32,
}

/// 今の画面が `now` の大きさのとき、求めた設定があるか。
///
/// # 契約
/// - 拒む: 測った最大より大きい dmSize、欄の途中までの dmSize で縦横の両方を求めないもの、測っていない dmFields の旗、0 でない dmDisplayFlags なら、その場合 @kani(user_display_asked)
/// - 後: dmFields に届かない dmSize なら真。欄の途中までの dmSize なら偽。それ以外は、求めた欄の全てに合う設定が番号の順の設定にあるか @kani(user_display_asked) @test(sake::guests cdstest::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの構造の欄はどの値でも (照らすだけ)
pub(in crate::win::user32) fn available(asked: Asked, now: (u32, u32)) -> Result<bool, User32Case> {
    let has = |field: u32| asked.fields & field != 0;
    if asked.size <= SIZE_WITHOUT_FIELDS {
        return Ok(true);
    }
    if asked.size > SIZE_MOST {
        return Err(User32Case::DevModeOverMeasured);
    }
    if asked.size < SIZE_WHOLE {
        return if asked.fields & FIELD_PLACE == FIELD_PLACE { Ok(false) } else { Err(User32Case::DevModeCutShort) };
    }
    if asked.fields & !FIELDS_KNOWN != 0 || (has(FIELD_FLAGS) && asked.flags != 0) {
        return Err(User32Case::OtherDevModeFields);
    }
    let width = if has(FIELD_WIDTH) { asked.place.0 } else { now.0 };
    let height = if has(FIELD_HEIGHT) { asked.place.1 } else { now.1 };
    let depth = if asked.bits == 24 { 32 } else { asked.bits };
    let deep = !has(FIELD_BITS) || DEPTHS.contains(&depth);
    let refreshed = !has(FIELD_FREQUENCY) || matches!(asked.frequency, DEFAULT_FREQUENCY | FREQUENCY);
    Ok(deep && refreshed && SIZES.contains(&(width, height)))
}

/// `ChangeDisplaySettingsA(DEVMODEA, 旗)`。
///
/// # 契約
/// - 拒む: CDS_TEST の無い旗は [`super::switch::switch`] の拒む形、有る旗は [`TESTS`] の他、[`available`] の拒む形なら `End`。DEVMODEA を読めなければ access violation
/// - 後: CDS_TEST の無い旗は [`super::switch::switch`]。有る旗は画面を変えない。NULL なら成功。[`available`] なら DISP_CHANGE_SUCCESSFUL、無ければ DISP_CHANGE_BADMODE。8・16 ビットを求めたら最後のエラーは ERROR_NO_MORE_FILES、他は変えない @test(sake::guests cdstest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DEVMODEA を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Flags)) -> Result<Reply, End>)]
pub(super) fn change_display_settings_a(ctx: &mut Ctx<'_, '_, User>, (devmode, flags): (Va, Flags)) -> Result<Reply, End> {
    const API: &str = "ChangeDisplaySettingsA";
    if flags.0 & CDS_TEST == 0 {
        return super::switch::switch(ctx, (devmode.get(), flags.0));
    }
    if !TESTS.contains(&flags.0) {
        return Err(unsupported(API, User32Case::DisplayChangeFlags));
    }
    let answer = |result: i32| Ok(Reply::Return(result.cast_unsigned()));
    if devmode.get() == 0 {
        return answer(SUCCESSFUL);
    }
    let base = devmode;
    // dmSize の語の上の半分は dmDriverExtra で、答えを変えない。
    let [sizes, fields] = match ctx.read_or_raise::<[u32; 2]>(base.wrapping_add(DM_SIZE))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let [bits, width, height, display, frequency] = match ctx.read_or_raise::<[u32; 5]>(base.wrapping_add(DM_BITS))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let asked = Asked { size: sizes & 0xFFFF, fields, bits, place: (width, height), flags: display, frequency };
    let (width, height) = ctx.dll().desktop.screen().size();
    let now = (width.cast_unsigned(), height.cast_unsigned());
    let there = available(asked, now).map_err(|case| unsupported(API, case))?;
    let result = if there { SUCCESSFUL } else { BAD_MODE };
    if asked.size >= SIZE_WHOLE && fields & FIELD_BITS != 0 && matches!(bits, 8 | 16) {
        return ctx.fail(WinError::NO_MORE_FILES, result.cast_unsigned());
    }
    answer(result)
}
