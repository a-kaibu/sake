//! `ConvertStringSecurityDescriptorToSecurityDescriptor` の A 版と W 版。

use sake_winapi::alloc::Blocks;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Failure, convert};
use crate::cases::Advapi32Case;
use crate::sid::convert::{hand_over, memory};

/// 読む文字列の上限 (終わりの 0 を含む文字数)。
const LONGEST: usize = 65536;
/// 受け付ける版 (SDDL_REVISION_1)。
const REVISION_1: u32 = 1;

/// 引数: 文字列、版、記述子の受け取り先、大きさの受け取り先 (NULL でもよい)。
pub type Arguments = (Va, Number, WordOut, Va);

fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 読んだ文字列 `units` の記述子を新しいブロックで渡す。
fn hand_descriptor(machine: &mut dyn Blocks, units: &[u16], out: WordOut, size: Va) -> Result<Answer, Halt> {
    let bytes = match convert(units) {
        Ok(bytes) => bytes,
        Err(Failure::Windows(error)) => {
            if size.get() != 0 {
                memory(machine).write(size, &0_u32.to_le_bytes())?;
            }
            return Ok(Answer::fail(error, 0));
        }
        Err(Failure::Unmeasured) => return Err(refused(Advapi32Case::SddlForm)),
    };
    let length = u32::try_from(bytes.len()).map_err(|_| refused(Advapi32Case::SddlForm))?;
    let answer = hand_over(machine, &bytes, out)?;
    if size.get() != 0 {
        memory(machine).write(size, &length.to_le_bytes())?;
    }
    Ok(answer)
}

/// 引数の確かめ。通れば `None`。
const fn rejected((text, revision, out, _): Arguments) -> Option<Answer> {
    if text.get() == 0 || out.at().get() == 0 {
        Some(Answer::fail(WinError::INVALID_PARAMETER, 0))
    } else if revision.0 != REVISION_1 {
        Some(Answer::fail(WinError::UNKNOWN_REVISION, 0))
    } else {
        None
    }
}

/// `ConvertStringSecurityDescriptorToSecurityDescriptorA`。
///
/// # 契約
/// - 拒む: 長過ぎるか ASCII の外の字のある文字列、測っていない形、ヒープが尽きたもの
/// - 後: NULL の文字列か受け取り先は 87、版が 1 でなければ 1305。成れば記述子のブロックと大きさを渡して TRUE、読めない文字列は大きさに 0 を書いて失敗の番号で FALSE
///   @test(sake::guests sddlconv::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn convert_string_security_descriptor_a(machine: &mut dyn Blocks, args: Arguments) -> Result<Answer, Halt> {
    if let Some(answer) = rejected(args) {
        return Ok(answer);
    }
    let (text, _, out, size) = args;
    let bytes = memory(machine).c_string(text, LONGEST)?.ok_or_else(|| refused(Advapi32Case::SddlForm))?;
    if !bytes.is_ascii() {
        return Err(refused(Advapi32Case::SddlForm));
    }
    let units: Vec<u16> = bytes.iter().copied().map(u16::from).collect();
    hand_descriptor(machine, &units, out, size)
}

/// `ConvertStringSecurityDescriptorToSecurityDescriptorW`。
///
/// # 契約
/// - 拒む: 長過ぎる文字列、測っていない形、ヒープが尽きたもの
/// - 後: [`convert_string_security_descriptor_a`] と同じ @test(sake::guests sddlconv::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn convert_string_security_descriptor_w(machine: &mut dyn Blocks, args: Arguments) -> Result<Answer, Halt> {
    if let Some(answer) = rejected(args) {
        return Ok(answer);
    }
    let (text, _, out, size) = args;
    let units = memory(machine).wide_string(text, LONGEST)?.ok_or_else(|| refused(Advapi32Case::SddlForm))?;
    hand_descriptor(machine, &units, out, size)
}

#[cfg(test)]
mod tests;
