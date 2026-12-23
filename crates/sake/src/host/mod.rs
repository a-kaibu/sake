//! ホストとの境界。記憶域、時計、コンソールの契約を分けて定める。
//!
//! 実行統括と互換層は、ここの契約だけを通して外へ働きかける。試験では制御できる実装
//! (sake-host-fake の `FakeHost`) に、実際の実行では OS の機能を使う実装 (sake-host-native の `NativeHost`) に差し替える。

pub mod bench;
mod borrow;
pub mod input;
pub mod page;
#[cfg(kani)]
mod proofs;
pub mod scenes;
pub mod virtual_time;

pub use self::page::{Browser, Page, PagePlace, PageView};
pub use self::input::{Button, Ime, Input, InputEvent, Pending, Scan, Vk};

use std::borrow::Cow;

use kome::{Duration, HostError, Instant, InstanceId, IoId, IoOutcome};

use crate::text::{CodePoint, Wtf8};
use crate::win::drawing::Drawing;

/// ホストが開いたファイルの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileToken(pub u64);

/// 記憶域の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    /// ファイルが無い (置かれるはずのディレクトリはある)。
    NotFound,
    /// 途中のディレクトリが無い。
    PathNotFound,
    /// 権限が無い。
    AccessDenied,
    /// ディレクトリをファイルとして開こうとした。
    IsDirectory,
    /// 新しく作るはずのファイルが既にある。
    AlreadyExists,
    /// 消すディレクトリが空でない。
    NotEmpty,
    /// ディレクトリとして消す先がファイル。
    NotDirectory,
    /// それ以外の失敗。互換層はゲストの結果へ対応づけず、実行を止める。
    Failed,
}

impl StorageError {
    /// 全ての失敗。
    pub const ALL: [StorageError; 8] = [
        StorageError::NotFound,
        StorageError::PathNotFound,
        StorageError::AccessDenied,
        StorageError::IsDirectory,
        StorageError::AlreadyExists,
        StorageError::NotEmpty,
        StorageError::NotDirectory,
        StorageError::Failed,
    ];

    /// kome を通すときの番号。
    ///
    /// # 契約
    /// - 後: kome を通すときの、失敗ごとに違う 1 から 8 の番号 @test(storage_errors_round_trip_their_codes)
    #[must_use]
    pub const fn code(self) -> HostError {
        HostError::new(match self {
            StorageError::NotFound => 1,
            StorageError::PathNotFound => 2,
            StorageError::AccessDenied => 3,
            StorageError::IsDirectory => 4,
            StorageError::AlreadyExists => 5,
            StorageError::Failed => 6,
            StorageError::NotEmpty => 7,
            StorageError::NotDirectory => 8,
        })
    }

    /// 番号から戻す。この境界が出していない番号なら `None`。
    ///
    /// # 契約
    /// - 拒む: この境界が出していない番号なら `None` @test(unknown_codes_do_not_come_back)
    /// - 後: `code` がその番号を返す失敗 @test(storage_errors_round_trip_their_codes)
    #[must_use]
    pub fn from_code(code: HostError) -> Option<StorageError> {
        StorageError::ALL.into_iter().find(|error| error.code() == code)
    }
}

/// ファイルが無いときの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Create {
    /// 作らない。無ければ失敗する。
    Never,
    /// 無ければ作る。
    IfMissing,
    /// 必ず新しく作る。既にあれば失敗する。
    New,
}

/// 記憶域の名前の付いたものを作る・消す変更。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// ディレクトリを作る。
    CreateDirectory,
    /// ディレクトリを、上の無いディレクトリごと作る。
    CreateTree,
    /// ディレクトリを消す (空のときだけ)。
    RemoveDirectory,
    /// ファイルを消す。
    RemoveFile,
}

/// 名前の付いたものを別の名前へ移すか、ファイルの中身を別の名前へ写すか ([`Namespace::relocate`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relocate {
    /// 名前を変える (ファイルかディレクトリ、中のものごと)。開いているファイルの識別は移った先を指したまま。
    Move,
    /// ファイルの中身を写す (写す先が在れば、その名前と開いている識別のまま中身を置き換える)。
    Copy,
}

/// 移すか写すかと、移す先・写す先に在るファイルを置き換えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relocation {
    /// 移すか写すか。
    pub how: Relocate,
    /// 先に在るファイルを置き換える。
    pub replace: bool,
}

/// ディレクトリの中の一つ ([`Namespace::list`])。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listed {
    /// 名前 (記憶域に置かれた綴りのまま)。
    pub name: Wtf8,
    /// 種類。
    pub kind: ListedKind,
}

/// ディレクトリの中のものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListedKind {
    /// ファイルとその長さ。
    File {
        /// 長さ (バイト)。
        len: u64,
    },
    /// ディレクトリ。
    Directory,
}

