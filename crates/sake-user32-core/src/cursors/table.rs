//! カーソルの表と、その操作。

use kome::ThreadId;
use sake_num::{Absent, OrAbsent};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

use super::{ARROW, Cursor, FIRST_CURSOR, Hcursor, IconSize, Picture};
use crate::cursorcalls::FIRST_SHOWN;

/// CreateIcon と ExtractIconA のアイコンの今。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Own {
    /// 在る。
    Alive(Picture),
    /// 小さいアイコンを作ったクラスが使ううちに DestroyIcon した。
    Held {
        /// その後にそのクラスのウィンドウを作ったか。
        used: bool,
    },
}

/// カーソルの表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Cursors {
    /// 作ったカーソル。ハンドルは [`Cursors::insert`] だけが振る (資源のアイコンと同じ並び)。
    cursors: BTreeMap<Hcursor, Cursor>,
    /// スレッドごとの今のカーソル (`None` は NULL。表に無いスレッドは [`ARROW`])。
    pub current: BTreeMap<ThreadId, Option<Hcursor>>,
    /// 今のカーソルのうちに DestroyCursor したカーソル (選ばれなくなったときに消える)。
    pub doomed: BTreeSet<Hcursor>,
    /// LoadCursorA が資源から作った共有のカーソル: (モジュール, 名前) から。
    pub loaded: BTreeMap<(u32, sake_pe::Key), Hcursor>,
    /// LoadIconA と LoadImageA が資源のアイコンの組に振った共有のハンドル: (モジュール, 名前, 大きさ) から。カーソルと同じハンドルの並び。
    /// 像を選ぶのは像を使うとき (組の中の選び方は、像を読む関数とともに測る)。ハンドルは [`Cursors::insert_icon`] だけが振る。
    icons: BTreeMap<(u32, sake_pe::Key, IconSize), Hcursor>,
    /// CreateIcon と ExtractIconA のアイコン。カーソルと同じハンドルの並び。ハンドルは [`Cursors::create_icon`] だけが振る。
    created: BTreeMap<Hcursor, Own>,
    next: u32,
    /// スレッドごとのカーソルの表示の数 (ShowCursor)。表に無いスレッドは [`FIRST_SHOWN`]。
    shown: BTreeMap<ThreadId, i32>,
}

impl Cursors {
    /// スレッド `thread` の表示の数の置き場所 (ShowCursor が変える)。
    ///
    /// # 契約
    /// - 後: 呼んでいなければ [`FIRST_SHOWN`] から始まる数 @test(icons_are_remembered_until_released)
    pub fn shown_mut(&mut self, thread: ThreadId) -> &mut i32 {
        self.shown.entry(thread).or_insert(FIRST_SHOWN)
    }

    /// スレッド `thread` の表示の数 (ShowCursor の数える数)。
    ///
    /// # 契約
    /// - 後: 最後の ShowCursor の答え。呼んでいなければ [`FIRST_SHOWN`] @test(sake::guests japan::cursorinfo::the_japanese_host_matches_windows)
    #[must_use]
    pub fn count(&self, thread: ThreadId) -> i32 {
        self.shown.get(&thread).copied().absent(Absent::Unset, FIRST_SHOWN)
    }

    /// 作ったか資源から読んだカーソル `handle` の面。
    ///
    /// # 契約
    /// - 拒む: 作っていないか消したカーソルなら `None`
    /// - 後: 作ったときの面と熱点 @test(sake::guests iconinfo::the_default_host_matches_windows)
    #[must_use]
    pub fn drawn(&self, handle: Hcursor) -> Option<&Cursor> {
        self.cursors.get(&handle)
    }

    /// 共有の資源のアイコン `handle` の組 (モジュールと名前と読んだ大きさ)。
    ///
    /// # 契約
    /// - 拒む: [`Cursors::insert_icon`] の振っていないハンドルなら `None`
    /// - 後: 振ったときの組 @test(sake::guests copyrest::the_default_host_matches_windows)
    #[must_use]
    pub fn icon_group(&self, handle: Hcursor) -> Option<(u32, sake_pe::Key, IconSize)> {
        for ((module, name, size), shared) in &self.icons {
            if *shared == handle {
                return Some((*module, name.clone(), *size));
            }
        }
        None
    }

