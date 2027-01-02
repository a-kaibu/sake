//! IDWriteTextAnalyzer::AnalyzeBidi: 段落の向きと範囲の文章と地域を渡し手に尋ね、同じ階層の区切りごとに受け手の SetBidiLevel を呼ぶ。
//!
//! Windows 実機 (guest/dwbdi.golden) に一致する順: 向き (長さ 0 でも尋ねる)、GetTextAtPosition、GetLocaleName、区切りの順の受け手。向きの値は
//! 0〜3 (奇数は右から左)。渡し手と受け手の失敗の HRESULT はそのまま答える。範囲の文章を分けて答える渡し手は、尋ね直す順が分かっていないので
//! 止める。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Levels, Unknown, levels};
use crate::analysis::{Answered, Args, Wanted, checked_objects};
use crate::cases::DwriteCase;
use crate::mapping::given;
use crate::unknown::Owners;

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 段落の向きの値の限り (DWRITE_READING_DIRECTION_BOTTOM_TO_TOP)。
const DIRECTIONS: u32 = 3;

/// 分析の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Turning {
    /// 渡し手。
    source: u32,
    /// 受け手。
    sink: u32,
    /// 範囲の初めの位置。
    position: u32,
    /// 範囲の長さ。
    length: u32,
    /// 次に受け取る答え。
    stage: Stage,
}

/// 次に受け取る答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 段落の向き。
    Direction,
    /// 文章。
    Text { paragraph: u8 },
    /// 地域。`covered` は地域の分かった単位の数。
    Locale { paragraph: u8, text: Vec<u16>, covered: u32 },
    /// 受け手の答え。まだ渡していない区切り (逆順)。
    Runs(Vec<Run>),
}

/// 同じ階層の区切り。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Run {
    /// 範囲の初めから数えた位置。
    position: u32,
    /// 単位の数。
    length: u32,
    /// 階層。
    levels: Levels,
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

/// 単位ごとの階層を、同じ値の続く区切りにする。
///
/// # 契約
/// - 後: 区切りは位置の順で隙間も重なりも無く、隣り合う区切りは値が違う @test(tests::runs_cover_the_levels) @test(sake::guests dwbdi::the_default_host_matches_windows)
#[must_use]
pub fn grouped(levels: &[Levels]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for &levels in levels {
        match runs.last_mut() {
            Some(run) if run.levels == levels => run.length = run.length.saturating_add(1),
            Some(run) => {
                let position = run.position.saturating_add(run.length);
                runs.push(Run { position, length: 1, levels });
            }
            None => runs.push(Run { position: 0, length: 1, levels }),
        }
    }
    runs
}

/// 次の区切りを受け手に渡す。無ければ S_OK。
fn handed(mut turning: Turning, mut runs: Vec<Run>) -> Result<Step<Wanted, Turning>, Halt> {
    let Some(run) = runs.pop() else { return Ok(Step::Done(Answer::new(S_OK))) };
    let position = turning.position.checked_add(run.position).ok_or_else(|| refused(DwriteCase::LongString))?;
    let sink = turning.sink;
    turning.stage = Stage::Runs(runs);
    Ok(Step::Ask(Wanted::Levels { sink, position, length: run.length, levels: run.levels }, turning))
}

/// 呼んだ方法が答えた後の続き。
///
/// # 契約
/// - 拒む: 範囲より短い文章を答える渡し手と、規則の分かっていない文章
/// - 後: 失敗の HRESULT はそのまま答え、向きの値が 3 を超えれば E_INVALIDARG @test(tests::the_direction_is_checked) @test(sake::guests dwbdi::the_default_host_matches_windows)
fn resumed(owners: &mut Owners<'_>, mut turning: Turning, Answered { result, contents }: Answered) -> Result<Step<Wanted, Turning>, Halt> {
    let stage = core::mem::replace(&mut turning.stage, Stage::Direction);
    if stage != Stage::Direction && result.cast_signed() < 0 {
        return Ok(Step::Done(Answer::new(result)));
    }
    match stage {
        Stage::Direction => {
            if result > DIRECTIONS {
                return Ok(Step::Done(Answer::new(E_INVALIDARG)));
            }
            if turning.length == 0 {
                return Ok(Step::Done(Answer::new(S_OK)));
            }
            turning.stage = Stage::Text { paragraph: u8::from(result & 1 != 0) };
            Ok(Step::Ask(Wanted::Text { source: turning.source, position: turning.position }, turning))
        }
        Stage::Text { paragraph } => {
            let (text, length) = given(&contents)?;
            if length < turning.length {
                return Err(refused(DwriteCase::ChunkedBidi));
            }
            let units = usize::try_from(turning.length).map_err(|_| refused(DwriteCase::LongString))?;
            let bytes = owners.guest.read_vec(Va::new(text), units.saturating_mul(2))?;
            let text = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            let wanted = Wanted::Locale { source: turning.source, position: turning.position };
            turning.stage = Stage::Locale { paragraph, text, covered: 0 };
            Ok(Step::Ask(wanted, turning))
        }
        Stage::Locale { paragraph, text, covered } => {
            // 地域の区切りは、長さ 0 か範囲の終わりまで尋ねる。階層は地域に依らない。
            let length = contents.first().and_then(|bytes| bytes.first_chunk()).map(|bytes| u32::from_le_bytes(*bytes)).ok_or_else(|| refused(DwriteCase::StrangeSource))?;
            let covered = covered.saturating_add(length);
            if length != 0 && covered < turning.length {
                let position = turning.position.checked_add(covered).ok_or_else(|| refused(DwriteCase::LongString))?;
                let wanted = Wanted::Locale { source: turning.source, position };
                turning.stage = Stage::Locale { paragraph, text, covered };
                return Ok(Step::Ask(wanted, turning));
            }
            let found = levels(&text, paragraph).map_err(|unknown| {
                refused(match unknown {
                    Unknown::CodesWithBrackets => DwriteCase::EmbeddedBrackets,
                    Unknown::DeepBrackets => DwriteCase::DeepBrackets,
                })
            })?;
            let mut runs = grouped(&found);
            runs.reverse();
            handed(turning, runs)
        }
        Stage::Runs(runs) => handed(turning, runs),
    }
}

/// IDWriteTextAnalyzer::AnalyzeBidi。
///
/// 後: 範囲の区切りを順に受け手に渡して S_OK。
pub struct AnalyzeBidi;

impl Operation for AnalyzeBidi {
    type Args = Args;
    type State<'a> = Owners<'a>;
    type Ask = Wanted;
    type Next = Turning;

    fn start(owners: Owners<'_>, args: Args) -> Result<Step<Wanted, Turning>, Halt> {
        if let Some(result) = checked_objects(&owners, args)? {
            return Ok(Step::Done(Answer::new(result)));
        }
        let (ComObject(_), ComObject(source), position, length, ComObject(sink)) = args;
        let turning = Turning { source, sink, position: position.0, length: length.0, stage: Stage::Direction };
        Ok(Step::Ask(Wanted::Direction { source }, turning))
    }

    fn resume(mut owners: Owners<'_>, next: Turning, answered: Answered) -> Result<Step<Wanted, Turning>, Halt> {
        resumed(&mut owners, next, answered)
    }
}
