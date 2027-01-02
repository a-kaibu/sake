//! 文字のレイアウトの持つ参照の足し引きを、殻で行う。
//!
//! ゲストのオブジェクトの AddRef と Release は、ゲストのメソッドとして呼ぶ。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_dwrite_core::touching::Touch;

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
            Ok(target) => Reply::Call(Callback { target, args: vec![Arg::Value(object)].into(), then: keep.then() }),
            Err(reply) => reply,
        }))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
