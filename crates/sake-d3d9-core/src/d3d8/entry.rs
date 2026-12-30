//! d3d8.dll の Direct3DCreate8。
//!
//! 実機 (guest/d3d8caps.golden): 受ける版は 120・220・221。最後のエラーはプロセスの初めの呼び出しだけが 0 にする。

#[cfg(test)]
mod tests;

use sake_winapi::args::Revision;
use sake_winapi::step::{Halt, Operation, Step};

use crate::common::entry::{Made, NewFactory, open, opened};

/// Direct3DCreate8 が受ける版か。
///
/// # 契約
/// - 後: 120・220・221 なら真 @test(tests::only_a_known_version_makes_a_factory) @test(sake::guests d3d8caps::the_default_host_matches_windows) @kani(d3d8_versions)
#[must_use]
pub const fn accepts(version: u32) -> bool {
    matches!(version, 120 | 220 | 221)
}

/// Direct3DCreate8。
pub struct Direct3dCreate8;

impl Operation for Direct3dCreate8 {
    type Args = (Revision,);
    type State<'a> = &'a mut bool;
    type Ask = NewFactory;
    type Next = Made;

    /// Direct3DCreate8。
    ///
    /// # 契約
    /// - 後: 受ける版なら参照 1 の新しい IDirect3D8、他は NULL。最後のエラーはプロセスの初めの呼び出しで 0 になり、後は変わらない @test(tests::only_a_known_version_makes_a_factory) @test(sake::guests d3d8caps::the_default_host_matches_windows)
    fn start(created: &mut bool, (version,): (Revision,)) -> Result<Step<NewFactory, Made>, Halt> {
        let first = !core::mem::replace(created, true);
        Ok(open(Made { first }, accepts(version.0)))
    }

    fn resume(_: &mut bool, made: Made, factory: u32) -> Result<Step<NewFactory, Made>, Halt> {
        Ok(opened(made, factory))
    }
}
