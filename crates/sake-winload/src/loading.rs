//! 実行中の DLL の読み込みと解放 (kernel32 の `LoadLibraryA`・`LoadLibraryW`・`LoadLibraryExA`・`LoadLibraryExW`・`FreeLibrary`)。
//!
//! 表の DLL は台帳 ([`Ledger`]) の数だけが変わる ([`tables`])。ゲストの DLL の読み込みは三つの段を順に進む。
//! 1. ファイルを読む: 名前の DLL と、それが import する読み込んでいない DLL を、探す所の順に記憶域で探し、一つずつ全体を読む
//!    ([`fetch`])。どれかが無いかイメージでなければ、何も置かずに断る。
//! 2. 全て読めたら、依存の先から順に置いて import を結び ([`Errand::Place`])、その順に DllMain を DLL_PROCESS_ATTACH (三つ目の
//!    引数は NULL) で呼ぶ ([`tell`])。
//! 3. 呼び終えたら基底を返す。DllMain が FALSE を返したら、終わりの知らせをして外し、断る。
//!
//! `FreeLibrary` は読み込んだ数を減らし、どの読み込みからも import を辿って着かなくなった DLL に、放した DLL から import を
//! 深さ優先に辿る順 ([`crate::modules::leaving`]) で DLL_PROCESS_DETACH を知らせてから外す。
//!
//! Windows のローダは一つの錠の中で動く。ゲストの DLL を変える前に錠に入り ([`Errand::Enter`])、答える前に出る。

use sake_core::end::Broken;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::Ledger;
use sake_kernel32_core::ledger::deeds::Deeds;
use sake_kernel32_core::ledger::left::Left;
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Answer, Ask, Halt, Step};
use sake_winapi::word::Word;
use sake_winfiles::directories::Directories;
use sake_winfiles::whole::{ReadWhole, Unread};

use crate::finding::ex::count_guest;
use crate::finding::procs::{self, Exports, Unlisted};
use crate::modules::leaving::Leaving;
use crate::modules::{Counting, Placed};

pub mod calls;
mod datafile;
mod fetch;
mod tables;
mod tell;
#[cfg(test)]
mod tests;

pub use datafile::{DataFile, Opened};
pub use fetch::{Found, Plug};
use fetch::{Fetch, Reading};
pub(crate) use calls::{plain, read_name, read_text};
use tables::Entering;
use tell::{Attaching, Detaching};

