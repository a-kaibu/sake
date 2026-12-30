//! 道の口を開く方法。

use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Keeping, Kept, Made, Placed, ask, placed};
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused};
use crate::sink::Sinks;

#[cfg(test)]
mod tests;

/// ID2D1PathGeometry1::Open。
pub struct OpenSink;

impl Operation for OpenSink {
    type Args = (ComObject, Va);
    type State<'a> = Sinks<'a>;
    type Ask = Keeping;
    type Next = Placed;

    /// # 契約
    /// - 拒む: 道でないか、NULL の出力先
    /// - 後: 初めてなら、道の参照を持つ口を頼む。二度目からは (口を放しても閉じても) NULL を書いて D2DERR_WRONG_STATE @test(sake_d2d1_core::made::sinks::tests::a_path_opens_once) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(mut sinks: Sinks<'_>, (this, out): Self::Args) -> Made {
        given(&[out])?;
        let path = sinks.paths.opening(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
        if path.open().is_err() {
            put(&mut sinks.guest, out, &[0])?;
            return Ok::<_, Halt>(Step::Done(Answer::new(WRONG_STATE)));
        }
        // 口は装置に属さない。
        ask(0, Kept::Sink(this.0), out)
    }

    fn resume(sinks: Sinks<'_>, next: Placed, address: u32) -> Made {
        placed::<Keeping>(sinks.guest, next, address)
    }
}