/// ファイルの開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenHow {
    /// 読むか。
    pub read: bool,
    /// 書くか。
    pub write: bool,
    /// 無いときの扱い。
    pub create: Create,
    /// 既にある内容を捨てるか。
    pub truncate: bool,
}

/// 開いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// ファイル。
    pub file: FileToken,
    /// 開く前から在ったか。
    pub existed: bool,
    /// 開いた後 (切り詰めた後) の長さ。
    pub len: u64,
}

/// 記憶域の根からの道筋。名前の大文字と小文字を区別しない照合は、記憶域の実装が行う。
///
/// 名前は WTF-8 ([`Wtf8`]): W 版の関数の名前の対になっていないサロゲートも損なわずに記憶域へ渡す (Windows の
/// NTFS は名前を UTF-16 の単位の並びのまま持つ。guest/lonename.golden)。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HostPath(Vec<Wtf8>);

impl HostPath {
    /// 区切った名前の列から作る。
    ///
    /// # 契約
    /// - 後: 区切った名前の列そのままの道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (部品を持つだけ)
    #[flux_rs::spec(fn(Vec<Wtf8>) -> HostPath)]
    pub const fn new(parts: Vec<Wtf8>) -> HostPath {
        HostPath(parts)
    }

    /// 名前の列。
    ///
    /// # 契約
    /// - 後: 作ったときの名前の列 @test(folding_ignores_case_like_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&Self) -> &[Wtf8])]
    pub fn parts(&self) -> &[Wtf8] {
        &self.0
    }

    /// 大文字と小文字の違いを除いた形 (同じファイルかどうかの照合に使う)。
    ///
    /// # 契約
    /// - 後: 各々の名前の文字を `fold_name` で畳んだ道筋 (冪等) @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn folded(&self) -> FoldedPath {
        FoldedPath(HostPath(self.0.iter().map(fold_name).collect()))
    }
}

/// 大文字と小文字の違いを除いた道筋。同じファイルかどうかの照合と、道筋ごとの表の鍵に使う。[`HostPath::folded`] だけが
/// 作るので、畳んでいない道筋で開いているファイルを照合する誤り (共有の衝突を見落とす) は型で書けない。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FoldedPath(HostPath);

impl FoldedPath {
    /// 畳んだ道筋を取り出す (道筋を自分で組み立てて鍵にする記憶域の表に使う)。
    ///
    /// # 契約
    /// - 後: 各々の名前を畳んだ道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn into_path(self) -> HostPath {
        self.0
    }

    /// 畳んだ名前の列。
    ///
    /// # 契約
    /// - 後: 根からの、畳んだ名前の列 @test(folding_ignores_case_like_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (欄を返すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[Wtf8])]
    pub fn parts(&self) -> &[Wtf8] {
        self.0.parts()
    }

    /// 直ぐ上のディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 根なら `None`
    /// - 後: 終わりの名前を除いた道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn parent(&self) -> Option<FoldedPath> {
        self.parts().split_last().map(|(_, parent)| FoldedPath(HostPath(parent.to_vec())))
    }

    /// `from` の下 (`from` 自身を含む) の道筋なら、`from` を `to` に付け替えた道筋。
    ///
    /// # 契約
    /// - 拒む: `from` で始まらなければ `None`
    /// - 後: `to` に `from` の後の残りの名前を付けた道筋 @test(open_files_follow_the_model)
    #[must_use]
    pub fn rebased(&self, from: &FoldedPath, to: &FoldedPath) -> Option<FoldedPath> {
        let rest = self.parts().strip_prefix(from.parts())?;
        Some(FoldedPath(HostPath(to.parts().iter().chain(rest).cloned().collect())))
    }
}

/// 名前の大文字と小文字の違いを除いた形。
///
/// Windows (NTFS) は名前の UTF-16 の単位を一つずつ大文字の表で写して照合する。表は LCMAP_UPPERCASE と同じ (guest/casemap.golden から作った写し)。Unicode の大文字・小文字の
/// 決まりとは違う: ケルビン記号と k、Ω 記号と ω、ẞ と ß、ǅ と Ǆ、補助面の文字は Windows では別の名前
/// (guest/namecase.golden)。全角の英字・ギリシャ文字・キリル文字・ローマ数字は同じ名前 (guest/sjispath.ja-golden)。
/// 表はサロゲートを写さずサロゲートへも写さないので、対になったサロゲートは対のまま、対になっていないものはそのまま。
///
/// # 契約
/// - 後: 各々の UTF-16 の単位を `fold_unit` で写した名前 (冪等) @test(folding_follows_the_measured_upper_table) @test(sake::guests namecase::the_default_host_matches_windows)
#[must_use]
pub fn fold_name(name: &Wtf8) -> Wtf8 {
    name.map_units(fold_unit)
}

