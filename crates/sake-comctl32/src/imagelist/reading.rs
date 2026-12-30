//! ImageList_Read の頼みの運び方。手続きの扱いは [`sake_comctl32_core::imagelist::reading`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::imagelist::reading::{Reader, Request, Told};
use sake_comctl32_core::stream::Strip;
use sake_save::Save;
use sake_winapi::guest::Guest;

use crate::{Comctl32, needs};

/// 関数の名前。
const READ: &str = "ImageList_Read";

/// 流れから読む関数の借りるもの。
pub(super) fn reader<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Reader<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    Reader { guest: Guest::new(env, process), listed: &mut own.listed }
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Read(invoke) => {
                return match invoke.carry(ctx, keep)? {
                    Carried::Later(reply) => Ok(Carried::Later(reply)),
                    Carried::Now(..) => Err(sake::win::state("ゲストの関数を呼ぶ頼みがその場で済んだ")),
                };
            }
            Self::Delete(bitmap) => {
                needs::delete_bitmap(ctx, bitmap)?;
                Told::Done
            }
            Self::Section { width, height } => {
                let (bitmap, bits) = needs::section_bitmap(ctx, READ, width, height)?;
                Told::Section(bitmap, bits.get())
            }
            Self::Bitmap { strip, width, height, pixels } => Told::Bitmap(match strip {
                Strip::Color => needs::color_bitmap(ctx, width, height, pixels)?,
                Strip::Mask => needs::mask_bitmap(ctx, width, height, pixels)?,
            }),
            Self::Insert(list) => Told::Handle(ctx.dll_mut().insert_list(list).ok_or(End::Limit(kome::Resource::Objects))?),
            Self::ClearError => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Told::Done
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::invoked(arrived).map(Told::Returned)
    }
}
