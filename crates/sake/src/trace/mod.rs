//! 記録と再生。
//!
//! sake の実行は、実行ファイル・設定・ホストの応答が同じなら同じになる (ランタイムは
//! 時刻も乱数もホストからしか受け取らない)。そこで、ホストとの全てのやり取り (要求と応答)
//! を順に記録し ([`Recorder`])、記録だけを応答として同じ実行を繰り返す ([`Replayer`])。
//! 再生は、ランタイムの要求が記録と一つでも違えば、その位置を [`Divergence`] として返す。
//! 画面と音 (論理出力) は、順序・時刻・大きさと画素や PCM の SHA-256 ([`outputs`]) を記録し、再生で
//! 実行の出力と比べる。終わり方と命令の数も記録と比べる。
//!
//! 記録は、形式の版、ランタイムの revision (sake の版、ビルドの識別、kome の revision)、実行ファイルの
//! SHA-256、実行器の識別 ([`Executor::identity`])、実行の設定 (命令の上限と kome の資源の上限)、やり取りの列、終わり方を持つ。
//! 再生は記録と同じ識別の実行器で行う。
//! テキストの形は [`text`] が定める。
//!
//! [`minimize`] は、記録の応答から作った台本のホスト ([`scripted`]) で実行し直し、時刻の
//! 揺らぎ・遅れた通知・重複した通知・短い転送の続きを取り除いた、失敗の条件 ([`Keep`]:
//! 同じ終わり方、または出力に含む並び) を保つ記録を作る。

pub mod outputs;
mod recorder;
mod replayer;
pub mod scripted;
pub mod text;

use sake_num::Clamped;
pub use self::outputs::{FrameKey, PageKey, SoundKey};
pub use self::recorder::Recorder;
pub use self::replayer::Replayer;

use kome::{Instant, IoId, IoOutcome, Limits};
use sha2::{Digest, Sha256};

use crate::end::End;
use crate::host::{Change, FileIdentity, FileToken, Host, HostPath, WallClock, Work, InputEvent, Listed, OpenHow, Opened, Ready, Relocation, StorageError, Stream, Written, Transfer};
use crate::win::leaf::Leaves;
use crate::run::{CodePage, Executor, Options, Outcome, Program, OpenGl, PopupMenus, Screen, Speakers, run_program};

/// 記録の形式の版。
pub const FORMAT: &str = "sake-trace 4";

/// I/O 要求の ID の記録の形。kome の ID はここから作れないので、再生は要求を受けたときに
/// 実際の ID と対応づける。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IoKey {
    /// スロット番号。
    pub slot: u32,
    /// 世代番号。
    pub generation: u32,
    /// 発行した実行インスタンス。
    pub issuer: u64,
}

impl IoKey {
    /// `io` の記録の形。
    ///
    /// # 契約
    /// - 後: 要求 `io` の記録の形 (欄、世代、出した者) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn of(io: IoId) -> IoKey {
        IoKey { slot: io.slot(), generation: io.generation(), issuer: io.issuer().get() }
    }
}

/// 転送の識別の記録の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TicketKey {
    /// 要求。
    pub io: IoKey,
    /// 要求の中での番号。
    pub part: u32,
}

/// 終端した転送の記録の形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Polled {
    /// 転送。
    pub ticket: TicketKey,
    /// 結果。
    pub outcome: IoOutcome,
    /// 読んだ内容。
    pub data: Vec<u8>,
}

