//! 記録のとおりに走らせ直し、食い違いを探す。

use super::*;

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
    Diverged(Box<Divergence>),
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

/// 記録した実行と、いまの実行の実行器の関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Executors {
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
pub(super) fn shape<L: Leaves + Default>(trace: &Trace, executor: &impl Executor, program: Program<'_>, options: Options, executors: Executors) -> Result<(), ReplayError> {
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
