//! msdmo のメディアの型の関数の表。処理は [`sake_media_core::msdmo`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_media_core::msdmo::{CopyMediaType, CreateMediaType, DeleteMediaType, DuplicateMediaType, FreeMediaType, InitMediaType};

use crate::msdmo::Msdmo;

/// メディアの型の関数。
pub static APIS: [Api; 6] = [
    api!(Msdmo, "MoCopyMediaType", step(guest) CopyMediaType),
    api!(Msdmo, "MoCreateMediaType", step(guest) CreateMediaType),
    api!(Msdmo, "MoDeleteMediaType", step(guest) DeleteMediaType),
    api!(Msdmo, "MoDuplicateMediaType", step(guest) DuplicateMediaType),
    api!(Msdmo, "MoFreeMediaType", step(guest) FreeMediaType),
    api!(Msdmo, "MoInitMediaType", step(guest) InitMediaType),
];

/// ゲストのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Msdmo>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
