//! IDWriteTextAnalyzer::AnalyzeScript: 範囲の文章を渡し手に尋ね、用字系の区切りごとに受け手の SetScriptAnalysis を呼ぶ。
//!
//! Windows 実機 (guest/dwscr.golden) に一致する順: GetTextAtPosition で範囲の文章を尋ね、区切りを順に受け手に渡す。渡し手と受け手の失敗の
//! HRESULT はそのまま答える。範囲の文章を分けて答える渡し手は、尋ね直す順が分かっていないので止める。

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Answered, Wanted};
use crate::cases::DwriteCase;
use crate::mapping::given;
use crate::unknown::Owners;
use crate::unknown::ids::Class;

pub mod runs;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 区切りを渡す途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Scripting {
    /// 渡し手。
    source: u32,
    /// 受け手。
    sink: u32,
    /// 範囲の初めの位置。
    position: u32,
    /// 範囲の長さ。
    length: u32,
    /// まだ渡していない区切り (逆順)。渡し手の答えの前は `None`。
    runs: Option<Vec<runs::Run>>,
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

/// DWRITE_SCRIPT_ANALYSIS: 用字系の番号の 16 ビットと、字の形の印の 32 ビット (間は詰め物)。
fn analysis_of(run: runs::Run) -> [u8; 8] {
    let [low, high] = run.script.to_le_bytes();
    [low, high, 0, 0, u8::from(run.blank), 0, 0, 0]
}

/// 次の区切りを受け手に渡す。無ければ S_OK。
fn handed(mut scripting: Scripting) -> Result<Step<Wanted, Scripting>, Halt> {
    let Some(run) = scripting.runs.as_mut().and_then(Vec::pop) else { return Ok(Step::Done(Answer::new(S_OK))) };
    let position = scripting.position.checked_add(run.position).ok_or_else(|| refused(DwriteCase::LongString))?;
    Ok(Step::Ask(Wanted::Script { sink: scripting.sink, position, length: run.length, analysis: analysis_of(run) }, scripting))
}

/// IDWriteTextAnalyzer::AnalyzeScript の引数。
type Args = (ComObject, ComObject, Index, DataLength, ComObject);

/// # 契約
/// - 拒む: 文字の分析でないオブジェクト
/// - 後: 渡し手か受け手が NULL なら E_INVALIDARG。空の範囲は何も呼ばずに S_OK。他は範囲の文章を尋ねる @test(tests::arguments_are_checked_before_the_source) @test(sake::guests dwscr::the_default_host_matches_windows)
fn started(owners: &Owners<'_>, (this, source, position, length, sink): Args) -> Result<Step<Wanted, Scripting>, Halt> {
    if owners.table.class(this) != Some(Class::Analyzer) {
        return Err(refused(DwriteCase::NotObject));
    }
    if source.0 == 0 || sink.0 == 0 {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    if length.0 == 0 {
        return Ok(Step::Done(Answer::new(S_OK)));
    }
    let scripting = Scripting { source: source.0, sink: sink.0, position: position.0, length: length.0, runs: None };
    Ok(Step::Ask(Wanted::Text { source: source.0, position: position.0 }, scripting))
}

/// 呼んだ方法が答えた後の続き。
///
/// # 契約
/// - 拒む: 範囲より短い文章を答える渡し手
/// - 後: 失敗の HRESULT はそのまま答える。他は次の区切りを渡し、無ければ S_OK @test(tests::the_runs_go_to_the_sink_in_order) @test(sake::guests dwscr::the_default_host_matches_windows)
fn resumed(owners: &mut Owners<'_>, mut scripting: Scripting, Answered { result, contents }: Answered) -> Result<Step<Wanted, Scripting>, Halt> {
    if result.cast_signed() < 0 {
        return Ok(Step::Done(Answer::new(result)));
    }
    if scripting.runs.is_none() {
        let (text, length) = given(&contents)?;
        if length < scripting.length {
            return Err(refused(DwriteCase::ChunkedScript));
        }
        let units = usize::try_from(scripting.length).map_err(|_| refused(DwriteCase::LongString))?;
        let bytes = owners.guest.read_vec(Va::new(text), units.saturating_mul(2))?;
        let text: Vec<u16> = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        let mut runs = runs::runs(&text);
        runs.reverse();
        scripting.runs = Some(runs);
    }
    handed(scripting)
}

/// IDWriteTextAnalyzer::AnalyzeScript。
///
/// 後: 範囲の区切りを順に受け手に渡して S_OK。
pub struct AnalyzeScript;

impl Operation for AnalyzeScript {
    type Args = Args;
    type State<'a> = Owners<'a>;
    type Ask = Wanted;
    type Next = Scripting;

    fn start(owners: Owners<'_>, args: Args) -> Result<Step<Wanted, Scripting>, Halt> {
        started(&owners, args)
    }

    fn resume(mut owners: Owners<'_>, next: Scripting, answered: Answered) -> Result<Step<Wanted, Scripting>, Halt> {
        resumed(&mut owners, next, answered)
    }
}
