//! 文字のレイアウトの持つ参照の足し引きを、殻で行う。
//!
//! ゲストのオブジェクトの AddRef と Release は、ゲストのメソッドとして呼ぶ。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::series::{Method, methods};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_dwrite_core::layout::grips::Grip;
use sake_dwrite_core::layout::setters::Touch;

use super::Dwrite;
use super::held::{dropped, referenced};

/// 参照を足し引きする頼みの出す、拒みの関数の名前。
const API: &str = "IDWriteTextLayout";
/// IUnknown の AddRef の番号。
const ADD_REF: u32 = 1;
/// IUnknown の Release の番号。
const RELEASE: u32 = 2;

impl Carry<Dwrite> for Touch {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let (object, slot) = match self {
            Self::Hold(collection) => return Ok(Carried::Now(referenced(ctx, API, collection)?, keep)),
            Self::Let(collection) => return Ok(Carried::Now(dropped(ctx, API, collection)?, keep)),
            Self::AddRef(object) => (object, ADD_REF),
            Self::Release(object) => (object, RELEASE),
        };
        Ok(Carried::Later(match ctx.method_at(ComObject(object), slot)? {
            Ok(target) => Reply::Call(Callback { target, args: vec![Arg::Value(object)], then: keep.then() }),
            Err(reply) => reply,
        }))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}

/// 最後の参照を放したレイアウトの持っていたゲストのオブジェクト `objects` を放して 0 を返す。
///
/// # 契約
/// - 拒む: 仮想関数の表を読めなければ access violation
/// - 後: 並びの順に Release を呼ぶ @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &[Grip]) -> Result<Reply, End>)]
pub(super) fn guests_released(ctx: &mut Ctx<'_, '_, Dwrite>, objects: &[Grip]) -> Result<Reply, End> {
    let guests = objects.iter().filter_map(|grip| match grip {
        Grip::Collection(_) => None,
        Grip::Guest(object) => Some(Method::release(*object)),
    });
    methods(ctx, guests.collect(), 0)
}
