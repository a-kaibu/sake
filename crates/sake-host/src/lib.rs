//! ホストとの境界。記憶域、時計、コンソールの契約を分けて定める。
//!
//! 実行統括と互換層は、ここの契約だけを通して外へ働きかける。試験では制御できる実装
//! (sake-host-fake の `FakeHost`) に、実際の実行では OS の機能を使う実装 (sake-host-native の `NativeHost`) に差し替える。

mod borrow;
pub mod input;
pub mod page;
#[cfg(kani)]
mod proofs;
pub mod ring;
pub mod screen;
pub mod virtual_time;

pub use self::screen::{Border, Frame};
pub use self::page::{Browser, Page, PagePlace, PageView};
pub use self::input::{Button, Ime, Input, InputEvent, Pending, Scan, Vk};

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input as Part, LoadError, Save, Writer};
use sake_ordered::BTreeMap;

use kome::{Duration, Instant, IoId, IoOutcome};

use sake_text::{CodePoint, Wtf8};
pub use sake_core::host::{Clock, Console, Control, Resume, Runs, StorageError, Stream, WallClock, Work, Written};
pub use sake_raster::shown::Shown;
mod name;
pub use name::{HostPath, FoldedPath, Parts, fold_name, fold_code_point, fold_unit};
mod file;
pub use file::{UNREAD, FileToken, Reopened, Create, Change, Relocate, Relocation, Listed, ListedKind, OpenHow, FileIdentity, Opened};
mod transfer;
pub use transfer::{Transfer, Payload, Ticket, Finished};
mod sound;
pub use sound::{SoundStream, SoundFormat, SoundSample, SoundSpeed, Sound};

/// 記憶域の名前空間: 開く・閉じる・作る・消す・並べる。ホストはその場で答える。
///
/// 中身を運ぶ読み書き ([`Transfers`]) と違い、名前空間の操作はデータを運ばないので、ブラウザのホストでも
/// 手元に持つファイルの一覧 (名前・種類・長さ) から同期で答えられる。互換層 (`sake::win`) はホストを
/// [`Immediate`] (名前空間と時計) としてだけ借り、読み書きは kome の I/O 要求を通す ([`Transfers`] は実行統括だけが呼ぶ)。
pub trait Namespace {
    /// ファイルを開く。
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError>;
    /// ディレクトリを作るか、ディレクトリかファイルを消す。
    ///
    /// # 契約
    /// - 拒む: 名前の無い道筋は `AccessDenied`、途中のディレクトリが無ければ `PathNotFound`。作るものが既にあれば `AlreadyExists`。消すものが無ければ `NotFound`、ファイルを消す先がディレクトリなら `IsDirectory`、ディレクトリを消す先がファイルなら `NotDirectory`、空でなければ `NotEmpty`。ホストのそれ以外の失敗はその失敗
    /// - 後: 求めた変更をした @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError>;
    /// `from` を `to` へ移すか写す。
    ///
    /// # 契約
    /// - 拒む: 次の順に確かめる。名前の無い道筋 (`from` か `to`) は `AccessDenied`。`from` の途中のディレクトリが無ければ `PathNotFound`、`from` が無ければ `NotFound`。写す元がディレクトリなら `IsDirectory`。`to` の途中のディレクトリが無ければ `PathNotFound`。大文字と小文字を除いて同じ道筋なら、移すのは成功し、写すのは置き換えるなら成功、でなければ `AlreadyExists`。ディレクトリを自分の下へ移すなら `AccessDenied`。先がディレクトリなら、写すか置き換えるなら `IsDirectory`、でなければ `AlreadyExists`。先がファイルで置き換えないなら `AlreadyExists`。ホストのそれ以外の失敗はその失敗
    /// - 後: 移したか写した (同じ道筋を移すなら名前の綴りを `to` のものにする。置き換えるなら、先のファイルをディレクトリでも置き換える)。`to` に在るファイルの長さ (ディレクトリは 0) を返す @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError>;
    /// ファイル `existing` の中身を指す名前 `name` を足す (ハードリンク)。どの名前から読み書きしても同じ中身。
    ///
    /// # 契約
    /// - 拒む: 次の順に確かめる。名前の無い道筋 (`existing` か `name`) は `AccessDenied`。`existing` の途中のディレクトリが無ければ `PathNotFound`、`existing` が無ければ `NotFound`、ディレクトリなら `IsDirectory`。`name` の途中のディレクトリが無ければ `PathNotFound`、`name` が (ディレクトリでも) 在れば `AlreadyExists`。ホストのそれ以外の失敗はその失敗
    /// - 後: `name` は `existing` と同じ中身を指し、中身のリンクの数は一つ増える。名前の一つを消しても、他の名前の中身は残る @test(links_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError>;
    /// `path` のファイルの見分け。
    ///
    /// # 契約
    /// - 拒む: 途中のディレクトリが無ければ `PathNotFound`、無ければ `NotFound`。ホストのそれ以外の失敗はその失敗
    /// - 後: ファイルは中身の見分け (同じ中身を指す名前は同じ `node`)、ディレクトリは `None` @test(links_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError>;
    /// ディレクトリの中のものを並べる。
    ///
    /// # 契約
    /// - 拒む: 途中のディレクトリが無ければ `PathNotFound`、ディレクトリが無ければ `NotFound`、ファイルなら `NotDirectory`。ホストのそれ以外の失敗はその失敗
    /// - 後: ディレクトリの中の各々の名前 (置かれた綴り) と種類 (ファイルは長さも)、名前の順。`.` と `..` は含めない @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 変えうる self — 記録係や台本は失敗の答えも記録し消費する
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError>;
    /// ファイルを閉じる。未完了の要求が残っていてもよい。
    fn close(&mut self, file: FileToken);
}

