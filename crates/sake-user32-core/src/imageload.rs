//! LoadImageA・W: 種類ごとに、ビットマップは [`crate::bitmapload`]、アイコンとカーソルは [`crate::iconload`] で読む。
//!
//! Windows 実機 (guest/loadmapped.golden) で測った IMAGE_BITMAP の規則は、資源の読み方・無い名前の答え・最後のエラー・
//! 上から下の DIB の NULL が LoadBitmap と同じで、LR_LOADTRANSPARENT と LR_LOADMAP3DCOLORS は色表を置き換える。

use core::marker::PhantomData;

use sake_core::end::{Broken, Case};
use sake_save::Save;
use sake_winapi::args::{Extent, Flags, Hinstance, ValueType};
use sake_winapi::encoding::Letters;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::bitmapload::{self, BitmapAsk, BitmapReply, LR_LOADMAP3DCOLORS, LR_LOADTRANSPARENT, Wish};
use crate::cases::User32Case;
use crate::iconload::{self, Images, Load, Loading, ResourceAsk, ResourceReply};

#[cfg(test)]
mod tests;

/// IMAGE_BITMAP。
const IMAGE_BITMAP: u32 = 0;
/// LR_LOADFROMFILE。
const LR_LOADFROMFILE: u32 = 0x0010;

/// LoadImage の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageAsk {
    /// アイコンとカーソルの資源の頼み。
    Resource(ResourceAsk),
    /// ビットマップの頼み。
    Bitmap(BitmapAsk),
}

/// [`ImageAsk`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageReply {
    /// 資源の頼みの答え。
    Resource(ResourceReply),
    /// ビットマップの頼みの答え。
    Bitmap(BitmapReply),
}

impl Ask for ImageAsk {
    type Reply = ImageReply;
}

/// 頼みの答えを受けた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// アイコンとカーソルの続き。
    Resource(iconload::Next),
    /// ビットマップの資源のディレクトリを尋ねた。
    Directory {
        /// モジュール。
        module: u32,
        /// 名前の番地。
        name: u32,
        /// 読み込みの指定。
        wish: Wish,
    },
    /// ビットマップの続き。
    Bitmap(bitmapload::Next),
}

/// LoadImage の借りる状態。
pub struct Imaging<'a> {
    /// アイコンとカーソルの読み込みの状態。
    pub loading: Loading<'a>,
    /// 呼び出したプロセスが x64 か。
    pub long_mode: bool,
}

/// LoadImageA・LoadImageW。
pub struct LoadImage<L>(PhantomData<L>);

/// 歩み。
type Walk = Result<Step<ImageAsk, Next>, Halt>;

/// 歩み `step` の頼みと続きを、LoadImage のものに包む。
fn wrap<A: Ask, N>(step: Step<A, N>, ask: fn(A) -> ImageAsk, next: fn(N) -> Next) -> Step<ImageAsk, Next> {
    match step {
        Step::Done(answer) => Step::Done(answer),
        Step::Ask(asked, then) => Step::Ask(ask(asked), next(then)),
    }
}

impl<L: Letters> Operation for LoadImage<L> {
    type Args = (Hinstance, Va, ValueType, Extent, Extent, Flags);
    type State<'a> = Imaging<'a>;
    type Ask = ImageAsk;
    type Next = Next;

    fn start(view: Imaging<'_>, args: Self::Args) -> Walk {
        let (module, name, kind, cx, cy, flags) = args;
        if kind.0 != IMAGE_BITMAP || module.0 == 0 || flags.0 & LR_LOADFROMFILE != 0 {
            return Ok(wrap(Load::<Images<L>>::start(view.loading, args)?, ImageAsk::Resource, Next::Resource));
        }
        if flags.0 & !(LR_LOADTRANSPARENT | LR_LOADMAP3DCOLORS) != 0 {
            return Err(Halt::Refused(Case::from(User32Case::ModuleImageWithResources)));
        }
        let wish = Wish { flags: flags.0, width: cx.0.cast_unsigned(), height: cy.0.cast_unsigned(), long_mode: view.long_mode };
        Ok(Step::Ask(ImageAsk::Resource(ResourceAsk::Directory { module: module.0 }), Next::Directory { module: module.0, name: name.get(), wish }))
    }

    fn resume(mut view: Imaging<'_>, next: Next, reply: ImageReply) -> Walk {
        match (next, reply) {
            (Next::Resource(then), ImageReply::Resource(found)) => Ok(wrap(Load::<Images<L>>::resume(view.loading, then, found)?, ImageAsk::Resource, Next::Resource)),
            (Next::Directory { .. }, ImageReply::Resource(ResourceReply::Present(false))) => Ok(Step::Done(Answer::fail(WinError::RESOURCE_DATA_NOT_FOUND, 0))),
            (Next::Directory { module, name, wish }, ImageReply::Resource(ResourceReply::Present(true))) => {
                Ok(wrap(bitmapload::find::<L>(view.loading.guest.reborrow(), Hinstance(module), Va::new(name), wish)?, ImageAsk::Bitmap, Next::Bitmap))
            }
            (Next::Bitmap(then), ImageReply::Bitmap(found)) => Ok(wrap(bitmapload::answered(view.loading.guest.reborrow(), then, found)?, ImageAsk::Bitmap, Next::Bitmap)),
            (Next::Directory { .. }, ImageReply::Resource(ResourceReply::Bytes(_)) | ImageReply::Bitmap(_)) | (Next::Resource(_), ImageReply::Bitmap(_)) | (Next::Bitmap(_), ImageReply::Resource(_)) => Err(Halt::Broken(Broken::State("LoadImage の頼みと答えが合わない"))),
        }
    }
}
