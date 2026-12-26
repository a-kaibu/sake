//! クリップボードの状態と規則 (ゲストのメモリにも手続きにも触れない)。関数の処理は `sake-user32`。
//!
//! `T` はスレッドの番号、`H` はウィンドウのハンドル。

use sake_save::Save;

use self::formats::{Source, TextFormat, Texts};

pub mod formats;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// クリップボードの形式の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Format(pub u32);

/// CF_LOCALE。
pub const CF_LOCALE: Format = Format(16);

/// プロセスの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process(pub u32);

/// 置いた Global のメモリの手と、その手の在るプロセス。クリップボードは全てのプロセスで一つだが、手はプロセスごとのブロックを指す
/// ので、手は [`PlacedBlock::within`] でしか取り出せない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct PlacedBlock {
    #[save(1)]
    pid: u32,
    #[save(2)]
    handle: u32,
}

impl PlacedBlock {
    /// プロセス `process` の手 `handle`。
    ///
    /// # 契約
    /// - 後: [`Self::within`] が `process` にだけ `handle` を返す @kani(clipboard_handles_stay_in_their_process)
    ///
    /// 篩型で絞らない: 番号と手はどの値でも (持つだけ)
    #[must_use]
    pub const fn new(process: Process, handle: u32) -> PlacedBlock {
        PlacedBlock { pid: process.0, handle }
    }

    /// プロセス `pid` の中での手。
    ///
    /// # 契約
    /// - 拒む: 他のプロセスのブロックなら `None`
    /// - 後: 置いたときの手 @kani(clipboard_handles_stay_in_their_process)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub const fn within(self, process: Process) -> Option<u32> {
        if self.pid == process.0 { Some(self.handle) } else { None }
    }
}

/// 一つの形式の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Data {
    /// 置いた Global のメモリの手。
    #[save(1)]
    Placed(#[save(1)] PlacedBlock),
    /// 遅い描画 (NULL を置いた)。
    #[save(2)]
    Delayed,
    /// 閉じるときに足した、取るときに他の文字の形式から作る形式。
    #[save(3)]
    Made,
}

/// 一つの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Entry {
    #[save(1)]
    format: Format,
    #[save(2)]
    data: Data,
}

/// 開いている者。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Opener<T, H> {
    #[save(1)]
    thread: T,
    #[save(2)]
    window: Option<H>,
}

/// 中身が変わったことの知らせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Notice<H> {
    /// WM_DRAWCLIPBOARD を送る窓 (鎖の頭)。
    #[save(1)]
    pub viewer: Option<H>,
    /// 知らせに付ける持ち主。
    #[save(2)]
    pub owner: Option<H>,
    /// WM_CLIPBOARDUPDATE を投函する窓 (投函する順)。
    #[save(3)]
    pub listeners: Vec<H>,
    /// WM_CLIPBOARDUPDATE の wParam。
    #[save(4)]
    pub count: u32,
}

/// クリップボード。
#[derive(Debug, Save)]
pub struct Board<T, H> {
    #[save(1)]
    opener: Option<Opener<T, H>>,
    #[save(2)]
    owner: Option<H>,
    #[save(3)]
    entries: Vec<Entry>,
    /// 取るときに作った手 (空にするまで持つ)。
    #[save(4)]
    made: Vec<PlacedBlock>,
    #[save(5)]
    sequence: u32,
    /// 開いてから中身を変えた (閉じるときに知らせる)。
    #[save(6)]
    changed: bool,
    /// WM_RENDERFORMAT で頼んでいる形式。
    #[save(7)]
    rendering: Option<Format>,
    #[save(8)]
    viewer: Option<H>,
    /// 足した順。
    #[save(9)]
    listeners: Vec<H>,
}

impl<T, H> Default for Board<T, H> {
    fn default() -> Self {
        Board { opener: None, owner: None, entries: Vec::new(), made: Vec::new(), sequence: 0, changed: false, rendering: None, viewer: None, listeners: Vec::new() }
    }
}

