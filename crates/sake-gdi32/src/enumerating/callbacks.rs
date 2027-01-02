//! `LineDDA` と `EnumObjects` の呼び戻しの運び方と表。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32_core::callbacks::{Callout, Passed};
use sake_gdi32_core::typeface::enumerating::{Listing, Visit};
use sake_save::Save;

use crate::Gdi;

/// `EnumObjects` の借りるもの。
pub(super) fn listing<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a dyn Listing {
    ctx.layers().0
}

/// `LineDDA` は何も借りない。
pub(super) const fn nothing(_: &mut Ctx<'_, '_, Gdi>) {}

impl Carry<Gdi> for Callout {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, Gdi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let mut args = match self.passed {
            Passed::Point { x, y } => vec![Arg::Value(x.cast_unsigned()), Arg::Value(y.cast_unsigned())],
            Passed::Object(record) => vec![Arg::Record(record)],
        };
        args.push(Arg::Pointer(self.data));
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args: args.into(), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        <Visit as Carry<Gdi>>::received(arrived)
    }
}
