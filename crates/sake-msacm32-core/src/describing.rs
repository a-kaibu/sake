//! 駆動部の説明 (acmDriverDetailsA/W) と形式の種類の説明 (acmFormatTagDetailsA/W)。足した駆動部は仕事の手順を頼む。決まりは
//! Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden・guest/acmuser.golden) で測った。
//!
//! 駆動部の説明の ANSI と UTF-16 の構造体は、語と HICON の後ろに同じ数の文字の欄が並ぶ。呼び手が cbStruct に書いた大きさまでを写す。

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::DriverDetailsAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE};
use crate::builtin::AcmDriver;
use crate::cases::Msacm32Case;
use crate::describe::Text;
use crate::describe::driver::{Head, details, size as room_of};
use crate::describe::tag::{Asked, Query, anywhere, bytes, of, query, size as full};
use crate::driven::{Call, Drive, Driven, Turn, put};
use crate::drivers;
use crate::host::local_part;
use crate::state::handles::{Handles, Pick};

#[cfg(test)]
mod tests;

/// 成功でない答え (MMSYSERR_ERROR)。
const ERROR: u32 = 1;
/// acmDriverDetailsW が成功と答える、最も小さい cbStruct (fdwSupport の終わり)。
const WIDE_LEAST: u32 = 28;
/// fdwDetails の、最も大きい形式を聞く旗。
const LARGEST: u32 = 2;

/// 説明の関数が借りる状態。
pub struct Described<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 開いたものと足したもの。
    pub handles: &'a mut Handles,
    /// 名前を直すコードページ。
    pub code_page: CodePage,
    /// 絵を持つ駆動部の HICON。
    pub icon: u32,
}

/// 説明 `told` の初めの `size` バイトを `out` へ写して、関数の値を返す。
///
/// # Errors
///
/// 書けない出力先は、扱わない使い方。
///
/// # 契約
/// - 後: MMSYSERR_NOERROR。UTF-16 で fdwSupport の終わりに満たなければ写した上で MMSYSERR_ERROR @test(prop_the_description_is_cut_to_the_callers_size) @test(sake::guests acmedge::the_default_host_matches_windows)
pub fn hand(guest: &mut Guest<'_>, out: Va, mut told: Vec<u8>, size: u32, kind: Text) -> Result<u32, Halt> {
    told.truncate(host_len(size));
    put(guest, out, &told)?;
    Ok(if kind == Text::Wide && size < WIDE_LEAST { ERROR } else { NOERROR })
}

/// `out` の cbStruct から、写すバイト数。四バイトに満たなければ `None`。
fn room(guest: &mut Guest<'_>, out: DriverDetailsAt, kind: Text) -> Result<Option<u32>, Halt> {
    let [given] = refuse_fault(guest.words::<1>(out.at()), Msacm32Case::UnreadableArgs)?;
    Ok((given >= 4).then_some(given.min(room_of(kind, out.width()))))
}

/// 値 `value` で終わる答え。`clears` なら最後のエラーを 0 にする。
const fn answer(clears: bool, value: u32) -> Result<Turn, Halt> {
    Ok(Step::Done(if clears { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) }))
}

/// acmDriverDetailsA。
///
/// # 契約
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない駆動部は MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、四バイトに満たない cbStruct は MMSYSERR_INVALPARAM。足した駆動部には聞く手順を頼み、他は [`hand`] の答え。開いた HACMDRIVER も受け取る @test(prop_the_descriptions_answer_for_any_handle) @test(sake::guests acmedge::the_default_host_matches_windows)
pub type DetailsA = Driven<DetailsCall<false>>;

/// acmDriverDetailsW。
///
/// # 契約
/// - 後: 知らない駆動部は MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、他は [`DetailsA`] と同じ @test(prop_the_descriptions_answer_for_any_handle) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
pub type DetailsW = Driven<DetailsCall<true>>;

/// [`DetailsA`] と [`DetailsW`] の中身。
pub enum DetailsCall<const WIDE: bool> {}

impl<const WIDE: bool> Call for DetailsCall<WIDE> {
    type State<'a> = Described<'a>;
    type Args = (AcmHandle, DriverDetailsAt, Flags);

    fn start(mut view: Described<'_>, (id, out, flags): Self::Args) -> Result<Turn, Halt> {
        let kind = if WIDE { Text::Wide } else { Text::Ansi };
        if out.at().get() == 0 && !WIDE {
            return answer(false, INVALPARAM);
        }
        let handles = view.handles;
        if out.at().get() != 0
            && let Some((whom, local)) = handles.own_named(id.0).map(|added| (added.whom, local_part(added.support)))
        {
            if flags.0 != 0 {
                return answer(false, INVALFLAG);
            }
            let Some(size) = room(&mut view.guest, out, kind)? else { return answer(false, INVALPARAM) };
            // 足せるのは 32 ビットのプログラムだけなので、駆動部へ聞くのは 32 ビットの呼び出しだけ。
            if out.width() == Word::Wide {
                return Err(Halt::Broken(sake_core::end::Broken::State("x64 の足した駆動部の説明")));
            }
            return Ok(Step::Ask(Drive(drivers::Operation::Details { whom, local, out: out.at().get(), size, kind }), ()));
        }
        let driver = handles.named(id.0);
        if WIDE {
            if driver.is_none() && handles.own_id(id.0).is_none() {
                return answer(false, INVALHANDLE);
            }
            if driver.is_none() || out.at().get() == 0 {
                return answer(false, INVALPARAM);
            }
        }
        let Some(driver) = driver else { return answer(false, INVALHANDLE) };
        if flags.0 != 0 {
            return answer(false, INVALFLAG);
        }
        built_in(&mut view.guest, (view.code_page, view.icon), driver, out, kind)
    }
}

