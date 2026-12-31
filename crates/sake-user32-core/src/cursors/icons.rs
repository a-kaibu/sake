//! アイコンのハンドルの種類と、CreateIcon・DestroyIcon・CopyIcon の処理。
//!
//! Windows 実機 (guest/iconown.golden・copyrest.golden・iconclass.golden・drawicon.golden) で測った規則。

use sake_core::end::{Broken, Case};
use sake_winapi::args::{Extent, Hicon, Hinstance, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calls::{Creating, SharedCursors, planes};
use super::{ARROW, Cursors, Hcursor, Mono, Picture, Usage, icon_usage};
use crate::captionicons::CaptionIcons;
use crate::cases::User32Case;
use crate::classes::Class;
use crate::masks::low_byte;
use sake_ordered::BTreeMap;

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

/// 偽。
const FALSE: u32 = 0;
/// 真。
const TRUE: u32 = 1;

/// システムの共有のアイコンとカーソルのハンドルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedHandles {
    /// LoadIconA(NULL, ..) のハンドル。
    pub icons: SharedCursors,
    /// LoadCursorA(NULL, ..) のハンドル。
    pub cursors: SharedCursors,
}

impl SharedHandles {
    /// `first` から一つおきに並ぶ共有のハンドル `handles` (カーソルなら真。アイコンが全て先) の、アイコンとカーソルの並び。
    ///
    /// # 契約
    /// - 後: アイコンの並びは `first` から、カーソルの並びはその後 @test(the_shared_icons_come_before_the_cursors)
    #[must_use]
    pub fn after(first: Hcursor, handles: impl Iterator<Item = bool>) -> SharedHandles {
        let none = SharedCursors { first: first.0, count: 0 };
        handles.fold(SharedHandles { icons: none, cursors: none }, |shared, cursor| {
            if cursor {
                let cursors = SharedCursors { count: shared.cursors.count.saturating_add(1), ..shared.cursors };
                SharedHandles { cursors, ..shared }
            } else {
                let icons = SharedCursors { count: shared.icons.count.saturating_add(1), ..shared.icons };
                let cursors = SharedCursors { first: shared.cursors.first.saturating_add(2), ..shared.cursors };
                SharedHandles { icons, cursors }
            }
        })
    }
}

/// DestroyIcon と CopyIcon の借りる状態。
pub struct Iconing<'a> {
    /// カーソルの表。
    pub cursors: &'a mut Cursors,
    /// 今のプロセスのクラス。
    pub classes: &'a BTreeMap<u16, Class>,
    /// WM_SETICON が作った小さいアイコン。
    pub made: &'a CaptionIcons,
    /// システムの共有のハンドル。
    pub shared: SharedHandles,
}

/// ハンドルの今の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// LoadIconA(NULL, ..) の標準の共有のアイコン。
    Stock,
    /// LoadIconA が資源から作った共有のアイコン。
    Loaded,
    /// CreateIcon のアイコン。
    Created,
    /// WM_SETICON が大きいアイコンから作った小さいアイコン。
    Made,
    /// カーソル。
    Cursor,
    /// 小さいアイコンを作ったクラスが使ううちに DestroyIcon した CreateIcon のアイコン。
    Held,
    /// どれでもない (壊したアイコンも)。
    Nothing,
}

/// ハンドル `handle` の種類。
///
/// # 契約
/// - 後: ハンドルを振った関数の種類。どの表にも無ければ [`Standing::Nothing`] @test(a_handle_is_known_by_the_function_that_made_it)
#[must_use]
pub fn standing(cursors: &Cursors, made: &CaptionIcons, shared: SharedHandles, handle: Hcursor) -> Standing {
    if shared.icons.contains(handle) {
        return Standing::Stock;
    }
    if shared.cursors.contains(handle) {
        return Standing::Cursor;
    }
    if cursors.is_shared_icon(handle) {
        Standing::Loaded
    } else if cursors.picture(handle).is_some() {
        Standing::Created
    } else if cursors.held(handle).is_some() {
        Standing::Held
    } else if made.is_made(handle.0) {
        Standing::Made
    } else if handle == ARROW || cursors.is_created_cursor(handle) {
        Standing::Cursor
    } else {
        Standing::Nothing
    }
}

/// 大きいアイコンから小さいアイコンを作った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    /// 作った。書く最後のエラー (書かなければ `None`)。
    Made(Option<WinError>),
    /// 元がアイコンでなく、作れない。
    Nothing,
}