/// 記憶域の読み書き: kome の I/O 要求の転送を始め、取り消し、終端を受け取る。実行統括 (`sake::run`) だけが呼ぶ。
pub trait Transfers {
    /// 要求を始める。結果は [`Transfers::poll`] で返す。
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant);
    /// 取消を求める。取消の完了ではない。結果は [`Transfers::poll`] で返す。
    fn cancel(&mut self, io: IoId, now: Instant);
    /// `now` までに終端した要求を一つ取り出す。
    fn poll(&mut self, now: Instant) -> Option<Finished>;
    /// 待っている要求がいつ終端するか。
    fn next_ready(&mut self) -> Ready;
    /// 待っている要求のどれかが終端するか、`until` (`None` なら限り無し) が来るまで待つ。
    fn await_ready(&mut self, until: Option<Instant>);
}

/// 受けた時点で要求が終端するホストの [`Transfers::await_ready`]: 待っている終端 `ready` があればすぐ戻り、無ければ `until` まで眠る。
///
/// # 契約
/// - 後: `ready` が `Idle` で `until` があれば `clock` は `until` まで眠った。他は何もしない @test(a_native_wait_without_requests_sleeps_until_the_limit)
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
/// fn waits(host: &mut dyn sake_host::Transfers) -> bool {
///     host.next_ready() != sake_host::Ready::Idle
/// }
/// ```
///
/// 答えを文として捨てるとコンパイルできない (`#[must_use]` を外すとこの例が通り、試験が落ちる):
///
/// ```compile_fail
/// #![deny(unused_must_use)]
/// fn drops(host: &mut dyn sake_host::Transfers) {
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

/// 互換層が写して、まだホストへ知らせていない画素の数。
#[derive(Debug, Default, Save)]
pub struct Drawn(u64);

impl Drawn {
    /// 画素 `pixels` 個を足す (u64 の上限で止まる)。
    ///
    /// # 契約
    /// - 後: 次の [`Drawn::with`] の画素の数が `pixels` だけ増える @test(drawn_pixels_are_reported_once)
    #[flux_rs::spec(fn(&mut Self, u64))]
    pub const fn add(&mut self, pixels: u64) {
        self.0 = self.0.saturating_add(pixels);
    }

    /// 命令 `steps` 個と、溜めた画素の仕事。溜めた数は 0 に戻る。
    ///
    /// # 契約
    /// - 後: 溜めた画素は一度だけ知らせる @test(drawn_pixels_are_reported_once)
    #[flux_rs::spec(fn(&mut Self, u64) -> Work)]
    pub const fn with(&mut self, steps: u64) -> Work {
        Work { steps, pixels: core::mem::replace(&mut self.0, 0) }
    }
}

/// 音の出力先。実時間の音声の callback へは、[`crate::ring::Ring`] を通して渡す
/// (callback は確保せず、積まれたサンプルを取り出すだけ)。
pub trait Speaker {
    /// 鳴らした音を受け取る。
    fn sound(&mut self, sound: Sound);
}

/// 画面の出力先。
pub trait Screen {
    /// 見せた画面を受け取る。
    fn frame(&mut self, frame: Frame);
    /// 見せた枠を受け取る。
    fn border(&mut self, border: Border);
}

/// 互換層からホストへの、ゲストへ何も返さない出力。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// 音。
    Sound(Sound),
    /// 画面。
    Frame(Frame),
    /// ウィンドウの枠 (GetWindowDC を使うプログラムだけなので、出力の大きさを増やさないように置き場を分ける)。
    Border(Box<Border>),
    /// HTML の部品。
    Page(Page),
}

/// 出力をホストへ渡す。
///
/// # 契約
/// - 後: 音なら [`Speaker::sound`]、画面なら [`Screen::frame`]、枠なら [`Screen::border`]、HTML の部品なら [`Browser::page`] へ渡す @test(the_audio_scenario_matches_windows)
pub fn deliver<H: Speaker + Screen + Browser + ?Sized>(host: &mut H, output: Output) {
    match output {
        Output::Sound(sound) => host.sound(sound),
        Output::Frame(frame) => host.frame(frame),
        Output::Border(border) => host.border(*border),
        Output::Page(page) => host.page(page),
    }
}

/// 実行に要るホストの機能の組。
pub trait Host: Storage + Clock + Console + Control + Speaker + Screen + Browser + Input {}

/// 互換層が一度の処理の中で使うホストの機能: 記憶域と時計 (`sake::win::Env` の `host`)。
pub trait Services: Storage + Clock {}

/// ホストがその場で答える部分 (記憶域の名前空間と時計)。互換層の `sake::win::Env` が借りるのはこれだけで、
/// 読み書きの転送 ([`Transfers`]) は型の上で呼べない。
pub trait Immediate: Namespace + Clock {}

impl<T: Namespace + Clock + ?Sized> Immediate for T {}

impl<T: Storage + Clock> Services for T {}

impl<T: Storage + Clock + Console + Control + Speaker + Screen + Browser + Input> Host for T {}
