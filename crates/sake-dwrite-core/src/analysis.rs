//! IDWriteTextAnalyzer::AnalyzeLineBreakpoints: 文字の渡し手に尋ねて、範囲の折り返しを受け手に渡す。
//!
//! Windows 実機 (guest/dwlbr.golden) に一致する順: 範囲の前が在れば GetTextBeforePosition、範囲の文章を代わりの書体と同じ読み方
//! ([`Walk`]) で読み、範囲が改行で終わらなければ後の位置を尋ね、最後に受け手の SetLineBreakpoints を一度呼ぶ。渡し手と受け手の失敗の
//! HRESULT はそのまま答える。

use sake_winapi::guest::Va;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::fallback::{self, Walk};
use crate::mapping::given;
use crate::unknown::Owners;
use crate::unknown::ids::Class;

pub mod bidi;
pub mod numbers;
pub mod points;
pub mod script;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 渡し手の GetTextBeforePosition。
    Before {
        /// 渡し手。
        source: u32,
        /// 位置。
        position: u32,
    },
    /// 渡し手の GetTextAtPosition。
    Text {
        /// 渡し手。
        source: u32,
        /// 位置。
        position: u32,
    },
    /// 受け手の SetScriptAnalysis。
    Script {
        /// 受け手。
        sink: u32,
        /// 区切りの初めの位置。
        position: u32,
        /// 区切りの長さ。
        length: u32,
        /// DWRITE_SCRIPT_ANALYSIS の 8 バイト。
        analysis: [u8; 8],
    },
    /// 渡し手の GetParagraphReadingDirection。
    Direction {
        /// 渡し手。
        source: u32,
    },
    /// 渡し手の GetLocaleName。
    Locale {
        /// 渡し手。
        source: u32,
        /// 尋ねる位置。
        position: u32,
    },
    /// 受け手の SetBidiLevel。
    Levels {
        /// 受け手。
        sink: u32,
        /// 区切りの初めの位置。
        position: u32,
        /// 区切りの長さ。
        length: u32,
        /// 階層。
        levels: bidi::Levels,
    },
    /// 渡し手の GetNumberSubstitution。
    Numbers {
        /// 渡し手。
        source: u32,
        /// 尋ねる位置。
        position: u32,
    },
    /// 受け手の SetNumberSubstitution。
    Substituted {
        /// 受け手。
        sink: u32,
        /// 範囲の初めの位置。
        position: u32,
        /// 範囲の長さ。
        length: u32,
        /// 置き換え。
        substitution: u32,
    },
    /// 渡し手の答えた置き換えの Release。
    Release {
        /// 置き換え。
        object: u32,
    },
    /// 受け手の SetLineBreakpoints。
    Set {
        /// 受け手。
        sink: u32,
        /// 範囲の初めの位置。
        position: u32,
        /// 範囲の長さ。
        length: u32,
        /// 単位ごとの折り返し。
        breakpoints: Vec<u8>,
    },
}

/// 呼んだ方法の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    /// 方法の返した値。
    pub result: u32,
    /// 出力先の区画の中身 (方法の引数の順)。
    pub contents: Vec<Vec<u8>>,
}

impl Ask for Wanted {
    type Reply = Answered;
}

/// 呼んでいる方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asking {
    /// 範囲の前の文章。
    Before,
    /// 範囲の文章。
    Text,
    /// 範囲の後の文章。
    Ahead,
    /// 受け手。
    Set,
}

/// 分析の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Analysis {
    /// 渡し手。
    source: u32,
    /// 受け手。
    sink: u32,
    /// 範囲の初めの位置。
    position: u32,
    /// 範囲の長さ。
    length: u32,
    /// 範囲の前の単位。
    prior: Option<u16>,
    /// 尋ねた順の、文字列の答え。
    answers: Vec<Vec<u16>>,
    /// 読み終えた範囲の単位。
    units: Vec<u16>,
    /// 呼んでいる方法。
    asking: Asking,
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

/// 長さにする。
fn wide(value: u32) -> Result<usize, Halt> {
    usize::try_from(value).map_err(|_| refused(DwriteCase::LongString))
}

/// 渡し手か受け手を呼ぶ。
fn asked(mut analysis: Analysis, asking: Asking, offset: usize) -> Result<Step<Wanted, Analysis>, Halt> {
    let offset = u32::try_from(offset).map_err(|_| refused(DwriteCase::LongString))?;
    let position = analysis.position.checked_add(offset).ok_or_else(|| refused(DwriteCase::LongString))?;
    let source = analysis.source;
    let wanted = match asking {
        Asking::Before => Wanted::Before { source, position },
        Asking::Text | Asking::Ahead => Wanted::Text { source, position },
        Asking::Set => return Err(refused(DwriteCase::StrangeSource)),
    };
    analysis.asking = asking;
    Ok(Step::Ask(wanted, analysis))
}

/// 覚えた答えで範囲の単位を読む。
fn read(answers: &[Vec<u16>], length: usize) -> Result<Vec<u16>, fallback::Halt> {
    let mut walk = Walk::new(answers, length)?;
    let mut units = Vec::new();
    let mut at = 0;
    while at < length {
        let Some((point, width)) = walk.at(at)? else { break };
        units.push(unit_of(point, width));
        at = at.saturating_add(1);
    }
    walk.settle()?;
    Ok(units)
}

