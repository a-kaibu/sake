//! クラスのオブジェクトとアパートメントの関数の状態 ([`Registry`]) を、実行の文脈から借りる。

use sake_ole32_core::activate::Aggregation;
use sake_ole32_core::guid::Clsid;
use sake_ole32_core::registry::{self, Catalog, Registry};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::Word;

use super::Ole32;
use super::flow::Streams;
use crate::win::ctx::Ctx;
use crate::win::leaf::Shelf;

impl Catalog for Shelf {
    fn aggregation(&self, class: &Clsid) -> Option<Aggregation> {
        self.class(class).map(|class| class.aggregation)
    }
}

impl registry::Streams for Streams {
    fn owns(&self, stream: Va) -> bool {
        self.views.counted_value(stream.get()).is_some()
    }
}

/// 呼んだスレッドから見える ole32 の状態。
pub fn registry<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Registry<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (win, env) = ctx.whole();
    let ole32 = &mut win.own.ole32;
    Registry {
        guest: Guest::new(env, process),
        word,
        com: &mut ole32.co_init,
        errors: &mut ole32.errors,
        classes: &mut ole32.classes,
        marshals: &mut ole32.marshals,
        drops: &mut ole32.drops,
        security: &mut ole32.security,
        companions: &mut win.core.deeds,
        catalog: &win.core.leaves,
        streams: &ole32.streams,
        wmi_idle: ole32.wmi.is_empty(),
        thread,
    }
}
