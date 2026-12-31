//! LoadIcon・LoadCursor・LoadImage の A・W: システムと資源のアイコンとカーソルを読む。
//!
//! Windows 実機で測った規則:
//! - モジュールが NULL なら番号ごとの結果の表 (guest/icons.golden)。在る番号は番号ごとに別の共有のハンドルを返し、何度呼んでも
//!   同じハンドル。
//! - モジュールに資源のディレクトリが無ければ、名前を見ずに NULL と ERROR_RESOURCE_DATA_NOT_FOUND (guest/image.golden)。
//! - RT_GROUP_CURSOR の名前 (大文字と小文字を区別しない) か番号で引き、在れば最後のエラーを 0 にしてカーソルを返す。同じモジュールの
//!   同じ名前には何度でも同じハンドル、同じ像を指す別の名前には別のハンドル (guest/rescursor.golden)。
//! - LoadIcon は RT_GROUP_ICON を引き、在れば最後のエラーを 0 にして (モジュール, 名前, 大きさ) ごとの共有のハンドルを返す
//!   (guest/resicon.golden)。無い名前と像の番号は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND。
//! - LoadImage は資源のディレクトリのあるモジュールからは、共有の (LR_SHARED) 16x16 のアイコンだけを読む (guest/bgiwin.golden)。
//!
//! 測った像は 32x32 の白黒か 256 色 (guest/cursor8.golden) の一つだけの組。カーソルの形は CreateCursor と同じ形で覚える。

use core::marker::PhantomData;

use sake_core::end::{Broken, Case};
use sake_kernel32_core::resources::names::{Hash, key_at};
use sake_pe::Key;
use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::cursors::{Cursors, IconSize};
use crate::icon::{GroupRefusal, group_image};

mod request;
mod tables;
#[cfg(test)]
mod tests;

pub use self::request::{Begin, ImageAsked, Icons, Images, Pointers, Request, Wanted, is_shared_small_icon};
pub use self::tables::{FIRST_SHARED, Kind, Loaded, Tables, dib_shape};
use self::tables::image_shape;

/// RT_CURSOR。
const RT_CURSOR: u16 = 1;
/// RT_GROUP_CURSOR。
const RT_GROUP_CURSOR: u16 = 12;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;
/// 資源を尋ねる頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceAsk {
    /// モジュール `module` に資源のディレクトリがあるか。
    Directory {
        /// モジュール (0 でない)。
        module: u32,
    },
    /// 言語が一つの資源があるか。
    Exists {
        /// モジュール。
        module: u32,
        /// 種類の番号。
        kind: u16,
        /// 名前。
        key: Key,
    },
    /// 言語が一つの資源の内容のバイト。
    Bytes {
        /// モジュール。
        module: u32,
        /// 種類の番号。
        kind: u16,
        /// 名前。
        key: Key,
    },
}

/// [`ResourceAsk`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceReply {
    /// 在るか。
    Present(bool),
    /// 内容 (無ければ `None`)。
    Bytes(Option<Vec<u8>>),
}

impl Ask for ResourceAsk {
    type Reply = ResourceReply;
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 頼みの答えを受けた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 資源のディレクトリを尋ねた。
    Directory {
        /// モジュール。
        module: u32,
        /// 名前の番地。
        name: u32,
        /// 読むもの。
        wanted: Wanted,
    },
    /// アイコンの組があるかを尋ねた。
    Icon {
        /// モジュール。
        module: u32,
        /// 名前。
        key: Key,
        /// 大きさ。
        size: IconSize,
    },
    /// カーソルの組の内容を尋ねた。
    Group {
        /// モジュール。
        module: u32,
        /// 名前。
        key: Key,
    },
    /// カーソルの像の内容を尋ねた。
    Image {
        /// モジュール。
        module: u32,
        /// 組の名前。
        key: Key,
    },
}

/// LoadIcon・LoadCursor・LoadImage の借りる状態。
pub struct Loading<'a> {
    /// アイコンとカーソル。
    pub cursors: &'a mut Cursors,
    /// システムの結果の表。
    pub tables: Tables,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 引数の読み方 `R` の LoadIcon・LoadCursor・LoadImage。
pub struct Load<R>(PhantomData<R>);

/// 歩み。
type Walk = Result<Step<ResourceAsk, Next>, Halt>;

