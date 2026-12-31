//! CreateCursor・DestroyCursor・SetCursor の処理。
//!
//! LoadCursorA の共有のカーソル (システムのものと資源のもの) は今のカーソルでも消さずに TRUE (guest/icons.golden・guest/rescursor.golden)。
//! どのスレッドも選んでいない作ったカーソルなら消して TRUE。今のカーソルなら消さずに、選ばれなくなったときに消える印をつけて FALSE (最後の
//! エラーは変えない)。クラスの使わない作ったアイコンも消して TRUE (guest/iconmade.golden)。無いカーソルか NULL は
//! ERROR_INVALID_CURSOR_HANDLE で FALSE。

use kome::ThreadId;
use sake_core::end::Case;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Coord, Extent, Hicon, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{ARROW, Cursor, Cursors, Hcursor, Usage, Xor, icon_usage};
use crate::cases::User32Case;
use crate::classes::Class;
use crate::icon::plane_len;

/// 偽。
const FALSE: u32 = 0;
/// 真。
const TRUE: u32 = 1;

/// システムの共有のカーソルのハンドルの並び (`first` から一つおきに `count` 個)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedCursors {
    /// 最初のハンドル。
    pub first: u32,
    /// 個数。
    pub count: u32,
}

impl SharedCursors {
    /// `handle` が並びのハンドルか。
    ///
    /// # 契約
    /// - 後: `first` から一つおきの `count` 個の一つなら真 @test(shared_handles_step_by_two)
    #[must_use]
    pub fn contains(self, handle: Hcursor) -> bool {
        handle.0.checked_sub(self.first).is_some_and(|ahead| ahead % 2 == 0 && ahead / 2 < self.count)
    }
}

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

/// CreateCursor の借りる状態。
pub struct Creating<'a> {
    /// カーソルの表。
    pub cursors: &'a mut Cursors,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// DestroyCursor と SetCursor の借りる状態。
pub struct Choosing<'a> {
    /// カーソルの表。
    pub cursors: &'a mut Cursors,
    /// 今のプロセスのクラス。
    pub classes: &'a BTreeMap<u16, Class>,
    /// システムの共有のカーソル。
    pub shared: SharedCursors,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 大きさ `size` の白黒の AND の面と XOR の面を `at` の番地から読む。
///
/// # Errors
/// 読めない番地。
///
/// # 契約
/// - 後: 二つの面 @test(a_cursor_keeps_the_planes_it_was_made_from)
pub fn planes(guest: &mut Guest<'_>, size: Size<u32>, [and, xor]: [Va; 2]) -> Result<[Vec<u8>; 2], Halt> {
    let len = plane_len(size);
    Ok([guest.read_vec(and, len)?, guest.read_vec(xor, len)?])
}

/// `CreateCursor`。
///
/// # Errors
/// 正でない大きさ、読めない面、尽きたハンドル。
///
/// # 契約
/// - 後: AND と XOR の面を読んだ白黒のカーソルを作ってハンドルを返す (最後のエラーは変えない) @test(a_cursor_keeps_the_planes_it_was_made_from)
pub fn create_cursor(mut view: Creating<'_>, (_instance, x, y, width, height, and, xor): (Hinstance, Coord, Coord, Extent, Extent, Va, Va)) -> Result<Answer, Halt> {
    if width.0 <= 0 || height.0 <= 0 {
        return Err(refused(User32Case::NonPositiveSize));
    }
    let size = Size { width: width.0.cast_unsigned(), height: height.0.cast_unsigned() };
    let [and, xor] = planes(&mut view.guest, size, [and, xor])?;
    let cursor = Cursor { hot: (x.0, y.0), size: (size.width, size.height), and, xor: Xor::Mono(xor), odd: false };
    let handle = view.cursors.insert(cursor).ok_or(refused(User32Case::CursorHandlesExhausted))?;
    Ok(Answer::new(handle.0))
}

/// `DestroyCursor`。
///
/// # Errors
/// 始めの今のカーソル、クラスが使うアイコン。
///
/// # 契約
/// - 後: モジュールの説明の通り @test(a_destroyed_cursor_lasts_while_it_is_current) @test(sake::guests rescursor::the_default_host_matches_windows)
pub fn destroy_cursor(view: Choosing<'_>, (cursor,): (Hicon,)) -> Result<Answer, Halt> {
    let handle = Hcursor(cursor.0);
    if handle == ARROW {
        return Err(refused(User32Case::SystemCursor));
    }
    if view.shared.contains(handle) || view.cursors.is_loaded(handle) {
        return Ok(Answer::new(TRUE));
    }
    if view.cursors.picture(handle).is_some() {
        if icon_usage(view.classes, handle).map_err(refused)? != Usage::Free {
            return Err(refused(User32Case::DestroyedClassIcon));
        }
        view.cursors.release(handle);
        return Ok(Answer::new(TRUE));
    }
    if !view.cursors.is_created_cursor(handle) {
        return Ok(Answer::fail(WinError::INVALID_CURSOR_HANDLE, FALSE));
    }
    Ok(Answer::new(if view.cursors.destroy(handle) { TRUE } else { FALSE }))
}

/// 呼んだスレッドの今のカーソルを `cursor` (0 なら無し) に替えて、前のカーソル (無ければ 0) を返す。
///
/// # Errors
/// 作っていないか消える印のついたカーソル。
///
/// # 契約
/// - 拒む: 共有のカーソルと始めのカーソルの他の、作っていないか消える印のついたカーソル @test(an_unmade_cursor_is_not_selected)
/// - 後: 前のカーソル。前のカーソルに消える印がついていて、どのスレッドも選ばなくなれば消して 0 @test(a_destroyed_cursor_lasts_while_it_is_current)
pub fn select(view: Choosing<'_>, cursor: u32) -> Result<u32, User32Case> {
    let next = (cursor != 0).then_some(Hcursor(cursor));
    if let Some(next) = next
        && next != ARROW
        && !view.shared.contains(next)
        && (!view.cursors.is_created_cursor(next) || view.cursors.doomed.contains(&next))
    {
        return Err(User32Case::UncreatedOrDyingCursor);
    }
    let previous = view.cursors.select(view.thread, next);
    Ok(previous.map(|cursor| cursor.0).absent(Absent::Unset, 0))
}

/// `SetCursor`。
///
/// # Errors
/// [`select`] の拒むもの。
///
/// # 契約
/// - 後: [`select`] の答え @test(a_destroyed_cursor_lasts_while_it_is_current)
pub fn set_cursor(view: Choosing<'_>, (cursor,): (Hicon,)) -> Result<Answer, Halt> {
    select(view, cursor.0).map(Answer::new).map_err(refused)
}
