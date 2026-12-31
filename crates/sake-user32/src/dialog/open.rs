//! ダイアログを作る関数の表の行と、処理の頼みの運び方。処理は [`sake_user32_core::dialog::open`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use sake_save::Save;
use sake_user32_core::dialog::open::{OpenAsk, OpenReply, Opening, Source};
use sake_user32_core::dialog::state::Mode;

use crate::{Encoding, User};

/// 借りる状態の無い処理。
pub(super) const fn none(_: &mut Ctx<'_, '_, User>) {}

/// テンプレートの置き場所のバイトを読む。無い名前は、エラーを置いた答え。
fn read(ctx: &mut Ctx<'_, '_, User>, source: Source) -> Result<Result<Vec<u8>, Reply>, End> {
    match source {
        Source::Resource { row, instance, name } => {
            let encoding = if row.wide() { Encoding::Wide } else { Encoding::Ansi };
            super::template_resource(ctx, row.name(), encoding, instance, name, row.missing())
        }
        Source::Memory(at) => Ok(Ok(crate::menu::resource::readable(ctx, at.get())?)),
    }
}

/// 持ち主を止めて (モーダルのみ) ダイアログを作る。
fn create(ctx: &mut Ctx<'_, '_, User>, opening: Opening) -> Result<Reply, End> {
    match opening.mode {
        Mode::Modal | Mode::Sheet => super::owner::disable_then_create(ctx, opening),
        Mode::Modeless => super::create(ctx, &opening),
    }
}

impl Carry<User> for OpenAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<OpenReply, N>, End> {
        let reply = match self {
            Self::Template(source) => match read(ctx, source)? {
                Ok(bytes) => OpenReply::Template(bytes),
                Err(reply) => return Ok(Carried::Later(reply)),
            },
            Self::Owner(window) => OpenReply::Owner(super::owner::owner_of(ctx, window.0)?),
            Self::Parent { mode, template, parent } => OpenReply::Owner(Some(super::child::parent_of(ctx, "DialogBoxParamA", mode, &template, parent)?)),
            Self::Create(opening) => return Ok(Carried::Later(create(ctx, *opening)?)),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<OpenReply, End> {
        Err(state("ダイアログを開く頼みに、後からの知らせが届いた"))
    }
}
