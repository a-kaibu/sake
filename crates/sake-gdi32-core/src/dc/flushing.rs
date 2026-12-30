//! `GdiFlush`。

use sake_winapi::step::{Answer, Halt};

use super::Dcs;


/// `GdiFlush`: 描画は関数の中で DIB のメモリへ書き終えているので、待つものは無く TRUE。
///
/// # Errors
///
/// 返さない。
pub fn gdi_flush(_: &mut dyn Dcs, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(1))
}