/// ホストとのやり取り一つ。要求とその応答を持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// [`crate::host::Control::begin`]。
    Begin {
        /// 応答 (実行の識別)。
        instance: u64,
    },
    /// [`crate::host::Control::halted`] が実行を止めると答えた (止めないという答えは記録しない)。
    Halted,
    /// [`crate::host::Storage::open`]。
    Open {
        /// 道筋。
        path: HostPath,
        /// 開き方。
        how: OpenHow,
        /// 応答。
        result: Result<Opened, StorageError>,
    },
    /// [`crate::host::Storage::change`]。
    Change {
        /// 道筋。
        path: HostPath,
        /// 変更。
        change: Change,
        /// 応答。
        result: Result<(), StorageError>,
    },
    /// [`crate::host::Storage::relocate`]。
    Relocate {
        /// 元の道筋。
        from: HostPath,
        /// 先の道筋。
        to: HostPath,
        /// 移すか写すか。
        how: Relocation,
        /// 応答。
        result: Result<u64, StorageError>,
    },
    /// [`crate::host::Namespace::link`]。
    Link {
        /// 元の道筋。
        existing: HostPath,
        /// 足す名前の道筋。
        name: HostPath,
        /// 応答。
        result: Result<(), StorageError>,
    },
    /// [`crate::host::Namespace::identify`]。
    Identify {
        /// 道筋。
        path: HostPath,
        /// 応答。
        result: Result<Option<FileIdentity>, StorageError>,
    },
    /// [`crate::host::Storage::list`]。
    List {
        /// 道筋。
        path: HostPath,
        /// 応答。
        result: Result<Vec<Listed>, StorageError>,
    },
    /// [`crate::host::Storage::close`]。
    Close {
        /// ファイル。
        file: FileToken,
    },
    /// [`crate::host::Storage::submit`]。
    Submit {
        /// 転送。
        ticket: TicketKey,
        /// 内容。
        transfer: Transfer,
        /// 時刻。
        now: Instant,
    },
    /// [`crate::host::Storage::cancel`]。
    Cancel {
        /// 要求。
        io: IoKey,
        /// 時刻。
        now: Instant,
    },
    /// [`crate::host::Storage::poll`]。
    Poll {
        /// 時刻。
        now: Instant,
        /// 応答。
        finished: Option<Polled>,
    },
    /// [`crate::host::Storage::next_ready`]。
    NextReady {
        /// 応答。
        ready: Ready,
    },
    /// [`crate::host::Storage::await_ready`]。
    Await {
        /// 待つ限り。
        until: Option<Instant>,
    },
    /// [`crate::host::Clock::now`]。
    Now {
        /// 応答。
        at: Instant,
    },
    /// [`crate::host::Clock::wall`]。
    Wall {
        /// 応答。
        at: WallClock,
    },
    /// [`crate::host::Clock::sleep_until`]。
    Sleep {
        /// 時刻。
        at: Instant,
    },
    /// [`crate::host::Clock::ran`]。
    Ran {
        /// した仕事。
        work: Work,
    },
    /// [`crate::host::Input::input`]。
    Input {
        /// 時刻。
        now: Instant,
        /// 応答。
        event: Option<InputEvent>,
    },
    /// [`crate::host::Input::next_input`]。
    NextInput {
        /// 応答。
        at: Option<Instant>,
    },
    /// [`crate::host::Console::write`]。
    Write {
        /// 出力先。
        stream: Stream,
        /// 内容。
        bytes: Vec<u8>,
        /// 応答。
        result: Result<Written, StorageError>,
    },
    /// [`crate::host::Screen::frame`]。
    Frame(FrameKey),
    /// 見せた枠。
    Border(FrameKey),
    /// [`crate::host::Speaker::sound`]。
    Sound(SoundKey),
    /// [`crate::host::Browser::page`]。
    Page(PageKey),
}

/// 記録した実行の形。再生の前に、いまの実行と同じであることを確かめる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// ランタイムの revision。
    pub runtime: String,
    /// 実行ファイルの SHA-256。
    pub image: [u8; 32],
    /// 実行器の識別 ([`Executor::identity`])。
    pub executor: String,
    /// 命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限 (`Debug` の形)。
    pub limits: String,
    /// 音の出力装置。
    pub speakers: Speakers,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 画面の大きさ。
    pub screen: Screen,
    /// ポップアップメニューを開くか。
    pub popup_menus: PopupMenus,
    /// ゲストから見える OpenGL の版。
    pub opengl: OpenGl,
}

impl Header {
    /// `program` を `executor` で `options` で実行する記録の形。
    ///
    /// # 契約
    /// - 後: ランタイムの revision、イメージの値、実行器の識別、命令の上限、資源の上限、音の装置、コードページ、画面の大きさの記録の形 @test(any_recorded_run_replays_the_same) @test(a_translated_run_replays_only_with_the_same_executor)
    #[must_use]
    pub fn new<L: Leaves + Default>(program: Program<'_>, executor: &impl Executor, options: Options) -> Header {
        Header { runtime: runtime::<L>(), image: image_hash(program), executor: executor.identity(), step_limit: options.step_limit, limits: format!("{:?}", options.limits), speakers: options.speakers, code_page: options.code_page, screen: options.screen, popup_menus: options.popup_menus, opengl: options.opengl }
    }

