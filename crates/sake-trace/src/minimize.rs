//! 食い違いの残る、短い記録を探す。

use super::*;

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