/// 一つの符号点を名前の照合の大文字の表で写す。基本多言語面の文字と対になっていないサロゲートは一単位なので表で写し
/// (表はサロゲートを写さない: 試験 the_upper_table_keeps_surrogates_apart)、補助面の文字はそのまま。
///
/// # 契約
/// - 後: 一単位の符号点は測った大文字の表で写した符号点、補助面の文字はそのまま @test(folding_follows_the_measured_upper_table)
#[must_use]
pub fn fold_code_point(code: CodePoint) -> CodePoint {
    let mut units = Vec::with_capacity(2);
    code.push_units(&mut units);
    match units.as_slice() {
        [unit] => Wtf8::from_units(&[fold_unit(*unit)]).code_points().first().copied().unwrap_or(code),
        _ => code,
    }
}

/// UTF-16 の単位一つを名前の照合の大文字の表で写す (`fold_name` の一単位。Node のホストが JavaScript の名前を
/// 同じ表で畳むのに使う)。
///
/// 篩型で絞らない: 単位も写しも 16 ビットの全ての値をとる
///
/// # 契約
/// - 後: 測った大文字の表で写した単位 @test(folding_follows_the_measured_upper_table)
#[must_use]
#[flux_rs::sig(fn(u16) -> u16)]
pub fn fold_unit(unit: u16) -> u16 {
    crate::win::kernel32::ctype::upper(unit)
}

/// 記憶域への非同期の要求。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// `offset` から最大 `len` バイト読む。
    Read {
        /// ファイル。
        file: FileToken,
        /// 位置。
        offset: u64,
        /// 最大のバイト数。
        len: u32,
    },
    /// `offset` へ `data` を書く。
    Write {
        /// ファイル。
        file: FileToken,
        /// 位置。
        offset: u64,
        /// 内容。
        data: Payload,
    },
    /// ファイルの長さを `len` にする (切り詰めるか、0 で伸ばす。SetEndOfFile)。転送量は 0。
    Resize {
        /// ファイル。
        file: FileToken,
        /// 新しい長さ。
        len: u64,
    },
}

/// 書き込みの内容: 要求を出した時点のゲストのメモリの写し (一つの不変のバッファ) と、まだ書いていない
/// 部分の始まり。
///
/// 非同期の書き込みの間にゲストは元のメモリを変え・解放しうるので、要求の時点の内容を持つ。短い転送の
/// 続き ([`Transfer::after`]) と、ホストへ渡す写し (clone) はバッファを共有し、始まりだけを進める:
/// N バイトを c バイトずつ終えるホストでも、写すのは最初の N バイトだけ (続きごとに残りを写すと
/// O(N²/c)。レビュー ada52fb7 §2)。
#[derive(Clone, Debug)]
pub struct Payload {
    whole: std::rc::Rc<[u8]>,
    start: usize,
}

impl Payload {
    /// `bytes` の全体。
    ///
    /// # 契約
    /// - 後: `bytes` の全体を内容とする (写しは作らない) @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Vec<u8>) -> Payload)]
    pub fn new(bytes: Vec<u8>) -> Payload {
        Payload { whole: bytes.into(), start: 0 }
    }

    /// まだ書いていない内容。
    ///
    /// # 契約
    /// - 後: 始まりから終わりまでの内容 @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    pub fn bytes(&self) -> &[u8] {
        self.whole.get(self.start..).unwrap_or(&[])
    }

    /// 先頭の `done` バイトの後 (バッファを共有する)。
    ///
    /// # 契約
    /// - 拒む: `done` が長さを超えれば `None` @test(a_continuation_starts_where_the_moved_bytes_end)
    /// - 後: 始まりを `done` 進めた内容。バッファは写さない @test(a_partly_completed_write_copies_its_data_once)
    ///
    /// 篩型で絞らない: 済んだ数はどの値でも (残りを返すだけ)
    #[flux_rs::spec(fn(&Self, usize) -> Option<Payload>)]
    fn skip(&self, done: usize) -> Option<Payload> {
        let start = self.start.checked_add(done).filter(|start| *start <= self.whole.len())?;
        Some(Payload { whole: std::rc::Rc::clone(&self.whole), start })
    }
}

