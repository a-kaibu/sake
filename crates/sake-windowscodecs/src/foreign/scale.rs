//! ゲストの作った源の上の大きさの変換 (IWICBitmapScaler) の写し。初期化は core の `scaling::calls`。
//!
//! 全て Windows 実機 (guest/wicguestscale.golden) で測った。F は GetPixelFormat。
//! - CopyPixels は源を一行ずつ読む。行の幅と大きさは、8 ビットの青緑赤と灰色の形式は読む左端から源の右端まで、他は源の一行を 4 の
//!   倍数にしたもの。途中で断られたら、作り終えた出力の行だけを書く。初めの行で断られた後は何も使い回さない。
//! - 二行目より後で断られた後に Windows が残す行は補間ごとに違い、測れていないので、次の CopyPixels は止まる。
//! - GetResolution は出力先をそのまま源に渡す。CopyPalette は PALETTEUNAVAILABLE。
//! - 源が写しのインターフェイスに答えた物の写しは、行ごとに F を聞いて、そのインターフェイスの CopyPixels で読む。

use sake_windowscodecs_core::grid::{Grid, to_right};
use std::rc::Rc;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Format, Rect, Scaler, Size};
use sake_save::Save;

use super::direct::TURNED_COPY;
use super::{COPY_PIXELS, GET_PIXEL_FORMAT};
use super::{asked, failed, rect_bytes};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::objects::{Halt, Object, object, object_mut, read_many};
use crate::source::{Buffer, pasted, row_len, words_at};
use sake_windowscodecs_core::buffer::aligned;
use sake_windowscodecs_core::rect::clipped;
use sake_windowscodecs_core::refusal::Refusal;

mod steps;
mod reading;

pub use steps::{Reading, Scaled, Step};
pub(super) use reading::{copy, held};
use reading::{finished, read_back, turned_line};

/// 写しで呼んでいる方法の名前。
const COPY: &str = "IWICBitmapSource::CopyPixels";

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Scale(step))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 写しの拒み
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Read(reading) => read_back(ctx, reading, result),
        Step::Line(reading) => {
            if failed(result) {
                return finished(ctx, reading, result);
            }
            turned_line(ctx, reading, contents)
        }
    }
}
