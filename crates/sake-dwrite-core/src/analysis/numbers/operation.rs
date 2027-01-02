//! IDWriteTextAnalyzer::AnalyzeNumberSubstitution: 段落の向きと範囲の文章を尋ねてから、置き換えを区切りごとに尋ね、置き換える範囲を
//! 受け手の SetNumberSubstitution に渡して、置き換えを放す。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::rules::{Digits, Mark, runs};
use crate::analysis::{Answered, S_OK, Wanted, checked_objects};
use crate::cases::DwriteCase;
use crate::mapping::given;
use crate::unknown::Owners;

#[cfg(test)]
mod tests;

/// HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW)。
const OVERFLOW: u32 = 0x8007_0216;

/// IDWriteTextAnalyzer::AnalyzeNumberSubstitution の引数。
type Args = (ComObject, ComObject, Index, DataLength, ComObject);

/// 分析の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Numbering {
    /// 渡し手。
    source: u32,
    /// 受け手。
    sink: u32,
    /// 範囲の初めの位置。
    position: u32,
    /// 範囲の長さ。
    length: u32,
    /// 段落が右から左か。
    rtl: bool,
    /// 範囲の文章。
    text: Vec<u16>,
    /// 置き換えを尋ね終えた単位の数。
    covered: u32,
    /// 直前の強い字。
    mark: Option<Mark>,
    /// 次に受け取る答え。
    stage: Stage,
}

/// 次に受け取る答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 段落の向き。
    Direction,
    /// 文章。
    Text,
    /// 置き換え。
    Substitution,
    /// 受け手の答え。渡している置き換えと、まだ渡していない範囲 (逆順)。
    Set { substitution: u32, runs: Vec<(u32, u32)> },
    /// 置き換えの Release。`end` があれば、分析はその値で終わる。
    Released { end: Option<u32> },
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

fn long() -> Halt {
    refused(DwriteCase::LongString)
}

/// 次の置き換えを尋ねる。範囲の終わりなら S_OK。
fn asked(mut numbering: Numbering) -> Result<Step<Wanted, Numbering>, Halt> {
    if numbering.covered >= numbering.length {
        return Ok(Step::Done(Answer::new(S_OK)));
    }
    let position = numbering.position.checked_add(numbering.covered).ok_or_else(long)?;
    numbering.stage = Stage::Substitution;
    Ok(Step::Ask(Wanted::Numbers { source: numbering.source, position }, numbering))
}

/// 置き換えを放す。失敗で終わるときも放す。NULL なら、そのまま `end` を答える。
fn released(mut numbering: Numbering, substitution: u32, end: Option<u32>) -> Step<Wanted, Numbering> {
    if substitution == 0 {
        return Step::Done(Answer::new(end.absent(Absent::Omitted, S_OK)));
    }
    numbering.stage = Stage::Released { end };
    Step::Ask(Wanted::Release { object: substitution }, numbering)
}

/// 次の範囲を受け手に渡す。無ければ置き換えを放し、次の区切りへ進む。
fn handed(mut numbering: Numbering, substitution: u32, mut runs: Vec<(u32, u32)>) -> Result<Step<Wanted, Numbering>, Halt> {
    let Some((at, length)) = runs.pop() else {
        if substitution == 0 {
            return asked(numbering);
        }
        return Ok(released(numbering, substitution, None));
    };
    let position = numbering.position.checked_add(at).ok_or_else(long)?;
    let sink = numbering.sink;
    numbering.stage = Stage::Set { substitution, runs };
    Ok(Step::Ask(Wanted::Substituted { sink, position, length, substitution }, numbering))
}

/// 置き換え `substitution` の区切り (長さ `length`) の、置き換える範囲を作る。
fn chunk(owners: &Owners<'_>, mut numbering: Numbering, length: u32, substitution: u32) -> Result<Step<Wanted, Numbering>, Halt> {
    let digits = if substitution == 0 {
        Digits::Keep
    } else {
        owners.table.digits(ComObject(substitution)).ok_or_else(|| refused(DwriteCase::ForeignSubstitution))?
    };
    // 長さ 0 は範囲の終わりまで。
    let rest = numbering.length.saturating_sub(numbering.covered);
    let end = if length == 0 { Some(numbering.length) } else { numbering.covered.checked_add(length) };
    let Some(end) = end else { return Ok(released(numbering, substitution, Some(OVERFLOW))) };
    let taken = end.saturating_sub(numbering.covered).min(rest);
    let from = usize::try_from(numbering.covered).map_err(|_| long())?;
    let to = usize::try_from(numbering.covered.saturating_add(taken)).map_err(|_| long())?;
    let mut mark = numbering.mark;
    let mut found = Vec::new();
    for (start, length) in runs(&numbering.text, from..to, digits, numbering.rtl, &mut mark) {
        found.push((u32::try_from(start).map_err(|_| long())?, u32::try_from(length).map_err(|_| long())?));
    }
    found.reverse();
    numbering.mark = mark;
    numbering.covered = numbering.covered.saturating_add(taken);
    handed(numbering, substitution, found)
}

