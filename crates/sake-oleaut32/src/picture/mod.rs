//! oleaut32 の絵の関数の表と、状態を借りるビュー。処理は [`sake_oleaut32_core::picture`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_oleaut32_core::picture::Gallery;
use sake_oleaut32_core::picture::calls::{OleLoadPicture, PictureAsk, Pictured, Release, Render, get_handle, get_height, get_type, get_width};
use sake::win::word::Word;
use sake_save::Save;

use crate::Oleaut32;

/// OLE の絵の関数。
pub static APIS: [Api; 1] = [
    api!(Oleaut32, "OleLoadPicture", step(gallery) OleLoadPicture, loads Unmeasured),
];

/// IPicture (ocidl.h の宣言の順)。
pub static IPICTURE: Interface = Interface {
    module: sake::win::api::Dll::Oleaut32,
    name: "IPicture",
    slots: &[
        Slot::Missing("IPicture::QueryInterface"),
        Slot::Missing("IPicture::AddRef"),
        Slot::Api(api!(Oleaut32, "IPicture::Release", step(gallery) Release)),
        Slot::Api(api!(Oleaut32, "IPicture::get_Handle", pure(gallery) get_handle)),
        Slot::Missing("IPicture::get_hPal"),
        Slot::Api(api!(Oleaut32, "IPicture::get_Type", pure(gallery) get_type)),
        Slot::Api(api!(Oleaut32, "IPicture::get_Width", pure(gallery) get_width)),
        Slot::Api(api!(Oleaut32, "IPicture::get_Height", pure(gallery) get_height)),
        Slot::Api(api!(Oleaut32, "IPicture::Render", step(gallery) Render)),
        Slot::Missing("IPicture::set_hPal"),
        Slot::Missing("IPicture::get_CurDC"),
        Slot::Missing("IPicture::SelectPicture"),
        Slot::Missing("IPicture::get_KeepOriginalFormat"),
        Slot::Missing("IPicture::put_KeepOriginalFormat"),
        Slot::Missing("IPicture::PictureChanged"),
        Slot::Missing("IPicture::SaveAsFile"),
        Slot::Missing("IPicture::get_Attributes"),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 1] = [
    &IPICTURE,
];

/// 絵の方法が借りる状態。
fn gallery<'a>(ctx: &'a mut Ctx<'_, '_, Oleaut32>) -> Gallery<'a> {
    let process = ctx.process();
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (oleaut32, _, env) = ctx.neighbours();
    Gallery { guest: Guest::new(env, process), pictures: &mut oleaut32.pictures, word }
}

/// 絵の方法の頼みは、流れを ole32 に、ビットマップを gdi32 に頼む。
impl Carry<Oleaut32> for PictureAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Oleaut32>, keep: Keep<N>) -> Result<Carried<Pictured, N>, End> {
        let done = match self {
            PictureAsk::Rest(stream) => Pictured::Bytes(crate::needs::rest_of_stream(ctx, keep.api(), stream)?),
            PictureAsk::Bitmap { layout, pixels } => Pictured::Bitmap(crate::needs::picture_dib(ctx, layout, &pixels)?),
            PictureAsk::Make => Pictured::Made(ctx.com_object(&IPICTURE)?),
            PictureAsk::Drop { this, bitmap } => {
                ctx.free_com_object(this)?;
                crate::needs::delete_dib(ctx, keep.api(), bitmap)?;
                Pictured::Done
            }
            PictureAsk::Draw { dc, origin, bitmap } => {
                crate::needs::draw_bitmap(ctx, keep.api(), dc, (origin.x, origin.y), bitmap)?;
                Pictured::Done
            }
        };
        Ok(Carried::Now(done, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Pictured, End> {
        Err(state("絵の頼みは、その場で済む"))
    }
}