    /// 記録した設定。kome の資源の上限は既定の値だけを記録から戻せる (それ以外は、再生する側が
    /// 同じ設定を渡し、[`check`] が照合する)。
    ///
    /// # 契約
    /// - 拒む: 記録した資源の上限が既定の値でなければ `ReplayError::Options`
    /// - 後: 記録した設定 (資源の上限は既定の値) @test(any_recorded_run_replays_the_same)
    /// - 失敗: 何も変えない @test(another_image_or_setting_or_runtime_is_refused)
    pub fn options(&self) -> Result<Options, ReplayError> {
        let options = Options { step_limit: self.step_limit, limits: Limits::DEFAULT, speakers: self.speakers, code_page: self.code_page, screen: self.screen, popup_menus: self.popup_menus, opengl: self.opengl };
        if format!("{:?}", options.limits) == self.limits { Ok(options) } else { Err(ReplayError::Options) }
    }
}

/// `L` を組み立てたランタイムの revision: 版、ビルドの識別 (依存の revision も含む)、組み込んだ C のランタイムの DLL の識別。
///
/// # 契約
/// - 後: このランタイムの revision (版、ビルドの識別、組み込んだ C のランタイムの DLL のバイト列の識別 ([`embedded`])) @test(another_image_or_setting_or_runtime_is_refused) @test(the_runtime_identity_changes_with_any_byte_of_the_embedded_crt) @test(a_trace_of_another_embedded_crt_is_refused)
#[must_use]
pub fn runtime<L: Leaves + Default>() -> String {
    format!("sake {} build {} crt {}", env!("CARGO_PKG_VERSION"), L::default().build(), embedded(&sake_crt::EMBEDDED))
}

/// 組み込む DLL (名前と中身) の識別: 名前の順に、名前、0、長さ (u64 の little endian)、中身の SHA-256。
///
/// # 契約
/// - 後: 名前の順に並べた DLL の名前・長さ・中身の SHA-256 (16 進)。どれか一つのバイトか名前が違えば違う値 @test(the_runtime_identity_changes_with_any_byte_of_the_embedded_crt)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
pub fn embedded(runtimes: &[(&str, &[u8])]) -> String {
    let mut sorted = runtimes.to_vec();
    sorted.sort();
    let mut hasher = Sha256::new();
    for (name, bytes) in sorted {
        named_bytes(&mut hasher, name, bytes);
    }
    hasher.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text })
}

/// 名前つきのバイト列を、名前、0、長さ (u64 の little endian)、中身の順にハッシュへ足す。
///
/// # 契約
/// - 後: `hasher` に名前・0・長さ・中身を足した @test(the_runtime_identity_changes_with_any_byte_of_the_embedded_crt) @test(another_image_or_setting_or_runtime_is_refused)
/// - 変える: hasher
///
/// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
#[flux_rs::spec(fn(&mut Sha256, &str, &[u8]))]
fn named_bytes(hasher: &mut Sha256, name: &str, bytes: &[u8]) {
    hasher.update(name.as_bytes());
    hasher.update([0u8]);
    hasher.update(u64::clamped(bytes.len()).to_le_bytes());
    hasher.update(bytes);
}