/// 大きいアイコン `source` から小さいアイコンを作るときの最後のエラー (Windows 実機 guest/iconown.golden・seticon.golden)。
///
///
/// # Errors
/// 測っていない元のアイコン。
///
/// # 契約
/// - 拒む: クラスが使ううちに DestroyIcon したアイコンと、CreateIconIndirect のアイコン (Windows で測っていない) ならその場合
/// - 後: 標準のアイコンと ExtractIconA の資源のアイコン (guest/dxutwin.golden) は ERROR_INVALID_HANDLE、LoadIconA の資源のアイコンは 0、CreateIcon のアイコンは変えない。アイコンでない (壊したアイコンも) なら [`Copied::Nothing`] @test(sake::guests iconown::the_default_host_matches_windows)
#[flux_rs::spec(fn(Standing, Option<&Picture>) -> Result<Copied, User32Case>)]
pub const fn copied(standing: Standing, picture: Option<&Picture>) -> Result<Copied, User32Case> {
    Ok(match standing {
        Standing::Stock => Copied::Made(Some(WinError::INVALID_HANDLE)),
        Standing::Loaded => Copied::Made(Some(WinError::SUCCESS)),
        Standing::Created if matches!(picture, Some(Picture::Resource(..))) => Copied::Made(Some(WinError::INVALID_HANDLE)),
        Standing::Created if matches!(picture, Some(Picture::Indirect(_) | Picture::Stock(_) | Picture::Extracted(_))) => return Err(User32Case::UnmeasuredIconPicture),
        Standing::Created => Copied::Made(None),
        Standing::Made | Standing::Cursor | Standing::Nothing => Copied::Nothing,
        Standing::Held => return Err(User32Case::DestroyedClassIcon),
    })
}

/// CreateIcon の引数の幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extents {
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// CreateIcon の大きさの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sized {
    /// この幅と高さで作る。
    Make(u32, u32),
    /// NULL (在ればその最後のエラー)。
    Fail(Option<WinError>),
}

/// CreateIcon の幅と高さで作れるか (Windows 実機 guest/iconown.golden)。
///
/// # 契約
/// - 拒む: 負の高さ (Windows で測っていない) なら `None`
/// - 後: 0 の幅か高さは ERROR_INVALID_PARAMETER の NULL、負の幅は最後のエラーを変えずに NULL、他はその大きさ @kani(user_icon_sized)
#[flux_rs::spec(fn(Extents) -> Option<Sized>)]
#[must_use]
pub const fn sized(Extents { width, height }: Extents) -> Option<Sized> {
    if height < 0 {
        return None;
    }
    Some(if width == 0 || height == 0 {
        Sized::Fail(Some(WinError::INVALID_PARAMETER))
    } else if width < 0 {
        Sized::Fail(None)
    } else {
        Sized::Make(width.cast_unsigned(), height.cast_unsigned())
    })
}

/// CreateIcon のアイコンの DestroyIcon の答え (TRUE か) と、まだ覚えておくか。`held` は、クラスが使ううちに一度 DestroyIcon したもの
/// なら、その後にウィンドウを作ったか。
///
///
/// # Errors
/// 測っていない二度目の DestroyIcon。
///
/// # 契約
/// - 拒む: 一度 DestroyIcon したアイコンで、小さいアイコンを作ったクラスが使わないか、その後にウィンドウを作っていない (Windows で測っていない) ならその場合
/// - 後: クラスが使わなければ TRUE、使えば FALSE。覚えておくのは、小さいアイコンを作ったクラスが使う最初の DestroyIcon だけ。次のウィンドウの後の二度目は TRUE @kani(user_icon_destroyed)
#[flux_rs::spec(fn(Usage, Option<bool>) -> Result<(bool, bool), User32Case>)]
pub const fn destroyed(usage: Usage, held: Option<bool>) -> Result<(bool, bool), User32Case> {
    match (usage, held) {
        (Usage::Free, None) | (Usage::Shown, Some(true)) => Ok((true, false)),
        (Usage::Registered, None) => Ok((false, false)),
        (Usage::Shown, None) => Ok((false, true)),
        (Usage::Free | Usage::Registered, Some(_)) | (Usage::Shown, Some(false)) => Err(User32Case::DestroyedClassIcon),
    }
}

