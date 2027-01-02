//! SID と文字の間の関数 (advapi32 の `ConvertSidToStringSidA/W`・`ConvertStringSidToSidA/W`)。文字の決まりは [`super::text`]。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::{self, CodePage};
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Psid;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::REVISION;
use super::memory::read_valid;
use super::text::{Parsed, parse, text_of};
use crate::cases::Advapi32Case;

/// 読む文字の数の上限 (部分は 2 文字以上なので、収まる文字の部分の数は 255 を超えない)。
const LONGEST: usize = 512;

/// 文字を読み、ブロックを渡す関数の借りるもの。
pub struct Naming<'a> {
    /// 呼んだプログラムのメモリとヒープ。
    pub machine: &'a mut dyn Blocks,
    /// 機械の ANSI コードページ。
    pub code_page: CodePage,
}

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 呼んだプログラムのメモリ。
pub(crate) fn memory(machine: &mut dyn Blocks) -> Guest<'_> {
    let process = machine.process();
    Guest::new(machine, process)
}

/// `bytes` を新しいヒープのブロックに置いた番地。
///
/// # 契約
/// - 拒む: ヒープが尽きたもの
/// - 後: ブロックの大きさは `bytes` の長さ @test(a_sid_goes_through_its_text)
pub(super) fn placed(machine: &mut dyn Blocks, bytes: &[u8]) -> Result<u32, Halt> {
    let size = u32::try_from(bytes.len()).map_err(|_| refused(Advapi32Case::HeapExhausted))?;
    let block = machine.take(size, false)?.ok_or_else(|| refused(Advapi32Case::HeapExhausted))?;
    refuse_fault(memory(machine).write(Va::new(block), bytes), Advapi32Case::UnwritableReceiver)?;
    Ok(block)
}

/// `bytes` をヒープの新しいブロックに置いて、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: ヒープが尽きたもの。`out` に触れなければ `Fault`
/// - 後: TRUE を返して最後のエラーを 0 にする @test(a_sid_goes_through_its_text)
pub(crate) fn hand_over(machine: &mut dyn Blocks, bytes: &[u8], out: WordOut) -> Result<Answer, Halt> {
    let block = placed(machine, bytes)?;
    memory(machine).write(out.at(), &out.encoded(block))?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// SID の文字 (文字の幅を決める前)。
///
/// # 契約
/// - 後: 文字。SID か `out` が NULL なら ERROR_INVALID_PARAMETER、読めないか正しくないか版が 1 でない SID なら ERROR_INVALID_SID の
///   FALSE の答え @test(bad_sids_have_no_text)
fn sid_text(machine: &mut dyn Blocks, sid: Psid, out: WordOut) -> Result<Result<String, Answer>, Halt> {
    if sid.0 == 0 || out.at().get() == 0 {
        return Ok(Err(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }
    // IsValidSid は版の下の 4 ビットだけを見るが、ここは 1 だけを受け付ける (guest/sidtext.golden の revision17)。
    Ok(match read_valid(&mut memory(machine), sid)? {
        Some(bytes) if bytes.first() == Some(&REVISION) => Ok(text_of(&bytes)),
        Some(_) | None => Err(Answer::fail(WinError::INVALID_SID, 0)),
    })
}

/// 読んだ文字 `units` を SID にして `out` へ渡す。
///
/// # 契約
/// - 拒む: ヒープが尽きたもの。`out` に触れなければ `Fault`
/// - 後: [`parse`] の SID のブロックを渡す。`Refused` は触れずに、`Cleared` は NULL を書いて、ERROR_INVALID_SID で FALSE @test(bad_texts_have_no_sid)
fn sid_from(machine: &mut dyn Blocks, units: &[u16], out: WordOut) -> Result<Answer, Halt> {
    match parse(units) {
        Parsed::Sid(bytes) => return hand_over(machine, &bytes, out),
        Parsed::Cleared => memory(machine).write(out.at(), &out.encoded(0))?,
        Parsed::Refused => {}
    }
    Ok(Answer::fail(WinError::INVALID_SID, 0))
}

/// `ConvertSidToStringSidA(SID, 文字の出力先)`。
///
/// # 契約
/// - 拒む: ヒープが尽きたもの。書けない出力先は `Fault`
/// - 後: SID の文字と終わりの 0 を新しいブロックに置いて渡す。NULL は ERROR_INVALID_PARAMETER、正しくない SID は ERROR_INVALID_SID で FALSE
///   @test(a_sid_goes_through_its_text) @test(bad_sids_have_no_text) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn convert_sid_to_string_sid_a(Naming { machine, .. }: Naming<'_>, (sid, out): (Psid, WordOut)) -> Result<Answer, Halt> {
    match sid_text(machine, sid, out)? {
        Ok(text) => hand_over(machine, &[text.as_bytes(), &[0]].concat(), out),
        Err(answer) => Ok(answer),
    }
}

/// `ConvertSidToStringSidW(SID, 文字の出力先)`。
///
/// # 契約
/// - 拒む: [`convert_sid_to_string_sid_a`] と同じ
/// - 後: [`convert_sid_to_string_sid_a`] の文字を UTF-16 で渡す @test(a_sid_goes_through_its_text) @test(bad_sids_have_no_text) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn convert_sid_to_string_sid_w(Naming { machine, .. }: Naming<'_>, (sid, out): (Psid, WordOut)) -> Result<Answer, Halt> {
    match sid_text(machine, sid, out)? {
        Ok(text) => hand_over(machine, &text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>(), out),
        Err(answer) => Ok(answer),
    }
}

/// `ConvertStringSidToSidA(文字, SID の出力先)`。
///
/// # 契約
/// - 拒む: 512 文字を超える文字と、コードページで読めない文字と、ヒープが尽きたもの。触れられない番地は `Fault`
/// - 後: NULL の引数は ERROR_INVALID_PARAMETER で FALSE。他は読んだ SID のブロックを渡すか、ERROR_INVALID_SID で FALSE @test(a_sid_goes_through_its_text) @test(bad_texts_have_no_sid) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn convert_string_sid_to_sid_a(Naming { machine, code_page }: Naming<'_>, (text, out): (Va, WordOut)) -> Result<Answer, Halt> {
    if text.get() == 0 || out.at().get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let bytes = memory(machine).c_string(text, LONGEST)?.ok_or_else(|| refused(Advapi32Case::SidTextOver512))?;
    let units = codepage::wide(&bytes, code_page).ok_or_else(|| refused(Advapi32Case::UnreadableName))?;
    sid_from(machine, &units, out)
}

/// `ConvertStringSidToSidW(文字, SID の出力先)`。
///
/// # 契約
/// - 拒む: 512 文字を超える文字と、ヒープが尽きたもの。触れられない番地は `Fault`
/// - 後: [`convert_string_sid_to_sid_a`] と同じ @test(a_sid_goes_through_its_text) @test(bad_texts_have_no_sid) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn convert_string_sid_to_sid_w(Naming { machine, .. }: Naming<'_>, (text, out): (Va, WordOut)) -> Result<Answer, Halt> {
    if text.get() == 0 || out.at().get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let units = memory(machine).wide_string(text, LONGEST)?.ok_or_else(|| refused(Advapi32Case::SidTextOver512))?;
    sid_from(machine, &units, out)
}