/// 実行ファイルの SHA-256。
///
/// # 契約
/// - 後: 実行ファイル、名前の順の DLL (名前・長さ・中身)、名前の順の機械のフォント (印・名前・長さ・中身)、既定でない一覧の書体の選び方、既定でない名前と引数、渡された標準入力の SHA-256。DLL もフォントも名前も引数も標準入力も無ければ実行ファイルだけの値 @test(another_image_or_setting_or_runtime_is_refused)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
pub fn image_hash(program: Program<'_>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(program.exe);
    // DLL を伴わない実行の値は、実行ファイルだけの値と同じ。DLL は名前の順に、名前と長さと中身を足す。
    let mut libraries: Vec<_> = program.libraries.iter().map(|library| (library.name.to_ascii_lowercase(), &*library.bytes)).collect();
    libraries.sort();
    for (name, bytes) in libraries {
        named_bytes(&mut hasher, &name, bytes);
    }
    // 機械のフォントを伴わない実行の値は、伴うものが無い値と同じ。フォントは名前の順に、印と名前と長さと中身を足す。
    let mut fonts: Vec<_> = program.fonts.iter().map(|font| (font.name.to_ascii_lowercase(), font.bytes)).collect();
    fonts.sort();
    for (name, bytes) in fonts {
        hasher.update(b"\0font\0");
        named_bytes(&mut hasher, &name, bytes);
    }
    // 受け取ったフォントだけを一覧に出す実行の値は、一覧の選び方を足さない値と同じ。
    match program.font_list {
        crate::run::FontList::Supplied => {}
        crate::run::FontList::Measured => hasher.update(b"\0measured font list\0"),
    }
    // 既定の名前で引数の無い実行の値は、名前と引数を足さない値と同じ。
    if program.name != crate::run::DEFAULT_NAME || !program.arguments.get().is_empty() {
        hasher.update(b"\0name\0");
        hasher.update(program.name.get().as_bytes());
        hasher.update(b"\0arguments\0");
        hasher.update(program.arguments.get().as_bytes());
    }
    // 標準入力を渡されない実行の値は、標準入力を足さない値と同じ。
    match program.stdin {
        crate::run::Stdin::Nul => {}
        crate::run::Stdin::Pipe(bytes) => named_bytes(&mut hasher, "\0stdin", bytes),
        crate::run::Stdin::Fed => named_bytes(&mut hasher, "\0stdin-fed", &[]),
    }
    hasher.finalize().into()
}

/// 終わり方の記録の形。
///
/// # 契約
/// - 後: 終わり方の記録の形 @test(any_recorded_run_replays_the_same)
#[must_use]
pub fn end_text(end: &End) -> String {
    format!("{end:?}")
}

/// 一つの実行の記録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trace {
    /// 実行の形。
    pub header: Header,
    /// ホストとのやり取りの列。
    pub events: Vec<Event>,
    /// 終わり方 ([`end_text`] の形)。
    pub end: String,
    /// 実行した命令の数。
    pub steps: u64,
}

/// 再生が記録と食い違った位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// 記録の何番目のやり取りか (0 から数える)。
    pub index: usize,
    /// 記録にあったやり取り。記録が尽きていれば `None`。
    pub expected: Option<Event>,
    /// ランタイムが出した要求 (記録が残っているのに実行が終わったなら `None`)。
    pub got: Option<String>,
}

/// 再生の失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// 記録のテキストが読めない。
    Format {
        /// 行の番号 (1 から数える)。
        line: usize,
        /// 理由。
        reason: &'static str,
    },
    /// 記録した形式の版がこの版と違う。
    Version(String),
    /// 記録したランタイムの revision が、いまのランタイムと違う。
    Runtime(String),
    /// 記録した実行ファイルと違う。
    Image,
    /// 記録した実行器 (この識別) と違う。
    Executor(String),
    /// 記録した設定と違う。
    Options,
    /// ランタイムの要求が記録と食い違った。
    Diverged(Divergence),
    /// 終わり方が違う。
    End {
        /// 記録。
        recorded: String,
        /// 再生。
        replayed: String,
    },
    /// 縮める記録が、保つ条件 ([`Keep`]) を満たしていない。
    NotKept,
    /// 実行した命令の数が違う。
    Steps {
        /// 記録。
        recorded: u64,
        /// 再生。
        replayed: u64,
    },
}

/// `program` を `host` の上で `executor` で `options` で実行し、やり取りと論理出力を記録する。
///
/// # 契約
/// - 後: `program` を `host` の上で `executor` で `options` で実行した結果と、そのやり取りと論理出力の記録と、ホスト @test(any_recorded_run_replays_the_same) @test(a_translated_run_replays_only_with_the_same_executor)
/// - 変える: executor
pub fn record<'p, L: Leaves + Default, H: Host, X: Executor>(host: H, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> (Outcome, Trace, H) {
    let program = program.into();
    let mut recorder = Recorder::new(host);
    let outcome = run_program(L::default(), &mut recorder, &mut *executor, program, options);
    let (host, events) = recorder.into_parts();
    let trace = Trace { header: Header::new::<L>(program, executor, options), events, end: end_text(&outcome.end), steps: outcome.steps };
    (outcome, trace, host)
}

/// 記録した実行と、いまの実行の実行器の関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Executors {
    /// 記録した実行器と同じ (再生)。
    Same,
    /// 記録した実行器と違う (実行器どうしを比べる)。
    Other,
}

