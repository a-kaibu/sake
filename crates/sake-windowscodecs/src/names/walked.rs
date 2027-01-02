//! 列挙の次の名前を並べる頼みの運び方。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_windowscodecs_core::metadata::listing::{Supplied, Wanted};

use crate::Windowscodecs;
use crate::objects::Halt;
use sake::win::callback::Callback;
use crate::reader::{Met, asked, delivered, met, placed, stirred};

/// 呼んだ方法の名前。
const API: &str = "IEnumString::Next";

/// 失敗の HRESULT はそのまま答えにし、実行の終わりは返す。
fn failed<T>(outcome: Result<T, Halt>) -> Result<Result<T, u32>, End> {
    match outcome {
        Ok(value) => Ok(Ok(value)),
        Err(Halt::Answer(Reply::Return(code))) => Ok(Err(code)),
        Err(Halt::Answer(_)) => Err(state("名前を並べる失敗が HRESULT でない")),
        Err(Halt::End(end)) => Err(end),
    }
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        let supplied = match self {
            Self::Opened { source, place } => Supplied::Opened(asked(ctx, API, &source)?.opened.contains(&place)),
            Self::Stir { source, stir } => Supplied::Stirred(failed(stirred(ctx, API, &source, stir))?),
            Self::Place(bytes) => Supplied::Placed(failed(placed(ctx, &bytes))?),
            Self::Fetch(demand) => match failed(met(ctx, demand))? {
                Ok(Met::Now(delivered)) => Supplied::Fetched(delivered),
                Ok(Met::Call { target, args }) => return Ok(Carried::Later(Reply::Call(Callback { target, args: args.into(), then: keep.then() }))),
                Err(answer) => return Ok(Carried::Later(Reply::Return(answer))),
            },
        };
        Ok(Carried::Now(supplied, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Supplied, End> {
        Ok(Supplied::Fetched(delivered(arrived)?))
    }
}