impl PartialEq for Payload {
    /// 内容が同じ (バッファの共有や始まりの位置によらない)。
    fn eq(&self, other: &Payload) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for Payload {}

impl Transfer {
    /// 先頭の `done` バイトを転送し終えた後の続き (短い転送の続きとしてランタイムが出す形)。
    ///
    /// # 契約
    /// - 拒む: `done` が長さを超えるか、位置が u64 を超えれば `None` @test(a_continuation_starts_where_the_moved_bytes_end)
    /// - 後: 位置を `done` 進め、長さ (書き込みなら内容の先頭) を `done` 減らした続き。長さを変える要求は `done` が 0 のときだけ同じ要求 (運ぶバイトが無い)。`after(a)` の `after(b)` は `after(a + b)` @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    ///
    /// 篩型で絞らない: 済んだ量はどの値でも (残りを返すだけ)
    #[flux_rs::spec(fn(&Self, u64) -> Option<Transfer>)]
    pub fn after(&self, done: u64) -> Option<Transfer> {
        match self {
            Transfer::Read { file, offset, len } => Some(Transfer::Read {
                file: *file,
                offset: offset.checked_add(done)?,
                len: len.checked_sub(u32::try_from(done).ok()?)?,
            }),
            Transfer::Write { file, offset, data } => Some(Transfer::Write {
                file: *file,
                offset: offset.checked_add(done)?,
                data: data.skip(usize::try_from(done).ok()?)?,
            }),
            Transfer::Resize { file, len } => (done == 0).then_some(Transfer::Resize { file: *file, len: *len }),
        }
    }
}

/// ホストへ出した一つの転送の識別。一つの I/O 要求は、短い転送の続きとして複数の転送に
/// 分かれることがある。`part` で、同じ要求の前の転送の (遅れた・重複した) 通知と区別する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket {
    /// kome の要求。
    pub io: IoId,
    /// 要求の中での番号。0 から数える。
    pub part: u32,
}

/// 終端した転送。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// 転送。
    pub ticket: Ticket,
    /// 結果。
    pub outcome: IoOutcome,
    /// 読んだ内容 (読み出しが成功したときだけ中身がある)。
    pub data: Vec<u8>,
}

/// 記憶域の名前空間: 開く・閉じる・作る・消す・並べる。ホストはその場で答える。
///
/// 中身を運ぶ読み書き ([`Transfers`]) と違い、名前空間の操作はデータを運ばないので、ブラウザのホストでも
/// 手元に持つファイルの一覧 (名前・種類・長さ) から同期で答えられる。互換層 ([`crate::win`]) はホストを
/// [`Immediate`] (名前空間と時計) としてだけ借り、読み書きは kome の I/O 要求を通す ([`Transfers`] は実行統括だけが呼ぶ)。
pub trait Namespace {
    /// ファイルを開く。
    ///
    /// # 契約
    /// - 拒む: 無い、道筋が無い、許されない、ディレクトリ、既にある、他の失敗を `StorageError` で返す
    /// - 後: 開いたファイルの識別と長さ。求めれば作るか切り詰める
    /// - 変える: self, 外のファイル
    /// - 失敗: 変えうる self, 外のファイル — 記録係や台本は失敗の答えも記録し消費する。実ホストは作るか切り詰めた後で止まりうる
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError>;
    /// ディレクトリを作るか、ディレクトリかファイルを消す。
    ///
    /// # 契約
    /// - 拒む: 名前の無い道筋は `AccessDenied`、途中のディレクトリが無ければ `PathNotFound`。作るものが既にあれば `AlreadyExists`。消すものが無ければ `NotFound`、ファイルを消す先がディレクトリなら `IsDirectory`、ディレクトリを消す先がファイルなら `NotDirectory`、空でなければ `NotEmpty`。ホストのそれ以外の失敗はその失敗
    /// - 後: 求めた変更をした @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 変える: self, 外のファイル
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError>;
    /// `from` を `to` へ移すか写す。
    ///
    /// # 契約
    /// - 拒む: 次の順に確かめる。名前の無い道筋 (`from` か `to`) は `AccessDenied`。`from` の途中のディレクトリが無ければ `PathNotFound`、`from` が無ければ `NotFound`。写す元がディレクトリなら `IsDirectory`。`to` の途中のディレクトリが無ければ `PathNotFound`。大文字と小文字を除いて同じ道筋なら、移すのは成功し、写すのは置き換えるなら成功、でなければ `AlreadyExists`。ディレクトリを自分の下へ移すなら `AccessDenied`。先がディレクトリなら、写すか置き換えるなら `IsDirectory`、でなければ `AlreadyExists`。先がファイルで置き換えないなら `AlreadyExists`。ホストのそれ以外の失敗はその失敗
    /// - 後: 移したか写した (同じ道筋を移すなら名前の綴りを `to` のものにする。置き換えるなら、先のファイルをディレクトリでも置き換える)。`to` に在るファイルの長さ (ディレクトリは 0) を返す @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 変える: self, 外のファイル
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError>;
    /// ディレクトリの中のものを並べる。
    ///
    /// # 契約
    /// - 拒む: 途中のディレクトリが無ければ `PathNotFound`、ディレクトリが無ければ `NotFound`、ファイルなら `NotDirectory`。ホストのそれ以外の失敗はその失敗
    /// - 後: ディレクトリの中の各々の名前 (置かれた綴り) と種類 (ファイルは長さも)、名前の順。`.` と `..` は含めない @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 変える: self
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError>;
    /// ファイルを閉じる。未完了の要求が残っていてもよい。
    ///
    /// # 契約
    /// - 後: ファイルを閉じる。未完了の要求が残っていてもよく、その終端は後で [`Transfers::poll`] が返す
    /// - 変える: self
    fn close(&mut self, file: FileToken);
}

