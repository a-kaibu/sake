//! d3d9.dll の Direct3DCreate9。
//!
//! 実機 (guest/d3d9caps.golden): 初めて拒んだときと初めて受けたときだけ、最後のエラーを 0 にする。

use sake_winapi::args::Revision;
use sake_winapi::step::{Halt, Operation, Step};

use super::sizes::known_version;
use crate::common::entry::{Made, NewFactory, open, opened};

#[cfg(test)]
mod tests;

/// この関数の借りる状態: 版を受けたことと拒んだことがあるか。
pub struct Seen<'a> {
    /// 版を受けたことがあるか。
    pub accepted: &'a mut bool,
    /// 版を拒んだことがあるか。
    pub refused: &'a mut bool,
}

/// Direct3DCreate9。
pub struct Direct3dCreate9;

impl Operation for Direct3dCreate9 {
    type Args = (Revision,);
    type State<'a> = Seen<'a>;
    type Ask = NewFactory;
    type Next = Made;

    /// Direct3DCreate9。
    ///
    /// # 契約
    /// - 後: 受ける版なら参照 1 の新しい IDirect3D9、他は NULL。最後のエラーは初めて受けたときと初めて拒んだときだけ 0 になる @test(tests::each_first_outcome_clears_the_error) @test(sake::guests d3d9caps::the_default_host_matches_windows)
    fn start(seen: Seen<'_>, (version,): (Revision,)) -> Result<Step<NewFactory, Made>, Halt> {
        let known = known_version(version.0);
        let had = if known { seen.accepted } else { seen.refused };
        let first = !core::mem::replace(had, true);
        Ok(open(Made { first }, known))
    }

    fn resume(_: Seen<'_>, made: Made, factory: u32) -> Result<Step<NewFactory, Made>, Halt> {
        Ok(opened(made, factory))
    }
}