/// CreateIcon のアイコン `handle` を消す。`held` はクラスが使ううちに一度 DestroyIcon したもの。
///
/// # 契約
/// - 拒む: [`icon_usage`] の拒む使われ方か、`held` でクラスが使わないか、その後にウィンドウを作っていない (Windows で測っていない) ならその場合
/// - 後: クラスが使わなければ消して TRUE。クラスが使えば消して FALSE で、クラスが小さいアイコンを作った後なら、次のウィンドウを作った後の `held` が TRUE @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests iconown::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests iconclass::the_default_host_matches_windows)
fn destroy_created(view: &mut Iconing<'_>, handle: Hcursor, held: bool) -> Result<Answer, User32Case> {
    let usage = icon_usage(view.classes, handle)?;
    let (gone, keep) = destroyed(usage, held.then(|| view.cursors.held(handle) == Some(true)))?;
    let cursors = &mut *view.cursors;
    cursors.release(handle);
    if keep {
        cursors.hold(handle);
    }
    Ok(Answer::new(if gone { TRUE } else { FALSE }))
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `CreateIcon`。
///
/// # Errors
/// 白黒の他の形、負の高さ、読めない面、尽きたハンドル。
///
/// # 契約
/// - 後: AND と XOR の面を読んでアイコンを作り、ハンドルを返す (最後のエラーは変えない)。大きさが悪ければ [`sized`] の NULL @test(a_created_icon_keeps_its_planes_until_destroyed) @test(sake::guests iconown::the_default_host_matches_windows)
pub fn create_icon(mut view: Creating<'_>, (_instance, width, height, color_planes, bits, and, xor): (Hinstance, Extent, Extent, Number, Number, Va, Va)) -> Result<Answer, Halt> {
    let (width, height) = match sized(Extents { width: width.0, height: height.0 }).ok_or(refused(User32Case::NegativeIconHeight))? {
        Sized::Make(width, height) => (width, height),
        Sized::Fail(Some(error)) => return Ok(Answer::fail(error, 0)),
        Sized::Fail(None) => return Ok(Answer::new(0)),
    };
    if (low_byte(color_planes.0), low_byte(bits.0)) != (1, 1) {
        return Err(refused(User32Case::ColorIcon));
    }
    let planes = planes(&mut view.guest, sake_geom::Size { width, height }, [and, xor])?;
    let handle = view.cursors.create_icon(Picture::Mono(Mono { size: (width, height), planes })).ok_or(refused(User32Case::CursorHandlesExhausted))?;
    Ok(Answer::new(handle.0))
}

/// `DestroyIcon`。
///
/// # Errors
/// 始めの今のカーソルか今のカーソル、大きいアイコンから作った小さいアイコン、[`icon_usage`] の拒むもの。
///
/// # 契約
/// - 後: 共有のアイコン (システムと資源の) は消さずに TRUE、CreateIcon のアイコンは消して TRUE (どちらも最後のエラーは変えない)。クラスの大きいアイコンなら消して FALSE。作ったカーソルは消して TRUE。NULL とハンドルでない値は FALSE と ERROR_INVALID_CURSOR_HANDLE @test(a_created_icon_keeps_its_planes_until_destroyed) @test(sake::guests iconclass::the_default_host_matches_windows) @test(sake::guests iconmade::the_default_host_matches_windows)
pub fn destroy_icon(mut view: Iconing<'_>, (icon,): (Hicon,)) -> Result<Answer, Halt> {
    let handle = Hcursor(icon.0);
    match standing(view.cursors, view.made, view.shared, handle) {
        Standing::Stock | Standing::Loaded => Ok(Answer::new(TRUE)),
        kind @ (Standing::Created | Standing::Held) => destroy_created(&mut view, handle, kind == Standing::Held).map_err(refused),
        Standing::Nothing => Ok(Answer::fail(WinError::INVALID_CURSOR_HANDLE, FALSE)),
        Standing::Cursor if view.cursors.removable(handle) => {
            view.cursors.destroy(handle);
            Ok(Answer::new(TRUE))
        }
        // 共有のカーソル (システムと資源の) は消さずに TRUE (guest/copyrest.golden の arrow)。
        Standing::Cursor if view.shared.cursors.contains(handle) || view.cursors.is_loaded(handle) => Ok(Answer::new(TRUE)),
        Standing::Made | Standing::Cursor => Err(refused(User32Case::NotSharedIcon)),
    }
}

/// `CopyIcon`。
///
/// # Errors
/// 写しを測っていないアイコン、尽きたハンドル。
///
/// # 契約
/// - 後: 作ったカーソルはカーソルの写し、他のアイコンとカーソルは DestroyIcon で壊せる新しいハンドルの写し。アイコンでない値は 0 と ERROR_INVALID_CURSOR_HANDLE @test(a_copy_is_a_new_handle_of_the_same_picture) @test(sake::guests copyrest::the_default_host_matches_windows) @test(sake::guests drawicon::the_default_host_matches_windows)
pub fn copy_icon(view: Iconing<'_>, (icon,): (Hicon,)) -> Result<Answer, Halt> {
    let handle = Hcursor(icon.0);
    let kind = standing(view.cursors, view.made, view.shared, handle);
    if kind == Standing::Nothing {
        return Ok(Answer::fail(WinError::INVALID_CURSOR_HANDLE, 0));
    }
    let cursors = view.cursors;
    let copy = match (kind, cursors.drawn(handle).cloned()) {
        // カーソルの写しはカーソル (guest/copyrest.golden の created.cursor)。
        (_, Some(cursor)) => cursors.insert(cursor),
        (kind, None) => {
            let picture = match kind {
                Standing::Created => cursors.picture(handle).cloned().ok_or(Halt::Broken(Broken::State("作ったアイコンが表に無い")))?,
                Standing::Stock | Standing::Cursor => Picture::Stock(handle),
                Standing::Loaded => cursors.icon_group(handle).map(|(module, name)| Picture::Resource(module, name, None)).ok_or(Halt::Broken(Broken::State("資源のアイコンの組が無い")))?,
                Standing::Held | Standing::Made | Standing::Nothing => return Err(refused(User32Case::UnmeasuredIconPicture)),
            };
            cursors.create_icon(picture)
        }
    };
    let copy = copy.ok_or(refused(User32Case::CursorHandlesExhausted))?;
    Ok(Answer::new(copy.0))
}