/// 引数を確かめて、段落の向きを尋ねる。
fn started(owners: &Owners<'_>, args: Args) -> Result<Step<Wanted, Numbering>, Halt> {
    if let Some(result) = checked_objects(owners, args)? {
        return Ok(Step::Done(Answer::new(result)));
    }
    let (_, source, position, length, sink) = args;
    let numbering = Numbering { source: source.0, sink: sink.0, position: position.0, length: length.0, rtl: false, text: Vec::new(), covered: 0, mark: None, stage: Stage::Direction };
    Ok(Step::Ask(Wanted::Direction { source: source.0 }, numbering))
}

/// GetNumberSubstitution の答えた長さと置き換え。
fn answered_substitution(contents: &[Vec<u8>]) -> Result<(u32, u32), Halt> {
    let mut words = contents.iter().map(|bytes| bytes.first_chunk().map(|bytes| u32::from_le_bytes(*bytes)));
    match (words.next(), words.next()) {
        (Some(Some(length)), Some(Some(substitution))) => Ok((length, substitution)),
        _ => Err(refused(DwriteCase::StrangeSource)),
    }
}

/// 呼んだ方法が答えた後の続き。
///
/// # 契約
/// - 拒む: 範囲より短い文章を答える渡し手と、この DLL が作っていない置き換え
/// - 後: 失敗の HRESULT は置き換えを放してからそのまま答え、長さが溢れれば [`OVERFLOW`]。段落の向きは奇数なら右から左で、値は確かめない @test(tests::any_direction_reads_the_text) @test(tests::the_length_must_not_overflow) @test(sake::guests dwnum::the_default_host_matches_windows)
fn resumed(owners: &mut Owners<'_>, mut numbering: Numbering, Answered { result, contents }: Answered) -> Result<Step<Wanted, Numbering>, Halt> {
    let stage = core::mem::replace(&mut numbering.stage, Stage::Direction);
    let failed = result.cast_signed() < 0;
    match stage {
        Stage::Direction => {
            if numbering.length == 0 {
                return Ok(Step::Done(Answer::new(S_OK)));
            }
            numbering.rtl = result & 1 != 0;
            numbering.stage = Stage::Text;
            Ok(Step::Ask(Wanted::Text { source: numbering.source, position: numbering.position }, numbering))
        }
        Stage::Text => {
            if failed {
                return Ok(Step::Done(Answer::new(result)));
            }
            let (text, length) = given(&contents)?;
            if length < numbering.length {
                return Err(refused(DwriteCase::ChunkedNumbers));
            }
            let units = usize::try_from(numbering.length).map_err(|_| long())?;
            let bytes = owners.guest.read_vec(Va::new(text), units.saturating_mul(2))?;
            numbering.text = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            asked(numbering)
        }
        Stage::Substitution => {
            let (length, substitution) = answered_substitution(&contents)?;
            if failed {
                return Ok(released(numbering, substitution, Some(result)));
            }
            chunk(owners, numbering, length, substitution)
        }
        Stage::Set { substitution, runs } => {
            if failed {
                return Ok(released(numbering, substitution, Some(result)));
            }
            handed(numbering, substitution, runs)
        }
        Stage::Released { end: Some(end) } => Ok(Step::Done(Answer::new(end))),
        Stage::Released { end: None } => asked(numbering),
    }
}

/// IDWriteTextAnalyzer::AnalyzeNumberSubstitution。
///
/// 後: 範囲の置き換える数字を受け手に渡して S_OK。
pub struct AnalyzeNumberSubstitution;

impl Operation for AnalyzeNumberSubstitution {
    type Args = Args;
    type State<'a> = Owners<'a>;
    type Ask = Wanted;
    type Next = Numbering;

    fn start(owners: Owners<'_>, args: Args) -> Result<Step<Wanted, Numbering>, Halt> {
        started(&owners, args)
    }

    fn resume(mut owners: Owners<'_>, next: Numbering, answered: Answered) -> Result<Step<Wanted, Numbering>, Halt> {
        resumed(&mut owners, next, answered)
    }
}
