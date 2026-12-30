//! 失われた装置の方法の答え。
//!
//! 規則は [`sake_d3d9_core::d3d9::reset`]。

use kome::ProcessId;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::DllState;
use sake::win::leaf::Loans;
use sake::win::state;
use sake_d3d9_core::d3d9::reset::{WhileLost, while_lost};

use super::cases::D3d9Case;
use super::D3d9;

/// 失われた装置の物の方法 `method` を呼んだときの答え。処理をそのまま動かすなら `None`。
///
/// # 契約
/// - 拒む: 状態を渡されていないか、失われた装置の、振る舞いを測っていない方法なら `End`
/// - 後: 第一引数のオブジェクトの装置が失われていなければ `None`、失われていれば [`while_lost`] の答え @test(sake::guests d3d9reset::the_default_host_matches_windows)
pub(super) fn gate(loans: &mut Loans<'_>, process: ProcessId, method: &'static str, args: &[u32]) -> Result<Option<u32>, End> {
    let (d3d, _, _) = <D3d9 as DllState>::lend(loans, process).ok_or(state("状態を渡されていない葉の DLL"))?;
    if !args.first().is_some_and(|this| d3d.lost(*this)) {
        return Ok(None);
    }
    match while_lost(method).ok_or(unsupported(method, D3d9Case::DeviceLost))? {
        WhileLost::Runs => Ok(None),
        WhileLost::Answers(answer) => Ok(Some(answer)),
    }
}