/// 記憶域の読み書き: kome の I/O 要求の転送を始め、取り消し、終端を受け取る。実行統括 ([`crate::run`]) だけが呼ぶ。
pub trait Transfers {
    /// 要求を始める。結果は [`Transfers::poll`] で返す。
    ///
    /// # 契約
    /// - 後: 要求を始める。終端は後で [`Transfers::poll`] が一度だけ返す。書き込みはホストのファイルを変えうる
    /// - 変える: self, 外のファイル
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant);
    /// 取消を求める。取消の完了ではない。結果は [`Transfers::poll`] で返す。
    ///
    /// # 契約
    /// - 後: 取消を求める。取消の完了ではなく、終端は後で [`Transfers::poll`] が返す
    /// - 変える: self
    fn cancel(&mut self, io: IoId, now: Instant);
    /// `now` までに終端した要求を一つ取り出す。
    ///
    /// # 契約
    /// - 拒む: `now` までに終端した要求が無ければ `None`
    /// - 後: `now` までに終端した要求を一つ取り出す
    /// - 変える: self
    /// - 失敗: 変えうる self — 記録係や再生係は無いという答えも記録し消費する
    fn poll(&mut self, now: Instant) -> Option<Finished>;
    /// 待っている要求がいつ終端するか。
    ///
    /// # 契約
    /// - 後: 待っている要求が無ければ [`Ready::Idle`]、終端の時刻の分かる要求があればその最も早い時刻 (終端していれば過ぎた時刻) の [`Ready::At`]、待っている要求の終端の時刻がどれも分からなければ [`Ready::Pending`]
    /// - 変える: self
    fn next_ready(&mut self) -> Ready;
    /// 待っている要求のどれかが終端するか、`until` (`None` なら限り無し) が来るまで待つ。
    ///
    /// # 契約
    /// - 前: 待っている要求があるか、`until` がある
    /// - 後: 要求のどれかが終端したか、`until` が来た (既に終端した要求があればすぐ戻る)
    /// - 変える: self
    fn await_ready(&mut self, until: Option<Instant>);
}

/// 受けた時点で要求が終端するホストの [`Transfers::await_ready`]: 待っている終端 `ready` があればすぐ戻り、無ければ `until` まで眠る。
///
/// # 契約
/// - 後: `ready` が `Idle` で `until` があれば `clock` は `until` まで眠った。他は何もしない @test(a_native_wait_without_requests_sleeps_until_the_limit)
/// - 変える: clock
pub fn await_settled(clock: &mut impl Clock, ready: Ready, until: Option<Instant>) {
    if ready == Ready::Idle
        && let Some(until) = until
    {
        clock.sleep_until(until);
    }
}

/// 記憶域の全体 (名前空間と読み書き)。
pub trait Storage: Namespace + Transfers {}

impl<T: Namespace + Transfers + ?Sized> Storage for T {}

/// 待っている要求がいつ終端するか ([`Transfers::next_ready`])。
///
/// 終端の時刻の分からない要求 (実ホストの非同期の読み出し) を、要求が無いこととも、今終端することとも区別する。
/// 前者と取り違えると実行は待つ出来事が無いとして止まり、後者と取り違えると時計を進めずに回り続ける。
///
/// 答えは捨てられない (`#[must_use]` と、ワークスペースの `unused_must_use`・clippy の `let_underscore_must_use`)。
/// 答えを使えば通る:
///
/// ```
/// #![deny(unused_must_use)]
/// fn waits(host: &mut dyn sake::host::Transfers) -> bool {
///     host.next_ready() != sake::host::Ready::Idle
/// }
/// ```
///
/// 答えを文として捨てるとコンパイルできない (`#[must_use]` を外すとこの例が通り、試験が落ちる):
///
/// ```compile_fail
/// #![deny(unused_must_use)]
/// fn drops(host: &mut dyn sake::host::Transfers) {
///     host.next_ready();
/// }
/// ```
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    /// 待っている要求が無い。
    Idle,
    /// 待っている要求があるが、終端の時刻が分からない ([`Transfers::await_ready`] で終端を待つ)。
    Pending,
    /// この時刻に要求が終端する (過ぎていれば既に終端している)。
    At(Instant),
}

/// 壁時計の読み (ゲストの `GetSystemTimeAsFileTime`・`GetTimeZoneInformation` と C のランタイムの `time` が使う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallClock {
    /// 1601 年 1 月 1 日 0 時 (UTC) からの 100 ナノ秒の数 (Windows の FILETIME)。
    pub utc: u64,
    /// UTC から地方時を引いた分 (Windows の TIME_ZONE_INFORMATION の Bias と同じ向き。日本の標準時は -540)。
    pub bias: i32,
}