/// 閉じるときに足す文字の形式 (足す順)。`present` はその形式が在るか。
///
/// # 契約
/// - 後: 文字の形式が一つでも在れば、無い文字の形式だけを CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT の順に選ぶ。一つも無ければ何も選ばない @kani(clipboard_adds_the_missing_text_formats)
///
/// 篩型で絞らない: 真偽はどの組でも (選ぶだけ)
#[must_use]
pub const fn missing_texts(present: Texts) -> [Option<TextFormat>; 3] {
    let Texts { ansi: text, oem, wide } = present;
    if !(text || oem || wide) {
        return [None, None, None];
    }
    [
        if text { None } else { Some(TextFormat::Ansi) },
        if oem { None } else { Some(TextFormat::Oem) },
        if wide { None } else { Some(TextFormat::Wide) },
    ]
}

/// `held` (開いた者が同じスレッドか、とその窓) のとき、`window` で開けるか。
///
/// # 契約
/// - 後: 誰も開いていないか、同じスレッドが同じ窓 (NULL を含む) で開いていれば真 @kani(clipboard_opens_for_one_window)
///
/// 篩型で絞らない: 窓はどの値でも (比べるだけ)
pub fn may_open<H: PartialEq>(held: Option<(bool, Option<H>)>, window: Option<H>) -> bool {
    match held {
        Some((same_thread, opened)) => same_thread && opened == window,
        None => true,
    }
}

impl<T: Copy + PartialEq, H: Copy + PartialEq> Board<T, H> {
    /// 開く。
    ///
    /// # 契約
    /// - 後: 開いていないか、同じスレッドが同じ窓 (NULL を含む) で開いていれば開いて真。他は何も変えずに偽 @test(sake::guests clipboard::the_default_host_matches_windows)
    /// - 変える: self.opener
    pub fn open(&mut self, thread: T, window: Option<H>) -> bool {
        let held = self.opener.map(|opener| (opener.thread == thread, opener.window));
        let free = may_open(held, window);
        if free {
            self.opener = Some(Opener { thread, window });
        }
        free
    }

    /// `thread` が開いているか。
    ///
    /// # 契約
    /// - 後: 開いた者のスレッドが `thread` なら真 @test(sake::guests clipboard::the_default_host_matches_windows)
    pub fn opened_by(&self, thread: T) -> bool {
        self.opener.is_some_and(|opener| opener.thread == thread)
    }

    /// 開いた窓。
    ///
    /// # 契約
    /// - 拒む: 開いていないか NULL で開いたなら `None`
    /// - 後: 開いていて窓を渡していればその窓 @test(sake::guests clipboard::the_default_host_matches_windows)
    pub fn open_window(&self) -> Option<H> {
        self.opener.and_then(|opener| opener.window)
    }

    /// 持ち主。
    ///
    /// # 契約
    /// - 拒む: 空にしていないか、NULL で開いて空にしたか、その窓が無くなれば `None`
    /// - 後: 最後に空にした窓 @test(sake::guests clipboard::the_default_host_matches_windows)
    pub const fn owner(&self) -> Option<H> {
        self.owner
    }

    /// 鎖の頭の見る窓。
    ///
    /// # 契約
    /// - 拒む: 見る窓が無ければ `None`
    /// - 後: SetClipboardViewer と ChangeClipboardChain の決めた頭 @test(sake::guests clipboard2::the_default_host_matches_windows)
    pub const fn viewer(&self) -> Option<H> {
        self.viewer
    }

    /// 鎖の頭を替える。
    ///
    /// # 契約
    /// - 拒む: 前の頭が無ければ `None`
    /// - 後: 頭を `viewer` にし、前の頭を返す @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.viewer
    pub const fn set_viewer(&mut self, viewer: Option<H>) -> Option<H> {
        std::mem::replace(&mut self.viewer, viewer)
    }

    /// 通し番号。
    ///
    /// # 契約
    /// - 後: 空にする・置く・閉じるときに形式を足すたびに一つ進んだ数 @test(sake::guests clipboard2::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 通し番号はどの値でも (一周する)
    pub const fn sequence(&self) -> u32 {
        self.sequence
    }