/// Windows に入っている駆動部 `driver` の説明を写す。別のファイルの駆動部は最後のエラーを 0 にする。
fn built_in(guest: &mut Guest<'_>, (code_page, icon): (CodePage, u32), driver: &AcmDriver, out: DriverDetailsAt, kind: Text) -> Result<Turn, Halt> {
    let Some(size) = room(guest, out, kind)? else { return answer(false, INVALPARAM) };
    let told = details(code_page, driver, kind, Head { size, icon, width: out.width() }).ok_or(Halt::Refused(Msacm32Case::UnmeasuredText.into()))?;
    let value = hand(guest, out.at(), told, size, kind)?;
    answer(driver.is_codec(), value)
}

/// acmFormatTagDetailsA。
///
/// # 契約
/// - 後: NULL の出力先と小さい cbStruct は MMSYSERR_INVALPARAM、[`query`] の拒む旗はその答え、番号 0 の形式を聞けば MMSYSERR_INVALPARAM、知らない駆動部は MMSYSERR_INVALHANDLE。駆動部が NULL なら番号では聞けず (MMSYSERR_INVALHANDLE)、形式は PCM の変換を初めに探し、最も大きいものは全ての駆動部から選ぶ。扱う駆動部の無い形式は ACMERR_NOTPOSSIBLE で、最も大きいものだけは別の行。足した駆動部には聞く手順を頼み、他は語と名前を書いて MMSYSERR_NOERROR @test(prop_the_descriptions_answer_for_any_handle) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
pub type TagA = Driven<TagCall<false>>;

/// acmFormatTagDetailsW。
///
/// # 契約
/// - 後: [`TagA`] と同じで、名前は UTF-16 @test(prop_the_descriptions_answer_for_any_handle) @test(sake::guests acmadmin::the_default_host_matches_windows)
pub type TagW = Driven<TagCall<true>>;

/// [`TagA`] と [`TagW`] の中身。
pub enum TagCall<const WIDE: bool> {}

impl<const WIDE: bool> Call for TagCall<WIDE> {
    type State<'a> = Described<'a>;
    type Args = (AcmHandle, Va, Flags);

    fn start(mut view: Described<'_>, (handle, out, flags): Self::Args) -> Result<Turn, Halt> {
        let kind = if WIDE { Text::Wide } else { Text::Ansi };
        if out.get() == 0 {
            return answer(false, INVALPARAM);
        }
        let [given] = refuse_fault(view.guest.words::<1>(out), Msacm32Case::UnreadableArgs)?;
        if given < full(kind) {
            return answer(false, INVALPARAM);
        }
        let query = match query(flags.0) {
            Ok(query) => query,
            Err(value) => return answer(false, value),
        };
        let [index, tag] = refuse_fault(view.guest.words::<2>(out.wrapping_add(4)), Msacm32Case::UnreadableArgs)?;
        if query == Query::Tag && tag == 0 {
            return answer(false, INVALPARAM);
        }
        let handles = view.handles;
        let driver = handles.opened(handle.0);
        if driver.is_none() && (handle.0 != 0 || query == Query::Index) && !handles.opened_own.contains_key(&handle.0) {
            return answer(false, INVALHANDLE);
        }
        let first = !std::mem::replace(&mut handles.loaded, true);
        let pick = if handle.0 != 0 {
            handles.own_opened(handle.0).map(Pick::Own).absent(Absent::NotFound, Pick::Other)
        } else if flags.0 == LARGEST {
            handles.largest_describer(tag)
        } else {
            handles.describer(tag)
        };
        if let Pick::Own(whom) = pick {
            let operation = drivers::Operation::Tag { whom, index, tag, flags: flags.0, out: out.get(), kind, quiet: first };
            return Ok(Step::Ask(Drive(operation), ()));
        }
        let (row, clears) = if let Some(driver) = driver {
            let row = of(driver, query, Asked { index, tag });
            let used = (row.is_some() || query != Query::Tag) && driver.is_codec();
            (row, first || used)
        } else {
            (anywhere(query, tag), true)
        };
        let Some(row) = row else { return answer(clears, NOTPOSSIBLE) };
        let told = bytes(view.code_page, row, kind).ok_or(Halt::Refused(Msacm32Case::UnmeasuredText.into()))?;
        put(&mut view.guest, out.wrapping_add(4), &told)?;
        answer(clears, NOERROR)
    }
}