impl WallClock {
    /// 1970 年 1 月 1 日 0 時 (UTC) の FILETIME。
    pub const EPOCH_1970: u64 = 116_444_736_000_000_000;
    /// 決まった壁時計 (偽のホストと仮想の時計の実ホストの時刻 0): 2026 年 1 月 1 日 0 時 (UTC)、日本の標準時。
    pub const FIXED: WallClock = WallClock { utc: WallClock::EPOCH_1970 + 1_767_225_600 * 10_000_000, bias: -540 };
}

/// 前に知らせた後にした仕事 ([`Clock::ran`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    /// 実行したゲストの命令の数。
    pub steps: u64,
    /// 互換層がゲストの代わりに写した画素の数。
    pub pixels: u64,
}

impl Work {
    /// 命令だけの仕事。
    ///
    /// # 契約
    /// - 後: 命令 `steps` 個と画素 0 個 @test(drawn_pixels_are_reported_once)
    ///
    /// 篩型で絞らない: 数はどの値でも (持つだけ)
    #[must_use]
    #[flux_rs::spec(fn(u64) -> Work)]
    pub const fn steps(steps: u64) -> Work {
        Work { steps, pixels: 0 }
    }
}

/// 互換層が写して、まだホストへ知らせていない画素の数。
#[derive(Debug, Default)]
pub struct Drawn(u64);

impl Drawn {
    /// 画素 `pixels` 個を足す (u64 の上限で止まる)。
    ///
    /// # 契約
    /// - 後: 次の [`Drawn::with`] の画素の数が `pixels` だけ増える @test(drawn_pixels_are_reported_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (上限で止まる)
    #[flux_rs::spec(fn(&mut Self, u64))]
    pub const fn add(&mut self, pixels: u64) {
        self.0 = self.0.saturating_add(pixels);
    }

    /// 命令 `steps` 個と、溜めた画素の仕事。溜めた数は 0 に戻る。
    ///
    /// # 契約
    /// - 後: 溜めた画素は一度だけ知らせる @test(drawn_pixels_are_reported_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (持つだけ)
    #[flux_rs::spec(fn(&mut Self, u64) -> Work)]
    pub const fn with(&mut self, steps: u64) -> Work {
        Work { steps, pixels: core::mem::replace(&mut self.0, 0) }
    }
}

/// 単調時刻と壁時計。
pub trait Clock {
    /// 現在の時刻。
    ///
    /// # 契約
    /// - 後: 今の単調時刻 (前に返した時刻より前にならない)
    /// - 変える: self
    fn now(&mut self) -> Instant;
    /// 現在の壁時計。単調時刻と違い、戻ることも飛ぶこともある。
    ///
    /// # 契約
    /// - 後: 今の壁時計 (戻ることも飛ぶこともある)
    /// - 変える: self
    fn wall(&mut self) -> WallClock;
    /// `at` まで待つ。
    ///
    /// # 契約
    /// - 後: `at` まで待つ (既に過ぎていればすぐ戻る)
    /// - 変える: self
    fn sleep_until(&mut self, at: Instant);
    /// ゲストの命令を実行したことと、その前に互換層がゲストの代わりに画素を写したことを知らせる。
    ///
    /// # 契約
    /// - 後: 前に知らせた後の仕事 `work` を受け取る
    /// - 変える: self
    fn ran(&mut self, work: Work);
}

/// コンソールの出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// 標準出力。
    Out,
    /// 標準エラー出力。
    Err,
}

/// コンソール。
pub trait Console {
    /// `bytes` を全部書く。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `StorageError`
    /// - 後: `bytes` を全て流れへ書いた
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで書いたか、記録係や台本が失敗の答えを記録し消費する
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (書くだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<(), StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError>;
}

/// 実行の継続。
pub trait Control {
    /// 新しく始める実行の識別。同じホストが前に返した識別とは違う値を返す。実行統括は、この
    /// 識別で kome の資源と I/O 要求を発行するので、前の実行が出した要求の (取消の後に遅れて
    /// 届いた) 終端を、新しい実行の要求と取り違えない。
    ///
    /// # 契約
    /// - 後: 同じホストが前に返したものとは違う、新しい実行の識別
    /// - 変える: self
    fn begin(&mut self) -> InstanceId;
    /// ホストがこれ以上の実行を受け付けない (再生が記録と食い違った、など)。実行統括は
    /// 次の判断の前に確かめ、[`crate::end::End::Halted`] で止める。
    ///
    /// # 契約
    /// - 後: ホストがこれ以上の実行を受け付けないか
    /// - 変える: self
    fn halted(&mut self) -> bool;
}

/// 実行の識別を 1 から順に返す数え手。ホストが一つ持ち、[`Control::begin`] に使う。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Runs {
    last: u64,
}

