//! ゲストの作った源 (IWICBitmapSource) の上の、切り抜きと向きの変換。
//!
//! 全て Windows 実機 (guest/wicguest.golden) で測った。
//! - 源の方法は、実機の順にゲストを呼ぶ。答えを待つ間の残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。
//! - 大きさと形式を聞くのは初期化のときで、形式と切り抜きの大きさはそのとき決まる。解像度とパレットは、聞かれるたびに呼んだ側の
//!   出力先のまま源に尋ね、源の答えをそのまま返す。
//! - 画素は持たない。そのままの向きと切り抜きは源の CopyPixels そのもので、他の向きは [`plan`] の順に読む。

pub mod convert;
pub mod create;
pub mod lazy;
pub mod sample;

use sake::win::args::ComObject;
use sake_save::Save;

use super::Windowscodecs;
use super::objects::{Halt, Object, object};
use sake::win::callback::{Callback, Then};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;

mod steps;
mod calls;
mod answers;

pub use steps::Step;
use calls::{asked, failed, passed};
use calls::rect_bytes;
pub(super) use answers::{Call, answered, held};

/// CopyPixels。
const COPY_PIXELS: u32 = 7;

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Step, u32, &[Vec<u8>]) -> Result<Reply, Halt>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Convert(step) => convert::returned(ctx, step, result, contents),
        Step::Create(step) => create::returned(ctx, step, result, contents),
        Step::Sample(next, converting) => sample::returned(ctx, next, converting, result, contents),
    }
}
