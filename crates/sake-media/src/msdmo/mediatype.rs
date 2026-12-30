//! msdmo のメディアの型の関数の表。処理は [`sake_media_core::msdmo`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_media_core::msdmo::{CopyMediaType, CreateMediaType, DeleteMediaType, DuplicateMediaType, FreeMediaType, InitMediaType};

use crate::msdmo::Msdmo;

/// メディアの型の関数。
pub static APIS: [Api; 6] = [
    api!(Msdmo, "MoCopyMediaType", narrow step(guest) CopyMediaType),
    api!(Msdmo, "MoCreateMediaType", narrow step(guest) CreateMediaType),
    api!(Msdmo, "MoDeleteMediaType", narrow step(guest) DeleteMediaType),
    api!(Msdmo, "MoDuplicateMediaType", narrow step(guest) DuplicateMediaType),
    api!(Msdmo, "MoFreeMediaType", narrow step(guest) FreeMediaType),
    api!(Msdmo, "MoInitMediaType", narrow step(guest) InitMediaType),
];

/// ゲストのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Msdmo>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
