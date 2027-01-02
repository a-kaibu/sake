//! プロセスの AppUserModelID (`SetCurrentProcessExplicitAppUserModelID` と `Get...`)。
//!
//! Windows 実機 (guest/appmodel.golden・x64appmodel.golden) で測った規則:
//! - 決めるのは 127 字まで。NULL と 128 字以上は `E_INVALIDARG`。空の文字列は決めていない状態にする。
//! - 決めていなければ、問い合わせは NULL を書いて `E_FAIL`。
//! - どちらも最後のエラーを変えない。

#[cfg(test)]
mod tests;

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Shell32Case;
use crate::shell::{Shell, give, guest, refused};
use crate::store::{E_FAIL, E_INVALIDARG, S_OK};

/// 決められる字数の上限。
const LONGEST: usize = 127;

/// `SetCurrentProcessExplicitAppUserModelID(ID)`。
///
/// # 契約
/// - 拒む: 読めない文字列
/// - 後: NULL と長すぎる ID は `E_INVALIDARG` で前の値のまま。他は覚えて `S_OK` @test(prop_a_set_id_reads_back)
///
/// # Errors
/// 読めない文字列。
pub fn set_app_user_model_id(state: &mut dyn Shell, (id,): (Va,)) -> Result<Answer, Halt> {
    if id.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let read = refuse_fault(guest(state).wide_string(id, LONGEST.saturating_add(1)), Shell32Case::UnreadableAppId)?;
    let Some(units) = read.filter(|units| units.len() <= LONGEST) else {
        return Ok(Answer::new(E_INVALIDARG));
    };
    state.known().app_id = (!units.is_empty()).then_some(units);
    Ok(Answer::new(S_OK))
}

/// `GetCurrentProcessExplicitAppUserModelID(出力先)`。
///
/// # 契約
/// - 拒む: NULL の出力先、書けない番地
/// - 後: 決めた ID はタスクのメモリに写して番地を書き `S_OK`、無ければ NULL を書いて `E_FAIL` @test(prop_a_set_id_reads_back)
///
/// # Errors
/// 上の拒むもの。
pub fn get_app_user_model_id(state: &mut dyn Shell, (out,): (WordOut,)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Err(refused(Shell32Case::NullAppIdOutput));
    }
    let Some(units) = state.known().app_id.clone() else {
        refuse_fault(guest(state).write(out.at(), &out.encoded(0)), Shell32Case::UnwritableOut)?;
        return Ok(Answer::new(E_FAIL));
    };
    let mut bytes = Vec::new();
    for unit in units.iter().chain([&0]) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    give(state, &bytes, out)?;
    Ok(Answer::new(S_OK))
}