    /// 形式の数。
    ///
    /// # 契約
    /// - 後: 在る形式の数 @test(sake::guests clipboard::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (数えるだけ)
    pub fn count(&self) -> u32 {
        let mut count: u32 = 0;
        for _ in &self.entries {
            count = count.wrapping_add(1);
        }
        count
    }

    /// `format` の中身。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: `format` の中身 @test(sake::guests clipboard::the_default_host_matches_windows)
    pub fn data(&self, format: Format) -> Option<Data> {
        for entry in &self.entries {
            if entry.format == format {
                return Some(entry.data);
            }
        }
        None
    }

    /// `after` の次の形式 (0 なら最初)。
    ///
    /// # 契約
    /// - 拒む: 最後の形式か無い形式の次なら `None`
    /// - 後: 足した順の次の形式 @test(sake::guests clipboard::the_default_host_matches_windows)
    pub fn following(&self, after: Format) -> Option<Format> {
        let mut found = after == Format(0);
        for entry in &self.entries {
            if found {
                return Some(entry.format);
            }
            found = entry.format == after;
        }
        None
    }

    /// 文字の形式を作る元 (置いたか遅い描画の形式だけ)。
    ///
    /// # 契約
    /// - 拒む: 置いた文字の形式が無ければ `None`
    /// - 後: [`formats::source`] の選ぶ元 @test(sake::guests clipboard2::the_default_host_matches_windows)
    pub fn source(&self, wanted: TextFormat) -> Option<Source> {
        formats::source(wanted, Texts { ansi: self.real(TextFormat::Ansi), oem: self.real(TextFormat::Oem), wide: self.real(TextFormat::Wide) })
    }

    /// 置いたか遅い描画の文字の形式が在るか。
    ///
    /// # 契約
    /// - 後: 在って、足した形式でなければ真 @test(sake::guests clipboard2::the_default_host_matches_windows)
    fn real(&self, format: TextFormat) -> bool {
        matches!(self.data(format.format()), Some(Data::Placed(_) | Data::Delayed))
    }

    /// 空にし、開いた窓を持ち主にする。手放す手を返す。
    ///
    /// # 契約
    /// - 後: 形式が無く、持ち主は開いた窓 (NULL で開いたなら無し)。通し番号は一つ進む。置いた手と作った手を一度ずつ返す @test(sake::guests clipboard::the_default_host_matches_windows)
    /// - 変える: self.changed, self.entries, self.made, self.owner, self.rendering, self.sequence
    ///
    /// 篩型で絞らない: 手はどの値でも (返すだけ)
    #[flux_rs::spec(fn(self: &mut Self) -> Vec<PlacedBlock>)]
    pub fn empty(&mut self) -> Vec<PlacedBlock> {
        let mut freed = std::mem::take(&mut self.made);
        for entry in std::mem::take(&mut self.entries) {
            if let Data::Placed(handle) = entry.data
                && !freed.contains(&handle)
            {
                freed.push(handle);
            }
        }
        self.owner = self.open_window();
        self.rendering = None;
        self.changed = true;
        self.sequence = self.sequence.wrapping_add(1);
        freed
    }

    /// 形式の中身を置く (在ればその場所で替える)。手放す前の手を返す。
    ///
    /// # 契約
    /// - 拒む: 手放す手が無ければ `None`
    /// - 後: `format` の中身は `data`。WM_RENDERFORMAT で頼んだ形式なら通し番号も変えた印も変えず、他は通し番号を一つ進めて変えた印を付ける。替えた前の手が他に使われていなければ返す @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.changed, self.entries, self.sequence
    ///
    /// 篩型で絞らない: 形式と手はどの値でも (持つだけ)
    #[flux_rs::spec(fn(self: &mut Self, Format, Data) -> Option<PlacedBlock>)]
    pub fn place(&mut self, format: Format, data: Data) -> Option<PlacedBlock> {
        let mut old = None;
        let mut replaced = false;
        for entry in &mut self.entries {
            if entry.format == format {
                old = Some(std::mem::replace(&mut entry.data, data));
                replaced = true;
            }
        }
        if !replaced {
            self.entries.push(Entry { format, data });
        }
        if self.rendering != Some(format) {
            self.changed = true;
            self.sequence = self.sequence.wrapping_add(1);
        }
        let Some(Data::Placed(handle)) = old else { return None };
        let kept = self.entries.iter().any(|entry| entry.data == Data::Placed(handle));
        if kept { None } else { Some(handle) }
    }

