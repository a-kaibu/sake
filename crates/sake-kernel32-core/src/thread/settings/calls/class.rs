//! プロセスの優先度の種類 (kernel32 の `SetPriorityClass`・`GetPriorityClass`)。
//!
//! sake のスレッドの進め方は種類で変わらないので、種類は覚えて答え、プロセスの一覧の写しに見せるだけ。
//!
//! 測った規則 (guest/procthr.golden の priority と background):
//! - 種類のビットを二つ以上渡せば、最も低い種類になる。種類のビットが一つでもあれば、知らないビットは見ない。
//! - 種類の確かめはハンドルの確かめより先。
//! - 背景の処理の始まりと終わりは、その旗だけを渡したときだけ。始めれば種類は NORMAL になる。

use sake_winapi::args::{Handle, PriorityNumber};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Owners, QUERY_ANY, SET_INFORMATION, refused};
use crate::thread::access::{granted, own_access};
use crate::thread::class::{BACKGROUND_BEGIN, BACKGROUND_END, Class};
use crate::word::{FALSE, TRUE};

/// 呼んだプロセス自身をハンドル `process` が指し、`right` の権利を持つか。
fn own(state: &dyn Owners, process: Handle, right: u32) -> Result<Result<(), WinError>, Halt> {
    Ok(own_access(process, state.object(process)).map_err(refused)?.and_then(|held| granted(held, right)))
}

/// `SetPriorityClass(プロセス, 種類)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは扱わない使い方
/// - 後: [`crate::thread::settings::Settings::classify`] が受ければ TRUE で最後のエラーは変えない。種類でない値は (使えないハンドルでも) ERROR_INVALID_PARAMETER、使えないハンドルと権利の無いハンドル、背景の処理の状態に合わない旗はそのエラーで FALSE @test(a_class_is_read_back) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_priority_class(state: &mut dyn Owners, (process, asked): (Handle, PriorityNumber)) -> Result<Answer, Halt> {
    if asked.0 != BACKGROUND_BEGIN && asked.0 != BACKGROUND_END && Class::of(asked.0).is_none() {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if let Err(error) = own(state, process, SET_INFORMATION)? {
        return Ok(Answer::fail(error, FALSE));
    }
    let elevated = state.elevated();
    Ok(match state.settings().classify(asked.0, elevated) {
        Ok(()) => Answer::new(TRUE),
        Err(error) => Answer::fail(error, FALSE),
    })
}

/// `GetPriorityClass(プロセス)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは扱わない使い方
/// - 後: 種類の値で、最後のエラーは変えない。使えないハンドルと権利の無いハンドルはそのエラーで 0 @test(a_class_is_read_back) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_priority_class(state: &mut dyn Owners, (process,): (Handle,)) -> Result<Answer, Halt> {
    Ok(match own(state, process, QUERY_ANY)? {
        Ok(()) => Answer::new(state.settings().class.bit()),
        Err(error) => Answer::fail(error, 0),
    })
}
