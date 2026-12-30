//! 制御できるホスト。時刻は仮想で、完了の遅れ・部分結果・失敗・取消の扱い・重複通知を指定できる。
//!
//! 同じ内容と同じ指定からは、同じ順序で同じ結果を返す。

mod behavior;
pub use behavior::{CancelPolicy, Timing, Behavior};
mod devices;
mod transfers;
mod seen;
mod files;
mod keys;

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

use sake_num::Clamped;
use std::sync::Arc;
use std::collections::{BTreeMap, BTreeSet};

use kome::{Duration, Instant, InstanceId, IoId, IoOutcome};

use sake::host::{FileIdentity, Browser, Page, Change, Clock, WallClock, Work, Console, Control, Create, Resume, Runs, FileToken, Finished, HostPath, Input, InputEvent, Listed, ListedKind, OpenHow, Output, Pending, Opened, Ready, Relocate, Relocation, Sound, SoundStream, Speaker, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};
use sake::host::ring::Ring;
use sake::guest::{host_len, len64};
use sake::run::{Drives, Options, Outcome, Program, Reference, run_program};
use sake::win::leaf::Leaves;
use sake::text::Wtf8;

mod contents;
mod namespace;
use contents::Contents;
mod script;

pub use self::script::{Call, Fault, Script};
use self::script::Acting;

/// 要求の道筋と、ファイルの識別を除いた要求。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    /// 開いた道筋は共有する (要求ごとに写さない。続きを出すたびの確保を増やさないため)。
    path: Option<Arc<HostPath>>,
    transfer: Transfer,
}

#[derive(Clone, Debug)]
struct Waiting {
    /// 受けた順の番号。
    order: u64,
    /// 要求の道筋 (開いていないファイルなら無い) と、ファイルの識別を除いた要求。開き直した実行が出し直した要求を見分ける。
    asked: Asked,
    ready: Instant,
    finished: Finished,
    /// まだ通知する回数。
    deliveries: u8,
    /// 一度は通知した。
    delivered: bool,
}

/// 実行が終わった後に、ホストから見える全て ([`FakeHost::seen`])。二つの実行 (参照実行器と翻訳した
/// 実行など) が同じだったことは、これが等しいことで確かめる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 仮想の時刻。
    pub now: Instant,
    /// 記憶域の全てのファイルと内容 (書いたファイルを含む)。
    pub files: BTreeMap<HostPath, Vec<u8>>,
    /// 作ったディレクトリと、消したファイルの上のディレクトリ (ファイルの途中のディレクトリは含めない)。
    pub directories: BTreeSet<HostPath>,
    /// 開いたままのファイル。
    pub open: Vec<HostPath>,
    /// 終端を通知していない転送の数。
    pub waiting: usize,
    /// 標準出力。
    pub stdout: Vec<u8>,
    /// 標準エラー。
    pub stderr: Vec<u8>,
    /// 受けた転送の数。
    pub submitted: u64,
    /// 受けた取消の数。
    pub cancels: u64,
    /// 受けた出力 (鳴らした音と見せた画面を、受けた順に混ぜて。種類の間の順も比べる)。
    pub outputs: Vec<Output>,
    /// 音声の callback が取り出す列。
    pub rings: BTreeMap<SoundStream, Ring>,
    /// 届けていない入力。
    pub inputs: Vec<(Instant, InputEvent)>,
    /// 実行した命令の数。
    pub ran: u64,
}

/// 制御できるホスト。
#[derive(Clone, Debug)]
pub struct FakeHost {
    behavior: Behavior,
    now: Instant,
    /// 大文字と小文字の違いを除いた道筋から内容へ。
    files: Contents,
    /// ファイルを持たなくてもあるディレクトリ (大文字と小文字の違いを除いた道筋)。
    directories: BTreeSet<HostPath>,
    /// 大文字と小文字の違いを除いた道筋から、置いたときの最後の名前の綴りへ ([`Namespace::list`] が返す名前)。
    spelled: BTreeMap<HostPath, Wtf8>,
    open: BTreeMap<FileToken, Arc<HostPath>>,
    next_token: u64,
    /// 受けた順。
    waiting: Vec<Waiting>,
    /// [`FakeHost::detach`] の時に終端を待っていた要求。同じ要求が出し直されたら、そのまま続ける。
    detached: Vec<Waiting>,
    /// 失敗の台本。
    acting: Acting,
    /// 保存を開いている間は、台本の回数を数えない。
    attaching: bool,
    out: Vec<u8>,
    err: Vec<u8>,
    submitted: u64,
    cancels: u64,
    /// 受けた音と画面 (受けた順に混ぜて)。
    outputs: Vec<Output>,
    /// 流れごとの、音声の callback が取り出す列。
    rings: BTreeMap<SoundStream, Ring>,
    /// 届ける入力 (届く時刻の順。同じ時刻なら足した順)。
    inputs: Pending,
    runs: Runs,
    /// 実行した命令の数。
    ran: u64,
    /// 時計を進めず、終端した要求も無いまま戻った [`Transfers::await_ready`] の数 (空回り)。
    idle_awaits: u64,
}

