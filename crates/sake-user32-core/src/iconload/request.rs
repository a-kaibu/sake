//! 呼び出しの引数から、何を読むかを決める。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::args::{Extent, Flags, Hinstance, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::Halt;

use super::refused;
use super::tables::Kind;
use crate::cases::User32Case;
use crate::cursors::IconSize;

/// IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR の最大 (IMAGE_CURSOR)。
const IMAGE_LAST: u32 = 2;
/// IMAGE_ICON。
const IMAGE_ICON: u32 = 1;
/// 同じ像を分け合う (LR_SHARED)。
const LR_SHARED: u32 = 0x8000;
/// SM_CXSMICON・SM_CYSMICON。
const SMALL_ICON: u32 = 16;
/// ファイルから読む (LR_LOADFROMFILE)。
const LR_LOADFROMFILE: u32 = 0x0010;

/// 資源のディレクトリのあるモジュールから読むもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Wanted {
    /// カーソル。
    Cursor,
    /// 大きさ `size` のアイコン。
    Icon {
        /// 大きさ。
        size: IconSize,
    },
    /// 測っていない像 (資源のディレクトリが無ければ、ほかと同じ失敗)。
    Unmeasured,
}

/// 呼び出しの引数の読み方。
pub enum Begin {
    /// システムのアイコンかカーソル。
    System {
        /// 種類。
        kind: Kind,
        /// 番号。
        id: u32,
    },
    /// モジュールの資源。
    Module {
        /// モジュール (0 でない)。
        module: u32,
        /// 名前。
        name: Va,
        /// 読むもの。
        wanted: Wanted,
    },
}

/// LoadIcon・LoadCursor・LoadImage の一つ。
pub trait Request {
    /// 引数。
    type Args: PortableArgs;
    /// 名前の文字種の版。
    type Letters: Letters;

    /// 引数から読むもの。
    ///
    /// # Errors
    /// 扱わない使い方。
    fn begin(args: Self::Args) -> Result<Begin, Halt>;
}

/// LoadIconA・LoadIconW。
pub struct Icons<L>(PhantomData<L>);

/// LoadCursorA・LoadCursorW。
pub struct Pointers<L>(PhantomData<L>);

/// LoadImageA・LoadImageW。
pub struct Images<L>(PhantomData<L>);

/// モジュール `module` が NULL なら番号 `name` のシステムの絵、他はモジュールの資源。
const fn of_module(kind: Kind, wanted: Wanted, module: Hinstance, name: Va) -> Begin {
    if module.0 == 0 { Begin::System { kind, id: name.get() } } else { Begin::Module { module: module.0, name, wanted } }
}

impl<L: Letters> Request for Icons<L> {
    type Args = (Hinstance, Va);
    type Letters = L;

    fn begin((module, name): Self::Args) -> Result<Begin, Halt> {
        Ok(of_module(Kind::Icon, Wanted::Icon { size: IconSize::Default }, module, name))
    }
}

impl<L: Letters> Request for Pointers<L> {
    type Args = (Hinstance, Va);
    type Letters = L;

    fn begin((module, name): Self::Args) -> Result<Begin, Halt> {
        Ok(of_module(Kind::Cursor, Wanted::Cursor, module, name))
    }
}

/// LoadImage の頼む像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageAsked {
    /// IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR の種類。
    pub kind: u32,
    /// 大きさ。
    pub size: Size<u32>,
    /// LR_* の旗。
    pub flags: u32,
}

/// LoadImage の種類・大きさ・旗が、Windows 実機で測った共有の小さいアイコン (guest/bgiwin.golden の small.loaded) か。
///
/// # 契約
/// - 後: IMAGE_ICON で 16x16、旗が LR_SHARED だけなら真 @test(only_the_shared_small_icon_is_measured)
#[must_use]
pub const fn is_shared_small_icon(asked: ImageAsked) -> bool {
    asked.kind == IMAGE_ICON && asked.size.width == SMALL_ICON && asked.size.height == SMALL_ICON && asked.flags == LR_SHARED
}

impl<L: Letters> Request for Images<L> {
    type Args = (Hinstance, Va, ValueType, Extent, Extent, Flags);
    type Letters = L;

    fn begin((module, name, kind, cx, cy, flags): Self::Args) -> Result<Begin, Halt> {
        if module.0 == 0 {
            return Err(refused(User32Case::NullInstanceSystemImage));
        }
        if flags.0 & LR_LOADFROMFILE != 0 {
            return Err(refused(User32Case::LoadFromFile));
        }
        if kind.0 > IMAGE_LAST {
            return Err(refused(User32Case::OtherImageType));
        }
        let size = Size { width: cx.0.cast_unsigned(), height: cy.0.cast_unsigned() };
        let shared = is_shared_small_icon(ImageAsked { kind: kind.0, size, flags: flags.0 });
        let wanted = if shared { Wanted::Icon { size: IconSize::Small } } else { Wanted::Unmeasured };
        Ok(Begin::Module { module: module.0, name, wanted })
    }
}
