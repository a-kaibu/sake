//! 開いている検索の表。

use std::collections::VecDeque;

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_text::Wtf8;

use crate::stamps::Stamp;

/// 検索のハンドルの最初の値と間隔 (カーネルのハンドルと GDI のハンドルの範囲の外)。
pub(super) const FIRST_HANDLE: u32 = 0x00F0_0000;
/// 続けて出す検索のハンドルの間隔。
pub const HANDLE_STEP: u32 = 8;

/// 見つけた一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Found {
    /// 記憶域の名前 (置かれた綴り)。
    pub name: Wtf8,
    /// 属性。
    pub attributes: u32,
    /// 長さ。
    pub len: u64,
    /// 時刻。
    pub stamp: Stamp,
}

/// 検索のハンドルの表。
#[derive(Debug, Save)]
pub struct Finds {
    /// 開いている検索の、まだ返していないもの。
    pub open: BTreeMap<u32, VecDeque<Found>>,
    /// 次に渡すハンドル。
    pub next: u32,
}

impl Default for Finds {
    fn default() -> Finds {
        Finds { open: BTreeMap::new(), next: FIRST_HANDLE }
    }
}

impl Finds {
    /// `handle` が前に渡して閉じたハンドルか。
    ///
    /// # 契約
    /// - 後: 渡したハンドルの範囲と間隔にあり、開いていなければ真 @test(sake::guests findfile::the_default_host_matches_windows)
    #[must_use]
    pub fn closed(&self, handle: u32) -> bool {
        given(handle, self.next) && !self.open.contains_key(&handle)
    }
}

/// `handle` が、次に渡す番号が `next` の表の、前に渡した検索のハンドルか。
///
/// # 契約
/// - 後: 最初の番号から `next` の前までの、間隔に合う番号だけ真。INVALID_HANDLE_VALUE は渡さないので偽 @kani(find_handles_given) @test(sake::guests findfile::the_default_host_matches_windows)
pub(super) const fn given(handle: u32, next: u32) -> bool {
    FIRST_HANDLE <= handle && handle < next && handle.wrapping_sub(FIRST_HANDLE).is_multiple_of(HANDLE_STEP)
}