/// 記録した実行の形が、`program` を `executor` で `options` で実行するいまの実行と同じか確かめる。
///
/// # 契約
/// - 拒む: ランタイム、イメージ、実行器、設定のどれかが記録と違えば、その違い
/// - 後: 記録した実行の形が、いまの実行と同じ @test(another_image_or_setting_or_runtime_is_refused)
/// - 失敗: 何も変えない @test(another_image_or_setting_or_runtime_is_refused) @test(a_translated_run_replays_only_with_the_same_executor)
pub fn check<'p, L: Leaves + Default>(trace: &Trace, executor: &impl Executor, program: impl Into<Program<'p>>, options: Options) -> Result<(), ReplayError> {
    shape::<L>(trace, executor, program.into(), options, Executors::Same)
}

/// 記録した実行の形を、いまの実行と比べる。実行器は `executors` の関係でなければならない。
///
/// # 契約
/// - 拒む: ランタイム、イメージが記録と違う、実行器が `executors` の関係でない、他の設定が違えば、その違い
/// - 後: 記録した実行の形が、実行器の他はいまの実行と同じで、実行器は `executors` の関係 @test(another_image_or_setting_or_runtime_is_refused) @test(a_record_replays_on_the_other_executors)
/// - 失敗: 何も変えない @test(a_translated_run_replays_only_with_the_same_executor) @test(a_record_replays_on_the_other_executors)
fn shape<L: Leaves + Default>(trace: &Trace, executor: &impl Executor, program: Program<'_>, options: Options, executors: Executors) -> Result<(), ReplayError> {
    let now = Header::new::<L>(program, executor, options);
    if trace.header.runtime != now.runtime {
        return Err(ReplayError::Runtime(trace.header.runtime.clone()));
    }
    if trace.header.image != now.image {
        return Err(ReplayError::Image);
    }
    let same = trace.header.executor == now.executor;
    if same != (executors == Executors::Same) {
        return Err(ReplayError::Executor(trace.header.executor.clone()));
    }
    // 全ての欄を分ける (欄を足すと、ここで比べ忘れずに型の誤りになる)。
    let Header { runtime: _, image: _, executor: _, step_limit, limits, speakers, code_page, screen, popup_menus, opengl } = &trace.header;
    if (*step_limit, limits, *speakers, *code_page, *screen, *popup_menus, *opengl) != (now.step_limit, &now.limits, now.speakers, now.code_page, now.screen, now.popup_menus, now.opengl) {
        return Err(ReplayError::Options);
    }
    Ok(())
}

/// 記録を `executor` で `options` で再生する。記録と同じ要求・論理出力・終わり方・命令の数なら、その結果を返す。
///
/// # 契約
/// - 拒む: 形が違う、要求か論理出力が記録から外れる、終わり方か命令の数が違えば、その違い
/// - 後: 記録を再生した結果 (記録と同じ要求・論理出力・終わり方・命令の数) @test(any_recorded_run_replays_the_same)
/// - 変える: executor
/// - 失敗: 変えうる executor — 再生は実行器で実行する @test(a_changed_answer_is_found) @test(a_changed_frame_or_sound_is_found)
pub fn replay<'p, L: Leaves + Default, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> Result<Outcome, ReplayError> {
    let program = program.into();
    shape::<L>(trace, executor, program, options, Executors::Same)?;
    rerun::<L, _>(trace, executor, program, options)
}

/// 記録を、記録した実行器と違う `executor` で再生する (参照実行器の記録を翻訳した実行で再生して、実行器どうしが
/// 同じ要求・論理出力 (画面と音の要約)・終わり方・命令の数になることを確かめる)。
///
/// # 契約
/// - 拒む: 実行器が記録と同じ、他の形が違う、要求か論理出力が記録から外れる、終わり方か命令の数が違えば、その違い
/// - 後: 記録を別の実行器で再生した結果 (記録と同じ要求・論理出力・終わり方・命令の数) @test(a_record_replays_on_the_other_executors)
/// - 変える: executor
/// - 失敗: 変えうる executor — 再生は実行器で実行する @test(a_record_replays_on_the_other_executors)
pub fn cross_replay<'p, L: Leaves + Default, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> Result<Outcome, ReplayError> {
    let program = program.into();
    shape::<L>(trace, executor, program, options, Executors::Other)?;
    rerun::<L, _>(trace, executor, program, options)
}