/// システムの番号 `id` の結果。
fn system(tables: Tables, kind: Kind, id: u32) -> Walk {
    if id > u32::from(u16::MAX) {
        return Err(refused(User32Case::NameNotNumber));
    }
    let Some((_, loaded)) = tables.of(kind).iter().find(|(known, _)| *known == id) else {
        return Err(refused(User32Case::UnmeasuredIndex));
    };
    Ok(Step::Done(match *loaded {
        Loaded::Null => Answer::new(0),
        Loaded::Missing(error) => Answer::fail(error, 0),
        Loaded::Shared => Answer::new(tables.handle_of(kind, id).ok_or(Halt::Broken(Broken::State("共有の番号のハンドルが無い")))?.0),
    }))
}

/// 資源のディレクトリのあるモジュールの名前を読んで引く。覚えたハンドルは最後のエラーを 0 にして返す。
fn lookup(cursors: &Cursors, guest: Guest<'_>, wide: bool, module: u32, name: u32, wanted: Wanted) -> Walk {
    let width = if wide { Encoding::Wide } else { Encoding::Ansi };
    let kind_and_size = match wanted {
        Wanted::Cursor => None,
        Wanted::Icon { size } => Some(size),
        Wanted::Unmeasured => return Err(refused(User32Case::ModuleImageWithResources)),
    };
    let key = key_at(guest, (width, name), Hash::Refuse)?;
    let known = match kind_and_size {
        None => cursors.loaded.get(&(module, key.clone())).copied(),
        Some(size) => cursors.shared_icon(module, &key, size),
    };
    if let Some(handle) = known {
        return Ok(Step::Done(Answer::fail(WinError::SUCCESS, handle.0)));
    }
    Ok(match kind_and_size {
        None => Step::Ask(ResourceAsk::Bytes { module, kind: RT_GROUP_CURSOR, key: key.clone() }, Next::Group { module, key }),
        Some(size) => Step::Ask(ResourceAsk::Exists { module, kind: RT_GROUP_ICON, key: key.clone() }, Next::Icon { module, key, size }),
    })
}

/// 無い資源の答え。
const fn missing() -> Walk {
    Ok(Step::Done(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0)))
}

impl<R: Request> Operation for Load<R> {
    type Args = R::Args;
    type State<'a> = Loading<'a>;
    type Ask = ResourceAsk;
    type Next = Next;

    fn start(view: Loading<'_>, args: R::Args) -> Walk {
        match R::begin(args)? {
            Begin::System { kind, id } => system(view.tables, kind, id),
            Begin::Module { module, name, wanted } => Ok(Step::Ask(ResourceAsk::Directory { module }, Next::Directory { module, name: name.get(), wanted })),
        }
    }

    fn resume(mut view: Loading<'_>, next: Next, reply: ResourceReply) -> Walk {
        match (next, reply) {
            (Next::Directory { .. }, ResourceReply::Present(false)) => Ok(Step::Done(Answer::fail(WinError::RESOURCE_DATA_NOT_FOUND, 0))),
            (Next::Directory { module, name, wanted }, ResourceReply::Present(true)) => lookup(view.cursors, view.guest.reborrow(), R::WIDE, module, name, wanted),
            (Next::Icon { .. }, ResourceReply::Present(false)) | (Next::Group { .. }, ResourceReply::Bytes(None)) => missing(),
            (Next::Icon { module, key, size }, ResourceReply::Present(true)) => {
                let handle = view.cursors.insert_icon(module, key, size).ok_or(refused(User32Case::IconHandlesExhausted))?;
                Ok(Step::Done(Answer::fail(WinError::SUCCESS, handle.0)))
            }
            (Next::Group { module, key }, ResourceReply::Bytes(Some(group))) => {
                let id = group_image(&group).map_err(|refusal| {
                    refused(match refusal {
                        GroupRefusal::Broken => User32Case::BrokenCursorSet,
                        GroupRefusal::ManyImages => User32Case::CursorSetMultiImage,
                    })
                })?;
                Ok(Step::Ask(ResourceAsk::Bytes { module, kind: RT_CURSOR, key: Key::Id(id) }, Next::Image { module, key }))
            }
            (Next::Image { .. }, ResourceReply::Bytes(None)) => Err(refused(User32Case::CursorSetWithoutImage)),
            (Next::Image { module, key }, ResourceReply::Bytes(Some(image))) => {
                let cursor = image_shape(&image).map_err(refused)?;
                let handle = view.cursors.insert(cursor).ok_or(refused(User32Case::CursorHandlesExhausted))?;
                view.cursors.loaded.insert((module, key), handle);
                Ok(Step::Done(Answer::fail(WinError::SUCCESS, handle.0)))
            }
            (Next::Directory { .. } | Next::Icon { .. }, ResourceReply::Bytes(_)) | (Next::Group { .. } | Next::Image { .. }, ResourceReply::Present(_)) => Err(Halt::Broken(Broken::State("資源の頼みと答えが合わない"))),
        }
    }
}