    /// WM_RENDERFORMAT で頼む形式を覚える (`None` なら戻った)。
    ///
    /// # 契約
    /// - 後: 頼んでいる形式は `format` @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.rendering
    pub const fn render(&mut self, format: Option<Format>) {
        self.rendering = format;
    }

    /// 取るときに作った手を持つ。
    ///
    /// # 契約
    /// - 後: 次に空にするときに `handle` を返す。CF_LOCALE は置いた形式と同じになり、次も同じ手を取れる @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.entries, self.made
    ///
    /// 篩型で絞らない: 手はどの値でも (持つだけ)
    #[flux_rs::spec(fn(self: &mut Self, Format, PlacedBlock))]
    pub fn keep(&mut self, format: Format, handle: PlacedBlock) {
        if format == CF_LOCALE {
            for entry in &mut self.entries {
                if entry.format == format {
                    entry.data = Data::Placed(handle);
                }
            }
        } else {
            self.made.push(handle);
        }
    }

    /// 閉じる。中身が変わっていれば、文字の形式を足して知らせを返す。
    ///
    /// # 契約
    /// - 拒む: 中身が変わっていなければ `None` (閉じる)
    /// - 後: 開いた者はいない。変わっていれば [`Self::complete`] した [`Self::notice`] @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.changed, self.entries, self.opener, self.sequence
    pub fn close(&mut self) -> Option<Notice<H>> {
        self.opener = None;
        if !self.changed {
            return None;
        }
        self.complete();
        Some(self.notice())
    }

    /// 無い文字の形式を足す。
    ///
    /// # 契約
    /// - 後: 文字の形式が在れば、CF_LOCALE (無ければ) と [`missing_texts`] を足し、足すたびに通し番号を一つ進める @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.entries, self.sequence
    fn complete(&mut self) {
        let has = |format: TextFormat| self.data(format.format()).is_some();
        let missing = missing_texts(Texts { ansi: has(TextFormat::Ansi), oem: has(TextFormat::Oem), wide: has(TextFormat::Wide) });
        let any = has(TextFormat::Ansi) || has(TextFormat::Oem) || has(TextFormat::Wide);
        if any && self.data(CF_LOCALE).is_none() {
            self.add(CF_LOCALE);
        }
        for format in missing.into_iter().flatten() {
            self.add(format.format());
        }
    }

    /// 持ち主を壊した知らせを送り終えた。開いていれば無い文字の形式を足す (閉じていれば足さない)。
    ///
    /// # 契約
    /// - 後: 開いていれば [`Self::complete`]、閉じていれば何も変えない @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.entries, self.sequence
    pub fn disowned(&mut self) {
        if self.opener.is_some() {
            self.complete();
        }
    }

    /// 作る形式を足す。
    ///
    /// # 契約
    /// - 後: 最後に `format` が在り、通し番号は一つ進む @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.entries, self.sequence
    fn add(&mut self, format: Format) {
        self.entries.push(Entry { format, data: Data::Made });
        self.sequence = self.sequence.wrapping_add(1);
    }

    /// 今の中身の知らせ。知らせた後は、また変えるまで閉じても知らせない (開いている間に見る窓を替えたとき)。
    ///
    /// # 契約
    /// - 後: 見る窓・持ち主・後に足した順の知らせる窓・形式の数。変えた印は無い @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.changed
    pub fn notice(&mut self) -> Notice<H> {
        self.changed = false;
        let mut listeners = self.listeners.clone();
        listeners.reverse();
        Notice { viewer: self.viewer, owner: self.owner, listeners, count: self.count() }
    }

