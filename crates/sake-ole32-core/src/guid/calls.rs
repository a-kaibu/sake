//! GUID と文字列の関数 (`StringFromGUID2`・`StringFromCLSID`・`StringFromIID`・`IIDFromString`・`IsEqualGUID`)。
//!
//! 全て Windows 実機 (guest/guidtext.golden) で測った。COM を初期化していなくても働き、最後のエラーは変えない。
//! - 文字列は `{8-4-4-4-12}` の大文字の十六進で 38 字。StringFromGUID2 は終わりの 0 までの 39 字を書いて 39 を返し、入れ物の
//!   大きさが 39 より小さければ (負も) 何も書かずに 0。
//! - StringFromCLSID と StringFromIID は作業の割り当て器 (CoTaskMemAlloc) の 78 バイトのブロックへ書いて S_OK。
//! - IIDFromString は、NULL なら 0 の GUID を書いて S_OK、38 字でなければ何も書かずに E_INVALIDARG。38 字なら `{` で始まらなければ何も
//!   書かずに CO_E_IIDSTRING、`{` で始まれば CLSIDFromString と同じに部品ごとに読めたところまで書き ([`braced`])、正しい形なら
//!   S_OK で他は CO_E_IIDSTRING。ProgID は引かない。
//! - IsEqualGUID は 16 バイトの全てが同じなら TRUE。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{BRACED_LEN, Clsid, OPEN, TEXT_BYTES, TEXT_COUNT, TEXT_UNITS, braced, equality, holds_text, text_bytes};
use crate::cases::Ole32Case;

#[cfg(test)]
mod tests;

/// S_OK。
pub const S_OK: u32 = 0;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// CO_E_IIDSTRING。
const CO_E_IIDSTRING: u32 = 0x8004_01F4;

/// `at` の GUID を読む。読めない番地は扱わない。
pub(crate) fn read_guid(guest: &mut Guest<'_>, at: Va) -> Result<Clsid, Halt> {
    refuse_fault(guest.read::<16>(at), Ole32Case::UnreadableGuid)
}

/// `bytes` を出力先 `out` へ書いて `answer` を返す。
///
/// # Errors
///
/// 書けない出力先は扱わない。
pub fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8], answer: u32) -> Result<Answer, Halt> {
    refuse_fault(guest.write(out, bytes), Ole32Case::UnwritableOut)?;
    Ok(Answer::new(answer))
}

/// `StringFromGUID2(GUID, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない GUID、書けない入れ物は `Unsupported`
/// - 後: 大きさが 39 以上なら [`super::text_of`] を書いて 39、小さければ (負も) 何も書かず 0。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn string_from_guid2(mut guest: Guest<'_>, (id, out, capacity): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    if !holds_text(capacity.0.cast_signed()) {
        return Ok(Answer::new(0));
    }
    let id = read_guid(&mut guest, id)?;
    put(&mut guest, out, &text_bytes(&id), TEXT_COUNT)
}

/// `IIDFromString(文字列, GUID の出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先、読めない文字列は `Unsupported`
/// - 後: NULL は 0 の GUID と S_OK、38 単位でなければ何も書かず E_INVALIDARG、`{` で始まらなければ何も書かず CO_E_IIDSTRING、他は
///   [`braced`] の書く分と、正しい形なら S_OK で他は CO_E_IIDSTRING。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn iid_from_string(mut guest: Guest<'_>, (text, out): (Va, Va)) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return put(&mut guest, out, &[0; 16], S_OK);
    }
    // 39 単位までに終わりの 0 が無ければ、38 単位より長い。
    let text = refuse_fault(guest.wide_string(text, TEXT_UNITS), Ole32Case::UnreadableText)?;
    let Some(text) = text.filter(|text| text.len() == BRACED_LEN) else {
        return Ok(Answer::new(E_INVALIDARG));
    };
    if text.first() != Some(&OPEN) {
        return Ok(Answer::new(CO_E_IIDSTRING));
    }
    let read = braced(&text);
    let answer = if read.whole { S_OK } else { CO_E_IIDSTRING };
    put(&mut guest, out, read.id.get(..read.written).absent(Absent::PastEnd, &read.id), answer)
}

/// `IsEqualGUID(GUID, GUID)`。
///
/// # 契約
/// - 拒む: 読めない GUID は `Unsupported`
/// - 後: 16 バイトの全てが同じなら 1、他は 0。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn is_equal_guid(mut guest: Guest<'_>, (left, right): (Va, Va)) -> Result<Answer, Halt> {
    let left = read_guid(&mut guest, left)?;
    let right = read_guid(&mut guest, right)?;
    Ok(Answer::new(equality(&left, &right)))
}

/// 文字列のブロックを取った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filling {
    /// 文字列にする GUID。
    id: Clsid,
    /// ブロックの番地の出力先。
    out: WordOut,
}

/// `StringFromCLSID` と `StringFromIID(GUID, 文字列の出力先)`。
///
/// # 契約
/// - 拒む: 読めない GUID、取れないブロック、書けない出力先は `Unsupported`
/// - 後: CoTaskMemFree で返せる 78 バイトのブロックに [`super::text_of`] を書いて S_OK。最後のエラーは変えない @test(sake::guests guidtext::the_default_host_matches_windows)
pub struct AllocatedText;

impl Operation for AllocatedText {
    type Args = (Va, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = Allocate;
    type Next = Filling;

    fn start(mut guest: Self::State<'_>, (id, out): Self::Args) -> Result<Step<Allocate, Filling>, Halt> {
        let id = read_guid(&mut guest, id)?;
        Ok(Step::Ask(Allocate(vec![TEXT_BYTES]), Filling { id, out }))
    }

    fn resume(mut guest: Self::State<'_>, Filling { id, out }: Filling, blocks: Option<Vec<u32>>) -> Result<Step<Allocate, Filling>, Halt> {
        let Some(block) = blocks.and_then(|mut blocks| blocks.pop()) else { return Err(Halt::Refused(Ole32Case::HeapExhausted.into())) };
        refuse_fault(guest.write(Va::new(block), &text_bytes(&id)), Ole32Case::UnwritableOut)?;
        if out.at().get() == 0 {
            return Err(Halt::Refused(Ole32Case::NullOrUnwritableOut.into()));
        }
        refuse_fault(guest.write(out.at(), &out.encoded(block)), Ole32Case::NullOrUnwritableOut)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