/// 形を確かめた記録を `executor` で再生する。
///
/// # 契約
/// - 前: 記録の形を確かめた
/// - 拒む: 要求か論理出力が記録から外れる、終わり方か命令の数が違えば、その違い
/// - 後: 記録と同じ要求・論理出力・終わり方・命令の数の実行の結果 @test(any_recorded_run_replays_the_same) @test(a_record_replays_on_the_other_executors)
/// - 変える: executor
/// - 失敗: 変えうる executor — 再生は実行器で実行する @test(a_changed_answer_is_found)
fn rerun<L: Leaves + Default, X: Executor>(trace: &Trace, executor: &mut X, program: Program<'_>, options: Options) -> Result<Outcome, ReplayError> {
    let mut replayer = Replayer::new(trace.events.clone());
    let outcome = run_program(L::default(), &mut replayer, &mut *executor, program, options);
    replayer.finish().map_err(ReplayError::Diverged)?;
    let replayed = end_text(&outcome.end);
    if replayed != trace.end {
        return Err(ReplayError::End { recorded: trace.end.clone(), replayed });
    }
    if outcome.steps != trace.steps {
        return Err(ReplayError::Steps { recorded: trace.steps, replayed: outcome.steps });
    }
    Ok(outcome)
}

/// 縮めた記録が保つもの: 元の記録で成り立ち、縮めた記録でも成り立つ、失敗の条件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keep {
    /// 終わり方が元の記録と同じ。
    End,
    /// 標準出力か標準エラーへ (成功して) 書いた内容が、この並びを含む。
    Output(Vec<u8>),
}

impl Keep {
    /// `candidate` (その実行の結果は `outcome`) が、元の記録 `original` の条件を保つか。
    ///
    /// # 契約
    /// - 後: 終わり方を保つなら同じ終わり方か。出力を保つなら、出力先ごとに続けた成功した書き込みに、空でない `wanted` が現れるか @test(a_minimized_run_keeps_the_chosen_output)
    #[must_use]
    pub fn holds(&self, original: &Trace, outcome: &Outcome, candidate: &Trace) -> bool {
        match self {
            Keep::End => end_text(&outcome.end) == original.end,
            Keep::Output(wanted) => {
                // 書き込みは一行を分けて出すこともあるので、出力先ごとに続けてから探す。
                [Stream::Out, Stream::Err].into_iter().any(|stream| {
                    let mut output = Vec::new();
                    for event in &candidate.events {
                        if let Event::Write { stream: to, bytes, result: Ok(Written::All) } = event
                            && *to == stream
                        {
                            output.extend_from_slice(bytes);
                        }
                    }
                    // `windows` は 0 より大きい幅を求める (Flux は `is_empty` と長さを結ばないので長さで比べる)。
                    let width = wanted.len();
                    width > 0 && output.windows(width).any(|window| window == wanted.as_slice())
                })
            }
        }
    }
}

/// 記録を `executor` で縮める。記録が再生でき、記録が `keep` を満たすことを確かめてから、
/// [`scripted::Shape`] の順に台本のホストで実行し直し、`keep` を保つ最初の短い記録を返す。
/// どれも保たなければ、元の記録を返す。
///
/// # 契約
/// - 拒む: 再生できない、または記録が `keep` を満たさなければ、その理由
/// - 後: 台本のホストの形を順に試し、台本を使い切って `keep` を保つ最初の短い記録。無ければ元の記録 @test(a_minimized_run_keeps_its_end)
/// - 変える: executor
/// - 失敗: 変えうる executor — 再生と縮める実行は実行器で実行する @test(a_removed_event_is_found)
/// - 順序: `scripted::Shape::ALL` の順に試す @test(a_minimized_run_keeps_its_end)
pub fn minimize<'p, L: Leaves + Default, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options, keep: &Keep) -> Result<Trace, ReplayError> {
    let program = program.into();
    let outcome = replay::<L, _>(trace, executor, program, options)?;
    if !keep.holds(trace, &outcome, trace) {
        return Err(ReplayError::NotKept);
    }
    for shape in scripted::Shape::ALL {
        let script = scripted::Scripted::new(&trace.events, shape);
        let (outcome, candidate, script) = record::<L, _, _>(script, executor, program, options);
        if script.missing().is_none() && keep.holds(trace, &outcome, &candidate) && candidate.events.len() < trace.events.len() {
            return Ok(candidate);
        }
    }
    Ok(trace.clone())
}
