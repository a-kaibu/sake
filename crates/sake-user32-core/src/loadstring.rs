//! `LoadStringA` と `LoadStringW` の、受け取り先への写し。資源の探索は DLL に頼む。
//!
//! Windows 実機の guest/loadstr.golden。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;
use sake_winapi::encoding::{Encoding, Letters};
use core::num::NonZeroU32;

use sake_core::end::Case;
use sake_kernel32_core::codepage::{CodePage, ansi};
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{DataLength, Hinstance, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::User32Case;

/// 照会の関数が借りる状態。
pub struct View<'a> {
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// モジュールの文字列の資源を尋ねる。
#[derive(Clone, Copy, Debug)]
pub struct Text {
    /// `LoadStringW` の探し方か (塊の 16 個すべての境界を確かめる)。
    pub encoding: Encoding,
    /// モジュール (NULL は実行ファイル)。
    pub instance: u32,
    /// 文字列の番号。
    pub id: u32,
}

impl Ask for Text {
    /// 塊が無ければ `None`、在る塊の空きは空。
    type Reply = Option<Vec<u16>>;
}

/// 文字列を写す受け取り先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Receiver {
    buffer: Va,
    room: u32,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 実際に写すコード単位数。長さの単位はバイトではなく、終端のための 1 単位を空ける。
///
/// # 契約
/// - 後: `len` と `room - 1` の小さい方 @kani(user_load_string_w_count) @test(a_wide_string_is_cut_to_the_room)
#[must_use]
pub fn wide_count(len: usize, room: NonZeroU32) -> u32 {
    u32::clamped(len).min(room.get().saturating_sub(1))
}

/// UTF-16LE の出力と終端のバイトと、終端を除く個数。一つの範囲として書くので、書けない所があれば何も書かない
/// (宣言された空き領域には触れない)。
///
/// # 契約
/// - 後: `wide_count` 個の単位と終端 0 の UTF-16LE のバイトと、終端を除く個数 @test(a_wide_string_is_cut_to_the_room)
#[must_use]
pub fn wide_bytes(units: &[u16], room: NonZeroU32) -> (Vec<u8>, u32) {
    let count = wide_count(units.len(), room);
    let mut bytes: Vec<u8> = units.iter().take(usize::clamped(count)).flat_map(|unit| unit.to_le_bytes()).collect();
    bytes.extend_from_slice(&[0, 0]);
    (bytes, count)
}

/// `LoadStringA` と `LoadStringW` (`L`)。
///
/// # 契約
/// - 拒む: 負の長さ、W の長さ 0、A の長さ 0 で無いか空の文字列、ANSI にできない文字、932 で ASCII でない文字列の切り詰め、書けない受け取り先は止まる
/// - 後: 長さ - 1 までと 0 を書き、書いた個数 (0 を除く) を返す。A の長さ 0 は何も書かずに -1。塊が無ければ 0 を書いて 0 と ERROR_RESOURCE_NAME_NOT_FOUND @test(a_string_is_copied_to_the_room) @test(a_wide_string_is_cut_to_the_room) @test(sake::guests loadstr::the_default_host_matches_windows) @test(sake::loadstrw loadstrw::buffered_results_match_pinned_kikizake_observations)
pub struct LoadString<L>(PhantomData<L>);

impl<L: Letters> Operation for LoadString<L> {
    type Args = (Hinstance, Number, Va, DataLength);
    type State<'a> = View<'a>;
    type Ask = Text;
    type Next = Receiver;

    fn start(_: View<'_>, (instance, id, buffer, size): (Hinstance, Number, Va, DataLength)) -> Result<Step<Text, Receiver>, Halt> {
        let room = u32::try_from(size.0.cast_signed()).map_err(|_| refused(User32Case::NegativeLength))?;
        if L::ENCODING == Encoding::Wide && room == 0 {
            return Err(refused(User32Case::ZeroLengthPointerReturn));
        }
        Ok(Step::Ask(Text { encoding: L::ENCODING, instance: instance.0, id: id.0 }, Receiver { buffer, room }))
    }

    fn resume(mut state: View<'_>, Receiver { buffer, room }: Receiver, text: Option<Vec<u16>>) -> Result<Step<Text, Receiver>, Halt> {
        let Some(room) = NonZeroU32::new(room) else {
            return match text {
                Some(text) if !text.is_empty() => Ok(Step::Done(Answer::new(u32::MAX))),
                _ => Err(refused(User32Case::ZeroLengthMissingString)),
            };
        };
        let units = text.as_deref().absent_default(Absent::Unset);
        let (bytes, count) = if L::ENCODING == Encoding::Wide {
            wide_bytes(units, room)
        } else {
            let bytes = ansi(units, state.code_page).ok_or(refused(User32Case::CharNotAnsi))?;
            let keep = usize::clamped(room.get().saturating_sub(1)).min(bytes.len());
            if keep < bytes.len() && state.code_page == CodePage::Japanese && !units.iter().all(|unit| *unit < 0x80) {
                return Err(refused(User32Case::TruncateNonAscii932));
            }
            let mut written = bytes.get(..keep).absent_default(Absent::PastEnd).to_vec();
            written.push(0);
            (written, u32::try_from(keep).map_err(|_| refused(User32Case::StringOver4GiB))?)
        };
        refuse_fault(state.guest.write(buffer, &bytes), User32Case::UnwritableReceiver)?;
        Ok(Step::Done(match text {
            None => Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0),
            Some(_) => Answer::new(count),
        }))
    }
}
