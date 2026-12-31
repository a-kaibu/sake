//! IMediaEvent の知らせの取り出し方と、窓への知らせの設定。

use kome::Deadline;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Millis};
use sake::win::ctx::Ctx;
use super::super::Quartz;
use super::super::needs;
use super::*;
use sake_quartz_core::events::sync;

/// IMediaEvent::GetEvent。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 一番古い出来事の番号を書き、値の二つに 0 を書いて S_OK。出来事が無く待たないか期限が来れば番号も 0 で E_ABORT。他は出来事か期限まで呼んだスレッドを止める @test(sake::guests graphevent::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End>)]
pub(crate) fn get_event(ctx: &mut Ctx<'_, '_, Quartz>, (this, code, first, second, millis): (ComObject, Va, Va, Va, Millis)) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::GetEvent";
    acted(ctx, API, |view, effects| sync(view, this, effects))?;
    let out = Out { code, first, second, until: None };
    if let Some(reply) = taken(ctx, API, this.0, out)? {
        return Ok(reply);
    }
    if millis.0 == 0 {
        return told(ctx, out, 0, E_ABORT);
    }
    let until = match needs::deadline(ctx, millis.0) {
        Deadline::Never => None,
        Deadline::At(at) => Some(at),
    };
    block(ctx, API, this.0, Out { until, ..out })
}