impl FakeHost {
    /// 空の記憶域を持つホスト。
    ///
    /// # 契約
    /// - 後: 空の記憶域、時刻 0、出力・音・画面・入力の無い、`behavior` の振る舞いのホスト @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn new(behavior: Behavior) -> FakeHost {
        FakeHost {
            behavior,
            now: Instant::ZERO,
            files: Contents::default(),
            directories: BTreeSet::new(),
            spelled: BTreeMap::new(),
            open: BTreeMap::new(),
            next_token: 1,
            waiting: Vec::new(),
            detached: Vec::new(),
            acting: Acting::default(),
            attaching: false,
            out: Vec::new(),
            err: Vec::new(),
            submitted: 0,
            cancels: 0,
            outputs: Vec::new(),
            rings: BTreeMap::new(),
            inputs: Pending::default(),
            runs: Runs::default(),
            ran: 0,
            idle_awaits: 0,
        }
    }

    /// ホストから見える全て。全ての欄を分けて読むので、欄を足すと (ここで扱うまで) ビルドが通らない。
    ///
    /// # 契約
    /// - 後: 時刻・ファイル・ディレクトリ・開いたファイルの道筋・終端を通知していない転送の数・出力・要求と取消の数・音・画面・音の列・届けていない入力・命令の数の写し @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn seen(&self) -> Seen {
        let FakeHost { behavior: _, now, files, directories, spelled: _, open, next_token: _, waiting, detached, acting: _, attaching: _, out, err, submitted, cancels, outputs, rings, inputs, runs: _, ran, idle_awaits: _ } = self;
        Seen {
            now: *now,
            files: files.iter().map(|(path, contents)| (path.clone(), contents.to_vec())).collect(),
            directories: directories.clone(),
            open: open.values().map(|path| HostPath::clone(path)).collect(),
            waiting: waiting.len().saturating_add(detached.len()),
            stdout: out.clone(),
            stderr: err.clone(),
            submitted: *submitted,
            cancels: *cancels,
            outputs: outputs.clone(),
            rings: rings.clone(),
            inputs: inputs.iter().cloned().collect(),
            ran: *ran,
        }
    }

    /// 振る舞いを変える。受け付け済みの要求には及ばない。
    ///
    /// # 契約
    /// - 後: これから受ける要求と命令の振る舞いを `behavior` にする (受け付け済みの要求には及ばない) @test(the_fake_host_follows_the_model)
    pub const fn set_behavior(&mut self, behavior: Behavior) {
        self.behavior = behavior;
    }

    /// 標準出力へ書かれた内容。
    ///
    /// # 契約
    /// - 後: 標準出力へ書かれた内容 (書かれた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn stdout(&self) -> &[u8] {
        &self.out
    }

    /// 標準エラー出力へ書かれた内容。
    ///
    /// # 契約
    /// - 後: 標準エラー出力へ書かれた内容 (書かれた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn stderr(&self) -> &[u8] {
        &self.err
    }

    /// 開いたままのファイルの数。
    ///
    /// # 契約
    /// - 後: 開いて閉じていないファイルの数 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn open_files(&self) -> usize {
        self.open.len()
    }

    /// 受けた要求の数。
    ///
    /// # 契約
    /// - 後: 受けた転送の要求の数 @test(sake::headless the_same_inputs_give_the_same_run)
    #[must_use]
    pub const fn submitted(&self) -> u64 {
        self.submitted
    }

    /// 受けた取消の要求の数。
    ///
    /// # 契約
    /// - 後: 受けた取消の要求の数 @test(a_process_exit_cancels_a_pending_read)
    #[must_use]
    pub const fn cancels(&self) -> u64 {
        self.cancels
    }
}

impl FakeHost {
    /// 要求の道筋と、ファイルの識別を除いた要求。
    fn asked(&self, transfer: &Transfer) -> Asked {
        let none = FileToken(0);
        // 借りた欄を書き換えず、要求を組み直す (Flux は列挙の欄への書き込みで内部の誤りを起こす)。
        let (file, transfer) = match transfer {
            Transfer::Read { file, offset, len } => (file, Transfer::Read { file: none, offset: *offset, len: *len }),
            Transfer::Write { file, offset, data } => (file, Transfer::Write { file: none, offset: *offset, data: data.clone() }),
            Transfer::Resize { file, len } => (file, Transfer::Resize { file: none, len: *len }),
        };
        Asked { path: self.open.get(file).cloned(), transfer }
    }
}

impl FakeHost {
    /// 時刻 `at` に届く入力を足す。
    ///
    /// # 契約
    /// - 後: 時刻 `at` に届く入力を足す (同じ時刻なら足した順の後) @test(the_fake_host_follows_the_model)
    pub fn add_input(&mut self, at: Instant, event: InputEvent) {
        self.inputs.add(at, event);
    }

    /// まだ届けていない入力の数。
    ///
    /// # 契約
    /// - 後: まだ届けていない入力の数 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn pending_inputs(&self) -> usize {
        self.inputs.len()
    }
}

