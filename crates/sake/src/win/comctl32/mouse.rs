//! マウスの離れの追跡 (comctl32 の `_TrackMouseEvent`)。
//!
//! Windows 実機 (808) で user32 の TrackMouseEvent と同じ問いをして、同じ答えだった (guest/trackcc.golden と guest/track.golden)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::comctl32::{Comctl32, needs};
use crate::win::ctx::Ctx;

/// マウスの離れの追跡の関数。
pub static APIS: [Api; 1] = [
    api!(Comctl32, "_TrackMouseEvent", typed track_mouse_event),
];

/// `_TrackMouseEvent(event)`。
///
/// # 契約
/// - 拒む: user32 の TrackMouseEvent の拒むもの
/// - 後: user32 の TrackMouseEvent の答え @test(sake::guests trackcc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追跡を替えた後で WM_MOUSELEAVE を積む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn track_mouse_event(ctx: &mut Ctx<'_, '_, Comctl32>, (event,): (Va,)) -> Result<Reply, End> {
    needs::track_mouse(ctx, event.get())
}