/// 読み込みと解放の決まりが借りる、プロセスの状態。
pub trait Loading: Directories + Exports {
    /// 実行ファイル。
    fn exe(&self) -> Exe<'_>;
    /// 番地の幅。
    fn word(&self) -> Word;
    /// 読み込んだゲストの DLL `name`。
    fn placed(&self, name: &str) -> Option<&Placed>;
    /// 基底が `base` の読み込んだゲストの DLL。
    fn placed_at(&self, base: Hinstance) -> Option<&Placed>;
    /// 基底が `base` の DLL の読み込んだ数を `counting` のとおりに変える ([`crate::modules::Modules::count`])。
    ///
    /// # Errors
    ///
    /// 読み込んでいないか、数があふれれば止まる。
    fn count(&mut self, base: Hinstance, counting: Counting) -> Result<(), Halt>;
    /// 基底が `base` の DLL を一つ放す ([`crate::modules::Modules::release`])。
    ///
    /// # Errors
    ///
    /// 読み込んでいなければ止まる。
    fn release(&mut self, base: Hinstance) -> Result<Leaving, Halt>;
    /// 完全な名前が `path` の読み込んだゲストの DLL の基底 (大文字と小文字は区別しない)。
    fn placed_path(&self, path: &str) -> Option<Hinstance>;
    /// ".dll" を外した名前が `stem` の読み込んだゲストの DLL の基底。
    fn placed_stem(&self, stem: &str) -> Option<Hinstance>;
    /// 番地 `at` を含む、実行ファイルかゲストの DLL の像の基底。
    fn image_at(&self, at: Va) -> Option<Hinstance>;
    /// 基底が `base` の DLL にスレッドの初めと終わりを知らせなくする ([`crate::modules::Modules::silence`])。
    ///
    /// # Errors
    ///
    /// 読み込んでいなければ止まる。
    fn silence(&mut self, base: Hinstance) -> Result<(), Halt>;
    /// 名前だけの読み込みで、実行ファイルと同じ所を探すか (SetDefaultDllDirectories)。
    fn search_exe_dir(&mut self, searched: bool);
    /// プロセスに読み込まれている DLL の全てが分かるか。
    fn present_known(&self) -> bool;
    /// 表の DLL の台帳。
    fn ledger(&self) -> &Ledger;
    /// 表の DLL の台帳を変える。
    fn ledger_mut(&mut self) -> &mut Ledger;
    /// DLL を読み込む動作のうち、したもの。
    fn deeds(&self) -> Deeds;
    /// 名前 `name` の DLL を、実行ファイルと同じ所か C のランタイムとして持つか。
    fn beside_exe(&self, name: &str) -> bool;
    /// 互換層が表で作る DLL `stem` があるか。
    fn served(&self, stem: &str) -> bool;
    /// 名前 `name` が sake の C のランタイムか。
    fn runtime(&self, name: &str) -> bool;
    /// 名前 `name` が、表の DLL でもある C のランタイム (quartz.dll) か。一緒に読み込まれる DLL と最後のエラーは表の DLL と同じに決まる。
    fn table_runtime(&self, name: &str) -> bool;
    /// 表の DLL `stem` を初めて読み込むと最後のエラーに残る値の決まり。
    fn left_rule(&self, stem: &str) -> Option<Left>;
    /// 表の DLL `stem` のページの基底 (初めてなら置く)。
    ///
    /// # Errors
    ///
    /// ページを置けなければ止まる。
    fn page(&mut self, stem: &str) -> Result<Hinstance, Halt>;
    /// 読んだデータファイル `data` を写像にして置き、放すまで共有の条件と共に覚える。答えは置いた基底で、置けなければ `None`。
    ///
    /// # Errors
    ///
    /// 内部の障害で止まる。
    fn hold_data(&mut self, data: DataFile) -> Result<Option<u32>, Halt>;
    /// 基底 `base` のデータファイルを外して忘れる。覚えていなければ偽。
    ///
    /// # Errors
    ///
    /// 見え方を外せなければ止まる。
    fn drop_data(&mut self, base: Hinstance) -> Result<bool, Halt>;
    /// ローダの錠から一つ出て、空けば待つスレッドを起こす。
    ///
    /// # Errors
    ///
    /// 錠を持っていなければ止まる。
    fn leave(&mut self) -> Result<(), Halt>;
}

/// 実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exe<'a> {
    /// 基底。
    pub base: Hinstance,
    /// ファイルの名前。
    pub file: &'a str,
    /// 完全な名前。
    pub path: &'a str,
    /// TLS の関数を持つ。
    pub notices: bool,
    /// 名前だけの読み込みで、実行ファイルと同じ所を探さない (SetDefaultDllDirectories)。
    pub unsearched: bool,
}

/// 読み込みと解放の途中で土台に頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// ローダの錠に入る。他のスレッドが持っていれば、空くのを待ってから関数を初めからやり直す (入る前は何も変えていない)。
    Enter,
    /// ファイルの全体を読む。
    Read(ReadWhole),
    /// 読んだ DLL を依存の先から置く。
    Place(Placing),
    /// DLL をこの順に外す。
    Remove(Vec<String>),
    /// DllMain を呼ぶ。
    Tell(Invoke),
    /// 読み込んでいないものになった表の DLL の状態を捨てる。
    Unloaded(String),
    /// 実行ファイルの manifest が求めるコモンコントロールの版を調べる。
    Controls,
    /// 呼んだスレッドをこの終了コードで終える。答えは返らない。
    Exit(u32),
}

/// 置く DLL。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placing {
    /// 読み込む DLL の名前。
    pub root: String,
    /// 読んだ DLL (名前から)。
    pub found: Found,
    /// 実行ファイルと同じ所の DLL を使わない (LOAD_WITH_ALTERED_SEARCH_PATH)。
    pub altered: bool,
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// 済んだ ([`Errand::Enter`]・[`Errand::Remove`]・[`Errand::Unloaded`])。
    Done,
    /// 読んだ中身か、読めない訳。
    Read(Result<Vec<u8>, Unread>),
    /// 置いた DLL の名前 (初期化の順)。
    Placed(Vec<String>),
    /// DllMain の戻り値。
    Told(u32),
    /// コモンコントロールが版 6 か。測っていない manifest は `None`。
    Controls(Option<bool>),
}

impl Ask for Errand {
    type Reply = Reply;
}