    /// `handle` が、[`Cursor`] の面を持たないアイコンのハンドルか。
    ///
    /// # 契約
    /// - 後: 資源のアイコンの共有のハンドルか、CreateIcon か ExtractIconA のアイコンなら真 @test(undrawn_pictures_are_refused)
    #[must_use]
    pub fn undrawn(&self, handle: Hcursor) -> bool {
        self.is_shared_icon(handle) || self.picture(handle).is_some()
    }

    /// スレッド `thread` の今のカーソルを `next` に替え、前のカーソルを返す。
    ///
    /// # 契約
    /// - 拒む: 前のカーソルが無いか、消したなら `None`
    /// - 後: 今のカーソルは `next`、答えは前のカーソル (無ければ `None`)。前のカーソルに消える印がついていて、どのスレッドも選ばなくなれば消して `None` @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Option<Hcursor>) -> Option<Hcursor>)]
    pub fn select(&mut self, thread: ThreadId, next: Option<Hcursor>) -> Option<Hcursor> {
        let previous = self.of(thread);
        self.current.insert(thread, next);
        let gone = previous.filter(|cursor| self.doomed.contains(cursor) && !self.is_current(*cursor));
        if let Some(gone) = gone {
            self.doomed.remove(&gone);
            self.cursors.remove(&gone);
            return None;
        }
        previous
    }

