//! 全ての葉の DLL を入れた実行の記録と再生 ([`sake_trace`])。

use sake::host::Host;
use sake::run::{Executor, Options, Outcome, Program};
use sake_trace::{Keep, ReplayError, Trace};

use crate::All;

/// このビルドの識別: 実行結果に効きうる全てのソースの SHA-256 (build.rs)。
pub const BUILD: &str = env!("SAKE_BUILD");

/// [`BUILD`] に含めたファイル (ワークスペースからの相対パス、一行に一つ、パスの順)。
pub const BUILD_FILES: &str = include_str!(concat!(env!("OUT_DIR"), "/build-files.txt"));

/// このランタイムの revision ([`sake_trace::runtime`])。
#[must_use]
pub fn runtime() -> String {
    sake_trace::runtime::<All>()
}

/// 記録した実行の形が、いまの実行と同じか確かめる ([`sake_trace::check`])。
pub fn check<'p>(trace: &Trace, executor: &impl Executor, program: impl Into<Program<'p>>, options: Options) -> Result<(), ReplayError> {
    sake_trace::check::<All>(trace, executor, program, options)
}

/// 実行して、やり取りと論理出力を記録する ([`sake_trace::record`])。
pub fn record<'p, H: Host, X: Executor>(host: H, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> (Outcome, Trace, H) {
    sake_trace::record::<All, H, X>(host, executor, program, options)
}

/// 記録した実行を、同じ実行器で再生する ([`sake_trace::replay`])。
pub fn replay<'p, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> Result<Outcome, ReplayError> {
    sake_trace::replay::<All, X>(trace, executor, program, options)
}

/// 記録した実行を、違う実行器で再生する ([`sake_trace::cross_replay`])。
pub fn cross_replay<'p, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options) -> Result<Outcome, ReplayError> {
    sake_trace::cross_replay::<All, X>(trace, executor, program, options)
}

/// 記録を、`keep` を保つ短い記録に縮める ([`sake_trace::minimize`])。
pub fn minimize<'p, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options, keep: &Keep) -> Result<Trace, ReplayError> {
    sake_trace::minimize::<All, X>(trace, executor, program, options, keep)
}