impl Runs {
    /// 次の識別。
    ///
    /// # 契約
    /// - 後: 前より一つ大きい識別 (1 から順、u64 の上限で止まる) @test(runs_never_repeat)
    /// - 変える: self.last
    pub const fn next(&mut self) -> InstanceId {
        self.last = self.last.saturating_add(1);
        InstanceId::new(self.last)
    }
}

/// 音の流れ (開いた出力装置) の識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SoundStream(pub u32);

/// PCM の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundFormat {
    /// サンプリング周波数。
    pub rate: u32,
    /// チャンネル数。
    pub channels: u16,
    /// 一サンプルの表し方。
    pub sample: SoundSample,
}

/// 一サンプルの表し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundSample {
    /// 0x80 を無音とする符号無しの 8 ビット。
    Unsigned8,
    /// 符号付きの 16 ビット (小さい端から)。
    Signed16,
    /// 1.0 を最大の振幅とする単精度の浮動小数点 (小さい端から)。範囲の外の値は、混ぜた後でホストが丸める。
    Float32,
}

impl SoundSample {
    /// 一サンプルのバイト数。
    ///
    /// # 契約
    /// - 後: 表し方ごとの 1・2・4 @test(sake::gui gui::the_gui_scenario_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16{v: 1 <= v && v <= 4})]
    pub const fn bytes(self) -> u16 {
        match self {
            SoundSample::Unsigned8 => 1,
            SoundSample::Signed16 => 2,
            SoundSample::Float32 => 4,
        }
    }

    /// 無音のバイト。
    ///
    /// # 契約
    /// - 後: 符号無しの 8 ビットなら 0x80、他は 0 @test(the_fake_host_follows_the_model)
    #[must_use]
    ///
    /// 篩型で絞らない: 決まった二つの値のどちらか (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> u8)]
    pub const fn silence(self) -> u8 {
        match self {
            SoundSample::Unsigned8 => 0x80,
            SoundSample::Signed16 | SoundSample::Float32 => 0,
        }
    }
}

/// 流れを鳴らす速さ: 形式の周波数に掛ける、有限の正の単精度の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundSpeed(u32);

impl SoundSpeed {
    /// 形式の周波数のまま。
    pub const NORMAL: SoundSpeed = SoundSpeed(0x3F80_0000);

    /// 速さ `ratio`。
    ///
    /// # 契約
    /// - 拒む: 有限の正の数でなければ `None`
    /// - 後: `ratio` をそのまま持つ速さ @test(sake::trace sound_formats_and_speeds_are_read_back)
    ///
    /// 篩型で絞らない: 値はどの値でも (有限の正の数でなければ拒む)
    #[must_use]
    #[flux_rs::spec(fn(f32) -> Option<SoundSpeed>)]
    pub fn new(ratio: f32) -> Option<SoundSpeed> {
        (ratio.is_finite() && ratio > 0.0).then(|| SoundSpeed(ratio.to_bits()))
    }

    /// 周波数に掛ける数。
    ///
    /// # 契約
    /// - 後: 作ったときの数 @test(sake::trace sound_formats_and_speeds_are_read_back)
    #[must_use]
    pub const fn ratio(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// 互換層が鳴らした音。仮想の時計で消費した順に、消費した時刻とともに渡す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sound {
    /// 流れを開いた。
    Open {
        /// 流れ。
        stream: SoundStream,
        /// 形式。
        format: SoundFormat,
    },
    /// サンプルを鳴らした。
    Play {
        /// 流れ。
        stream: SoundStream,
        /// 鳴らし終えた時刻 (仮想の時計)。
        at: Instant,
        /// PCM のバイト。
        bytes: Vec<u8>,
    },
    /// MIDI の音楽を鳴らし始めた。音の合成とテンポどおりの進みはホストの仕事で、ホストは [`Sound::Close`] が来るか
    /// 終わりに着くまで鳴らす。
    Music {
        /// 流れ。
        stream: SoundStream,
        /// 鳴らし始めた時刻 (仮想の時計)。
        at: Instant,
        /// 鳴らし始める所 (音楽の時刻)。
        from: Duration,
        /// 標準 MIDI ファイル (SMF、RMID の RIFF を含む) の全体。
        file: Vec<u8>,
    },
    /// 流れを鳴らす速さを変えた。ホストは、これから渡すサンプルを、形式の周波数に速さを掛けた周波数で鳴らす (開いたときは
    /// [`SoundSpeed::NORMAL`])。周波数の変換はホストの仕事。
    Speed {
        /// 流れ。
        stream: SoundStream,
        /// 速さ。
        speed: SoundSpeed,
    },
    /// 流れを閉じた。
    Close {
        /// 流れ。
        stream: SoundStream,
    },
    /// プロセスの音の大きさを変えた。ホストは、これから鳴らす全ての流れの左右の音に、0xFFFF を 1 とする割合を掛ける。
    Volume {
        /// 左の大きさ。
        left: u16,
        /// 右の大きさ。
        right: u16,
    },
}

/// 音の出力先。実時間の音声の callback へは、[`crate::svc::audio::Ring`] を通して渡す
/// (callback は確保せず、積まれたサンプルを取り出すだけ)。
pub trait Speaker {
    /// 鳴らした音を受け取る。
    ///
    /// # 契約
    /// - 後: 鳴らした音を受け取る
    /// - 変える: self
    fn sound(&mut self, sound: Sound);
}

/// 互換層が見せた画面: 一つのウィンドウのクライアントの画素 (描いた後の EndPaint・ReleaseDC で渡す)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// ウィンドウのハンドル。
    pub window: u32,
    /// 画面の座標のクライアントの左上。
    pub left: i32,
    /// 画面の座標のクライアントの左上。
    pub top: i32,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 見せた時刻 (仮想の時計)。
    pub at: Instant,
    /// 見せた画素。
    pub shown: Shown,
}