    /// 作ったカーソル `handle` を消す。
    ///
    /// # 契約
    /// - 後: どのスレッドも選んでいなければ消して真。選んでいれば、選ばれなくなったときに消える印を付けて偽 @test(sake::translated guest::cursor::the_translated_run_matches_windows) @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    pub fn destroy(&mut self, handle: Hcursor) -> bool {
        if self.is_current(handle) {
            self.doomed.insert(handle);
            return false;
        }
        self.cursors.remove(&handle);
        true
    }

    /// 作ったカーソルで、どのスレッドも選んでいず、資源の共有のものでもないか。
    ///
    /// # 契約
    /// - 後: すぐに消してよいカーソルなら真 @test(sake::guests iconmade::the_default_host_matches_windows)
    #[must_use]
    pub fn removable(&self, handle: Hcursor) -> bool {
        self.cursors.contains_key(&handle) && !self.is_current(handle) && !self.loaded.values().any(|shared| *shared == handle)
    }

    /// カーソルを新しいハンドルで置く。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルで置いて返す @test(sake::translated guest::cursor::the_translated_run_matches_windows) @test(sake::translated guest::rescursor::the_translated_run_matches_windows)
    /// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    pub fn insert(&mut self, cursor: Cursor) -> Option<Hcursor> {
        let handle = self.take()?;
        self.cursors.insert(handle, cursor);
        Some(handle)
    }

    /// (モジュール, 名前, 大きさ) に振った共有の資源のアイコン。
    ///
    /// # 契約
    /// - 拒む: その組にまだ振っていなければ `None`
    /// - 後: その組に [`Cursors::insert_icon`] が振ったハンドル @test(sake::translated guest::resicon::the_translated_run_matches_windows)
    #[must_use]
    pub fn shared_icon(&self, module: u32, name: &sake_pe::Key, size: IconSize) -> Option<Hcursor> {
        self.icons.get(&(module, name.clone(), size)).copied()
    }

    /// 共有の資源のアイコンのハンドルか。
    ///
    /// # 契約
    /// - 後: [`Cursors::insert_icon`] が振ったハンドルなら真 @test(sake::translated guest::resicon::the_translated_run_matches_windows)
    #[must_use]
    pub fn is_shared_icon(&self, handle: Hcursor) -> bool {
        self.icons.values().any(|shared| *shared == handle)
    }

    /// 資源のアイコンの組を、カーソルと同じ並びの新しいハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルを (モジュール, 名前, 大きさ) の共有のアイコンにして返す @test(sake::translated guest::resicon::the_translated_run_matches_windows)
    /// - 失敗: 何も変えない @test(sake::translated guest::resicon::the_translated_run_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, sake_pe::Key, IconSize) -> Option<Hcursor>)]
    pub fn insert_icon(&mut self, module: u32, name: sake_pe::Key, size: IconSize) -> Option<Hcursor> {
        let handle = self.take()?;
        self.icons.insert((module, name, size), handle);
        Some(handle)
    }

    /// CreateIcon か ExtractIconA のアイコンを新しいハンドルで置く。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルで置いて返す @test(sake::guests iconown::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    pub fn create_icon(&mut self, icon: Picture) -> Option<Hcursor> {
        let handle = self.take()?;
        self.created.insert(handle, Own::Alive(icon));
        Some(handle)
    }

    /// CreateIcon か ExtractIconA のアイコンの像。
    ///
    /// # 契約
    /// - 拒む: [`Cursors::create_icon`] が振っていないか、DestroyIcon したアイコンなら `None`
    /// - 後: 作ったときの像 @test(sake::guests iconown::the_default_host_matches_windows)
    #[must_use]
    pub fn picture(&self, icon: Hcursor) -> Option<&Picture> {
        match self.created.get(&icon)? {
            Own::Alive(picture) => Some(picture),
            Own::Held { .. } => None,
        }
    }

    /// クラスが使ううちに DestroyIcon したアイコンを覚える。
    ///
    /// # 契約
    /// - 後: `icon` は、その後にウィンドウを作っていないものになる @test(sake::guests iconclass::the_default_host_matches_windows)
    pub fn hold(&mut self, icon: Hcursor) {
        self.created.insert(icon, Own::Held { used: false });
    }

    /// クラスが使ううちに DestroyIcon したアイコンなら、その後にそのクラスのウィンドウを作ったか。
    ///
    /// # 契約
    /// - 拒む: [`Cursors::hold`] したアイコンでなければ `None`
    /// - 後: [`Cursors::window_uses`] の後なら真 @test(sake::guests iconclass::the_default_host_matches_windows)
    #[must_use]
    pub fn held(&self, icon: Hcursor) -> Option<bool> {
        match self.created.get(&icon)? {
            Own::Alive(_) => None,
            Own::Held { used } => Some(*used),
        }
    }

    /// 大きいアイコンが `icon` のクラスのウィンドウを作る。
    ///
    /// # 契約
    /// - 後: `icon` が [`Cursors::hold`] したものなら、ウィンドウを作ったと覚える @test(sake::guests iconclass::the_default_host_matches_windows)
    pub fn window_uses(&mut self, icon: Hcursor) {
        if let Some(Own::Held { used }) = self.created.get_mut(&icon) {
            *used = true;
        }
    }

    /// CreateIcon のアイコンを ([`Cursors::hold`] したものも) 忘れる。
    ///
    /// # 契約
    /// - 後: `icon` はどの種類でもないハンドルになる @test(sake::guests iconclass::the_default_host_matches_windows)
    pub fn release(&mut self, icon: Hcursor) {
        self.created.remove(&icon);
    }

    /// WM_SETICON が大きいアイコンから作る小さいアイコンに、カーソルと同じ並びの新しいハンドルを振る (持つのはウィンドウ、[`sake_user32_core::captionicons::CaptionIcons::is_made`])。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドル (共有のアイコンではない) @test(sake::guests seticon::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    pub fn make_icon(&mut self) -> Option<Hcursor> {
        self.take()
    }

    /// CreateCursor か資源から作ったカーソルのハンドルか。
    ///
    /// # 契約
    /// - 後: [`Cursors::insert`] が振って消えていないハンドルなら真 @test(sake::guests iconown::the_default_host_matches_windows)
    #[must_use]
    pub fn is_created_cursor(&self, handle: Hcursor) -> bool {
        self.cursors.contains_key(&handle)
    }

    /// LoadCursorA が資源から作った共有のカーソルか。
    ///
    /// # 契約
    /// - 後: [`Cursors::loaded`] のハンドルなら真 @test(icons_are_remembered_until_released)
    #[must_use]
    pub fn is_loaded(&self, handle: Hcursor) -> bool {
        self.loaded.values().any(|loaded| *loaded == handle)
    }

    /// 次のハンドルを取る。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドル (最初は FIRST_CURSOR) @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    /// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    fn take(&mut self) -> Option<Hcursor> {
        let handle = Hcursor(if self.next == 0 { FIRST_CURSOR } else { self.next });
        self.next = handle.0.checked_add(2)?;
        Some(handle)
    }

    /// スレッドの今のカーソル。
    ///
    /// # 契約
    /// - 後: 表にあればその値、無ければ [`ARROW`] @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    #[must_use]
    pub fn of(&self, thread: ThreadId) -> Option<Hcursor> {
        self.current.get(&thread).copied().absent(Absent::Unset, Some(ARROW))
    }

    /// どれかのスレッドの今のカーソルか。
    ///
    /// # 契約
    /// - 後: 表のどれかのスレッドの今のカーソルが `cursor` なら真 @test(sake::translated guest::cursor::the_translated_run_matches_windows)
    fn is_current(&self, cursor: Hcursor) -> bool {
        self.current.values().any(|current| *current == Some(cursor))
    }
}
