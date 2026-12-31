//! クラスの照会の借りる状態と、DLL の持つクラスの尋ね。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_user32_core::classes::query::ansi::{Described, Foreign, Made, RichAsk, RichReply};
use sake_user32_core::classes::query::{Owned, View};

use crate::derived::class::Known;
use crate::cases::User32Case;
use crate::control::{self, SystemClass};
use crate::{User, derived, richedit, sysclass};

/// 照会の関数の借りる状態。
pub(crate) fn class_info<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let image_base = ctx.core().image_base;
    let (user, _, _, env) = ctx.layers();
    View { classes: &user.local.classes, extras: &user.local.class_bytes, image_base, guest: Guest::new(env, process) }
}

impl Carry<User> for Owned {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let api = keep.api();
        let owned = Known::named(&self.key).is_some()
            || richedit::present(ctx, &self.key).is_some()
            || sysclass::fields(ctx, api, &self.key, self.instance, self.name)?.is_some();
        Ok(Carried::Now(owned, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済むクラスの持ち主の尋ねに、済んだ知らせが届いた"))
    }
}

/// msftedit の RichEdit 4.1 のクラスの名前 (大文字)。
const RICHEDIT50W: &[u8] = b"RICHEDIT50W";

impl Carry<User> for Foreign {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Described>, N>, End> {
        let Self { key, instance, name } = self;
        let api = keep.api();
        let known = Known::named(&key);
        let rich = richedit::present(ctx, &key);
        let elsewhere = instance != 0 && instance != ctx.core().image_base;
        if elsewhere && (rich.is_some() || known.is_some() && derived::class::common_controls_6(ctx, api)?) {
            return Err(unsupported(api, User32Case::GlobalClassLookup));
        }
        let found = match (known, rich) {
            (Some(class), _) => Some(derived::class::describe(ctx, api, class, instance, name)?),
            (None, Some(class)) => Some(derived::class::describe_rich(ctx, class, instance, name)?),
            (None, None) => sysclass::fields(ctx, api, &key, instance, name)?,
        };
        Ok(Carried::Now(found.map(|(words, atom)| Described { words, atom }), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Described>, End> {
        Err(state("その場で済むシステムのクラスの尋ねに、済んだ知らせが届いた"))
    }
}

/// `GetClassInfoExA` が答える `RichEdit` のクラス。測っていない名前は止める。
fn measured_rich(ctx: &Ctx<'_, '_, User>, api: &'static str, key: &[u8]) -> Result<Option<SystemClass>, End> {
    let Some(class) = richedit::class_named(key).filter(|class| *class != SystemClass::RichEdit20W) else {
        // msftedit は互換層が作らない DLL で、読み込めない (Windows 実機では読み込むまで RICHEDIT50W が無い)。
        if key == RICHEDIT50W && !crate::needs::table_loaded(ctx, "msftedit") {
            return Ok(None);
        }
        return Err(unsupported(api, User32Case::UnmeasuredGlobalClassQuery));
    };
    Ok(richedit::present(ctx, key).map(|_| class))
}

impl Carry<User> for RichAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<RichReply, N>, End> {
        let api = keep.api();
        let reply = match self {
            Self::Present(key) => {
                if measured_rich(ctx, api, &key)?.is_some() { RichReply::Present } else { RichReply::Absent }
            }
            Self::Make(key) => {
                let class = measured_rich(ctx, api, &key)?.ok_or(state("在ると答えた RichEdit のクラスが無い"))?;
                let (atom, proc_addr) = control::ensure_class(ctx, class)?;
                RichReply::Made(Made { atom, proc_addr, window_extra: class.window_extra() })
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<RichReply, End> {
        Err(state("その場で済む RichEdit のクラスの尋ねに、済んだ知らせが届いた"))
    }
}