    /// 持ち主が壊れる: 描いていない形式と、作る元の無くなった文字の形式を外す。開いていれば開いたまま。
    ///
    /// # 契約
    /// - 拒む: 描いていない形式が無く、変えた印も無ければ `None` (持ち主は外す)
    /// - 後: 持ち主が無い。描いていない形式が在ったなら、それと、置いた文字の形式が残らないときの足した文字の形式 (CF_LOCALE は残る) を外し、通し番号を一つ進める。外したか、開いて変えていれば知らせ (送った後で [`Self::disowned`] を呼ぶ) @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.changed, self.entries, self.owner, self.sequence
    pub fn disown(&mut self) -> Option<Notice<H>> {
        self.owner = None;
        let before = self.entries.len();
        self.entries.retain(|entry| entry.data != Data::Delayed);
        if self.entries.len() != before {
            if self.source(TextFormat::Ansi).is_none() && self.source(TextFormat::Wide).is_none() {
                self.entries.retain(|entry| entry.data != Data::Made || entry.format == CF_LOCALE);
            }
            self.sequence = self.sequence.wrapping_add(1);
            self.changed = true;
        }
        if self.changed { Some(self.notice()) } else { None }
    }

    /// 窓が無くなった。その窓で開いていれば、知らせも形式も足さずに閉じる。
    ///
    /// # 契約
    /// - 後: 持ち主・見る窓・知らせる窓・開いた窓に `hwnd` が無い。変えた印は残る @test(sake::guests clipboard2::the_default_host_matches_windows)
    /// - 変える: self.listeners, self.opener, self.owner, self.viewer
    pub fn forget(&mut self, hwnd: H) {
        if self.viewer == Some(hwnd) {
            self.viewer = None;
        }
        self.listeners.retain(|listener| *listener != hwnd);
        if self.owner == Some(hwnd) {
            self.owner = None;
        }
        if self.open_window() == Some(hwnd) {
            self.opener = None;
        }
    }

    /// `hwnd` が持ち主か開いた窓か。
    ///
    /// # 契約
    /// - 後: 壊すときに知らせることのある窓なら真 @test(sake::guests clipboard2::the_default_host_matches_windows)
    pub fn holds(&self, hwnd: H) -> bool {
        self.owner == Some(hwnd) || self.open_window() == Some(hwnd)
    }

    /// 窓 `windows` を持つスレッド `thread` が (メッセージを送らずに) 終わる。知らせる相手のいる変化があったか。
    ///
    /// # 契約
    /// - 後: 持ち主・見る窓・知らせる窓に `windows` が無く、描いていない `windows` の形式も無く、`thread` は開いていない。知らせる相手のいる変化があれば真 @test(sake::guests clipboard::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 窓はいくつでも (一つずつ外すだけ)
    #[flux_rs::spec(fn(self: &mut Self, T, &[H]) -> bool)]
    pub fn quit(&mut self, thread: T, windows: &[H]) -> bool {
        let mut heard = false;
        for window in windows {
            if self.owner == Some(*window)
                && let Some(notice) = self.disown()
            {
                heard |= notice.heard();
                self.disowned();
            }
            self.forget(*window);
        }
        if self.opened_by(thread) {
            self.opener = None;
        }
        heard
    }

    /// 知らせる窓を足す。
    ///
    /// # 契約
    /// - 後: 無ければ最後に足して真、在れば何も変えずに偽 @test(sake::guests clipboard::the_default_host_matches_windows)
    /// - 変える: self.listeners
    pub fn listen(&mut self, hwnd: H) -> bool {
        if self.listeners.contains(&hwnd) {
            return false;
        }
        self.listeners.push(hwnd);
        true
    }

    /// 知らせる窓を外す。
    ///
    /// # 契約
    /// - 後: 在れば外して真、無ければ偽 @test(sake::guests clipboard::the_default_host_matches_windows)
    /// - 変える: self.listeners
    pub fn ignore(&mut self, hwnd: H) -> bool {
        let before = self.listeners.len();
        self.listeners.retain(|listener| *listener != hwnd);
        self.listeners.len() != before
    }
}

impl<H: Copy> Notice<H> {
    /// 知らせる相手がいるか。
    ///
    /// # 契約
    /// - 後: 見る窓か知らせる窓が在れば真 @test(sake::guests clipboard2::the_default_host_matches_windows)
    const fn heard(&self) -> bool {
        self.viewer.is_some() || !self.listeners.is_empty()
    }
}