/// 頼みが済んだ後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 錠に入った。読み込んだ DLL (名前) をもう一度数える。
    Again(String),
    /// 錠に入った。探し始める。
    Seek(Fetch),
    /// 錠に入った。決まった道筋のファイルを読む。
    Open(Reading),
    /// 錠に入った。DLL を一つ放す。
    Release(u32),
    /// 錠に入った。DLL をこのとおりに数える。
    Count(u32, Counting),
    /// 錠に入った。DLL を一つ放し、スレッドをこの終了コードで終える。
    Last(u32, u32),
    /// ファイルを読んだ。
    Reading(Reading),
    /// DLL を置いた (読み込む名前と、終わりの最後のエラー)。
    Placed(String, Option<WinError>),
    /// 初めを知らせた。
    Attaching(Attaching),
    /// 初めを知らせなかった DLL を外した。終わりを知らせ始める。
    Undo(Detaching),
    /// 終わりを知らせた。
    Detaching(Detaching),
    /// 外し終えた。錠を出て答える。
    Gone(Answer),
    /// 表の DLL の状態を捨てた。
    Unloaded(Answer),
    /// 表の DLL の状態を捨てた。スレッドをこの終了コードで終える。
    Leave(u32),
    /// スレッドを終えた。
    Exited,
    /// 表の DLL のパスのための版を調べた。
    Entering(Entering),
    /// comctl32 の、版 5.82 に無い入口のための版を調べた。
    Unlisted(Unlisted),
    /// データファイルを読んだ。
    DataFile(Opened),
}

/// 読み込みと解放の一手。
pub(crate) type Turn = Result<Step<Errand, Next>, Halt>;

/// 扱わない使い方で止まる。
pub(crate) fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// あるはずのものが無くて止まる。
pub(crate) const fn state(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 答えて終わる。
pub(crate) const fn done(answer: Answer) -> Turn {
    Ok(Step::Done(answer))
}

/// 錠を出て、`answer` で答える。
pub(crate) fn leave(loads: &mut dyn Loading, answer: Answer) -> Turn {
    loads.leave()?;
    done(answer)
}

/// 頼みの答え `reply` を受けて、続き `next` を進める。
///
/// # Errors
///
/// 扱わない使い方、上限、頼みと合わない答えは止まる。
fn proceed(loads: &mut dyn Loading, next: Next, reply: Reply) -> Turn {
    match (next, reply) {
        (Next::Again(name), Reply::Done) => tell::again(loads, &name),
        (Next::Seek(fetch), Reply::Done) => fetch::advance(loads, fetch),
        (Next::Open(reading), Reply::Done) => Ok(fetch::open(reading)),
        (Next::Release(base), Reply::Done) => tell::release(loads, Hinstance(base)),
        (Next::Count(base, counting), Reply::Done) => count_guest(loads, Hinstance(base), counting),
        (Next::Last(base, code), Reply::Done) => tell::release_last(loads, Hinstance(base), code),
        (Next::Leave(code), Reply::Done) => Ok(tell::exit(code)),
        (Next::Reading(reading), Reply::Read(read)) => fetch::arrived(loads, reading, read),
        (Next::Placed(root, left), Reply::Placed(placed)) => tell::attach(loads, Attaching { root, placed, next: 0, left }),
        (Next::Attaching(attaching), Reply::Told(0)) => tell::undo(loads, attaching),
        (Next::Attaching(attaching), Reply::Told(_)) => tell::attach(loads, attaching),
        (Next::Undo(detaching), Reply::Done) | (Next::Detaching(detaching), Reply::Told(_)) => Ok(tell::detach(loads, detaching)),
        (Next::Gone(answer), Reply::Done) => leave(loads, answer),
        (Next::Unloaded(answer), Reply::Done) => done(answer),
        (Next::Entering(entering), Reply::Controls(version6)) => tables::versioned(loads, entering, version6),
        (Next::Unlisted(sought), Reply::Controls(version6)) => procs::versioned(loads, sought, version6),
        (Next::DataFile(opened), Reply::Read(read)) => datafile::arrived(loads, opened, read),
        (
            Next::Again(_) | Next::Seek(_) | Next::Open(_) | Next::Release(_) | Next::Count(..) | Next::Last(..) | Next::Leave(_) | Next::Exited | Next::Reading(_) | Next::Placed(..) | Next::Attaching(_) | Next::Undo(_) | Next::Detaching(_) | Next::Gone(_) | Next::Unloaded(_) | Next::Entering(_) | Next::Unlisted(_) | Next::DataFile(_),
            _,
        ) => Err(state("読み込みの頼みと答えが合わない")),
    }
}