/// 見せた画面の画素 (一つ 4 バイトの青・緑・赤・0、上の行から)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// 塗った画素。
    Pixels(Vec<u8>),
    /// Direct3D の描く命令の列。GPU を持つホストは自分で描き、画素の要るホストは [`Shown::pixels`] で塗る。
    Drawing(Box<Drawing>),
}

impl Shown {
    /// 画素のバイト数 (塗らずに分かる)。
    ///
    /// # 契約
    /// - 後: [`Shown::pixels`] の長さ @test(a_hung_drawing_is_painted_when_read)
    ///
    /// 篩型で絞らない: 長さはどの値でも (写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn bytes(&self) -> usize {
        match self {
            Shown::Pixels(pixels) => pixels.len(),
            Shown::Drawing(drawing) => drawing.bytes(),
        }
    }

    /// 画素。描く命令の列なら塗る。
    ///
    /// # 契約
    /// - 後: 上の行からの全ての画素 @test(a_hung_drawing_is_painted_when_read)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Cow<[u8]>)]
    pub fn pixels(&self) -> Cow<'_, [u8]> {
        match self {
            Shown::Pixels(pixels) => Cow::Borrowed(pixels),
            Shown::Drawing(drawing) => Cow::Owned(Drawing::clone(drawing).into_pixels()),
        }
    }

    /// 長さを `bytes` に合わせた画素。
    ///
    /// # 契約
    /// - 後: 長さの同じ物は変わらず、他は画素を切るか 0 を足したもの @test(a_hung_drawing_is_painted_when_read)
    ///
    /// 篩型で絞らない: 長さはどの値でも (合わせるだけ)
    #[flux_rs::spec(fn(Self, usize) -> Self)]
    pub(crate) fn sized(self, bytes: usize) -> Self {
        if self.bytes() == bytes {
            return self;
        }
        let mut pixels = match self {
            Shown::Pixels(pixels) => pixels,
            Shown::Drawing(drawing) => drawing.into_pixels(),
        };
        pixels.resize(bytes, 0);
        Shown::Pixels(pixels)
    }
}

/// 画面の出力先。
pub trait Screen {
    /// 見せた画面を受け取る。
    ///
    /// # 契約
    /// - 後: 見せた画面を受け取る
    /// - 変える: self
    fn frame(&mut self, frame: Frame);
}

/// 互換層からホストへの、ゲストへ何も返さない出力。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// 音。
    Sound(Sound),
    /// 画面。
    Frame(Frame),
    /// HTML の部品。
    Page(Page),
}

/// 出力をホストへ渡す。
///
/// # 契約
/// - 後: 音なら [`Speaker::sound`]、画面なら [`Screen::frame`]、HTML の部品なら [`Browser::page`] へ渡す @test(the_audio_scenario_matches_windows)
/// - 変える: host
pub fn deliver<H: Speaker + Screen + Browser + ?Sized>(host: &mut H, output: Output) {
    match output {
        Output::Sound(sound) => host.sound(sound),
        Output::Frame(frame) => host.frame(frame),
        Output::Page(page) => host.page(page),
    }
}

/// 実行に要るホストの機能の組。
pub trait Host: Storage + Clock + Console + Control + Speaker + Screen + Browser + Input {}

/// 互換層が一度の処理の中で使うホストの機能: 記憶域と時計 ([`crate::win::Env`] の `host`)。
pub trait Services: Storage + Clock {}

/// ホストがその場で答える部分 (記憶域の名前空間と時計)。互換層の [`crate::win::Env`] が借りるのはこれだけで、
/// 読み書きの転送 ([`Transfers`]) は型の上で呼べない。
pub trait Immediate: Namespace + Clock {}

impl<T: Namespace + Clock + ?Sized> Immediate for T {}

impl<T: Storage + Clock> Services for T {}

impl<T: Storage + Clock + Console + Control + Speaker + Screen + Browser + Input> Host for T {}