/// 位置の文字 `point` (単位 `width` 個) の、その位置の単位。
const fn unit_of(point: u32, width: usize) -> u16 {
    let whole = if width == 2 { 0xD800 | (point.wrapping_sub(0x1_0000) >> 10) } else { point };
    let [low, high, ..] = whole.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 範囲を読み進める。読み終えれば、後の文章を尋ねるか、折り返しを渡す。
fn advance(mut analysis: Analysis) -> Result<Step<Wanted, Analysis>, Halt> {
    let length = wide(analysis.length)?;
    match read(&analysis.answers, length) {
        Ok(units) if units.len() == length => analysis.units = units,
        Err(fallback::Halt::Text(at)) => return asked(analysis, Asking::Text, at),
        Err(fallback::Halt::Stop(halt)) => return Err(halt),
        Ok(_) | Err(fallback::Halt::Locale) => return Err(refused(DwriteCase::StrangeSource)),
    }
    if points::ends_line(&analysis.units) {
        return Ok(handed(analysis, false));
    }
    asked(analysis, Asking::Ahead, length)
}

/// 折り返しを受け手に渡す。
fn handed(mut analysis: Analysis, ended: bool) -> Step<Wanted, Analysis> {
    let breakpoints = points::breakpoints(&analysis.units, analysis.prior, ended);
    analysis.asking = Asking::Set;
    Step::Ask(Wanted::Set { sink: analysis.sink, position: analysis.position, length: analysis.length, breakpoints }, analysis)
}

/// IDWriteTextAnalyzer::AnalyzeLineBreakpoints の引数。
type Args = (ComObject, ComObject, Index, DataLength, ComObject);

/// 引数の確かめ。分析しないときの答えの HRESULT。
///
/// # 契約
/// - 拒む: 文字の分析でないオブジェクト
/// - 後: 渡し手か受け手が NULL なら E_INVALIDARG。他は `None` @test(tests::arguments_are_checked_before_the_source) @test(sake::guests dwlbr::the_default_host_matches_windows)
fn checked_objects(owners: &Owners<'_>, (this, source, _, _, sink): Args) -> Result<Option<u32>, Halt> {
    if owners.table.class(this) != Some(Class::Analyzer) {
        return Err(refused(DwriteCase::NotObject));
    }
    Ok((source.0 == 0 || sink.0 == 0).then_some(E_INVALIDARG))
}

/// [`checked_objects`] に加えて、空の範囲は S_OK。
fn checked(owners: &Owners<'_>, args: Args) -> Result<Option<u32>, Halt> {
    let (_, _, _, length, _) = args;
    Ok(checked_objects(owners, args)?.or_else(|| (length.0 == 0).then_some(S_OK)))
}

/// 引数を確かめて、渡し手を呼ぶ。
fn started(owners: &Owners<'_>, args: Args) -> Result<Step<Wanted, Analysis>, Halt> {
    if let Some(result) = checked(owners, args)? {
        return Ok(Step::Done(Answer::new(result)));
    }
    let (_, source, position, length, sink) = args;
    let analysis = Analysis { source: source.0, sink: sink.0, position: position.0, length: length.0, prior: None, answers: Vec::new(), units: Vec::new(), asking: Asking::Before };
    if position.0 == 0 { advance(analysis) } else { asked(analysis, Asking::Before, 0) }
}

/// 呼んだ方法が答えた後の続き。
///
/// # 契約
/// - 後: 失敗の HRESULT はそのまま答える。受け手の後は S_OK。他は次を呼ぶ @test(tests::a_failure_of_the_source_is_the_answer) @test(sake::guests dwlbr::the_default_host_matches_windows)
fn resumed(owners: &mut Owners<'_>, mut analysis: Analysis, Answered { result, contents }: Answered) -> Result<Step<Wanted, Analysis>, Halt> {
    if result.cast_signed() < 0 {
        return Ok(Step::Done(Answer::new(result)));
    }
    match analysis.asking {
        Asking::Set => Ok(Step::Done(Answer::new(S_OK))),
        Asking::Before => {
            let (text, length) = given(&contents)?;
            if let Some(last) = length.checked_sub(1) {
                let at = Va::new(text.wrapping_add(last.wrapping_mul(2)));
                analysis.prior = Some(u16::from_le_bytes(owners.guest.read::<2>(at)?));
            }
            advance(analysis)
        }
        Asking::Text => {
            let (text, length) = given(&contents)?;
            if length == 0 {
                return Err(refused(DwriteCase::StrangeSource));
            }
            let units = wide(length.min(analysis.length))?;
            let bytes = owners.guest.read_vec(Va::new(text), units.saturating_mul(2))?;
            analysis.answers.push(bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect());
            advance(analysis)
        }
        Asking::Ahead => {
            let (_, length) = given(&contents)?;
            Ok(handed(analysis, length == 0))
        }
    }
}

/// IDWriteTextAnalyzer::AnalyzeLineBreakpoints。
///
/// 後: 範囲の折り返しを受け手に一度渡して S_OK。
pub struct AnalyzeLineBreakpoints;

impl Operation for AnalyzeLineBreakpoints {
    type Args = Args;
    type State<'a> = Owners<'a>;
    type Ask = Wanted;
    type Next = Analysis;

    fn start(owners: Owners<'_>, args: Args) -> Result<Step<Wanted, Analysis>, Halt> {
        started(&owners, args)
    }

    fn resume(mut owners: Owners<'_>, next: Analysis, answered: Answered) -> Result<Step<Wanted, Analysis>, Halt> {
        resumed(&mut owners, next, answered)
    }
}
