//! IUnknown の方法。

use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt};

use crate::References;

#[cfg(test)]
mod tests;

/// IUnknown の方法の借りる状態。
pub struct Counting<'a> {
    /// 参照の数を持つ物。
    pub objects: &'a mut dyn References,
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないか、数があふれる
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake_d2d1_core::unknown::tests::each_call_counts_one) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// # Errors
///
/// [`References::add_ref`] の断り。
pub fn add_ref(counting: Counting<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    counting.objects.add_ref(this.0).map(Answer::new)
}
