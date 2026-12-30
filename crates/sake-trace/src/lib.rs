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

use sake::end::End;
use sake::host::{Change, FileIdentity, FileToken, Host, HostPath, WallClock, Work, InputEvent, Listed, OpenHow, Opened, Ready, Relocation, StorageError, Stream, Written, Transfer};
use sake::win::leaf::Leaves;
use sake::run::{CodePage, Executor, Options, Outcome, Program, OpenGl, PopupMenus, Screen, Speakers, run_program};
mod event;
pub use event::{IoKey, TicketKey, Polled, Event};
mod header;
pub use header::{FORMAT, Header, runtime, embedded, image_hash};
mod replay;
pub use replay::{Divergence, ReplayError, check, replay, cross_replay};
mod minimize;
pub use minimize::{Keep, minimize};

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

/// `program` を `host` の上で `executor` で `options` で実行し、やり取りと論理出力を記録する。
///
/// # 契約
/// - 後: `program` を `host` の上で `executor` で `options` で実行した結果と、そのやり取りと論理出力の記録と、ホスト @test(any_recorded_run_replays_the_same) @test(a_translated_run_replays_only_with_the_same_executor)
pub fn record<'p, L: Leaves + Default, H: Host, X: Executor>(host: H, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> (Outcome, Trace, H) {
    let program = program.into();
    let mut recorder = Recorder::new(host);
    let outcome = run_program(L::default(), &mut recorder, &mut *executor, program, options);
    let (host, events) = recorder.into_parts();
    let trace = Trace { header: Header::new::<L>(program, executor, options), events, end: end_text(&outcome.end), steps: outcome.steps };
    (outcome, trace, host)
}

