//! 計測の印 (D3DPERF_*) と、デバッグの版の出力の関数 (DebugSetMute)。計測の道具はつながっていないので、印は何も起こさない。
//!
//! Windows 実機 (guest/d3d9perf.golden): D3DPERF_BeginEvent と D3DPERF_EndEvent は釣り合いに関わらず -1、
//! D3DPERF_QueryRepeatFrame と D3DPERF_GetStatus は D3DPERF_SetOptions の後でも 0。プロセスで最初の D3DPERF_EndEvent は
//! 計測の道具を探して最後のエラーを ERROR_MOD_NOT_FOUND にし、その後のどの関数も最後のエラーを変えない。

use sake_winapi::args::{Color, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calling::refused;
use super::cases::D3d9Case;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 印の段の無いことを表す答え。
const NO_LEVEL: u32 = u32::MAX;

/// 計測の方法の借りる状態。
pub struct Marking<'a> {
    /// D3DPERF_EndEvent が計測の道具を探したか。
    pub sought: &'a mut bool,
}

/// 計測の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// D3DPERF_BeginEvent。
    Begin,
    /// D3DPERF_EndEvent。
    End,
    /// D3DPERF_GetStatus・D3DPERF_QueryRepeatFrame・D3DPERF_SetMarker・D3DPERF_SetOptions・D3DPERF_SetRegion。
    Other,
    /// DebugSetMute (デバッグの版でない d3d9.dll は何も出力しないので、黙らせるものは無い)。
    Mute,
}

impl Mark {
    /// 答えと、計測の道具を初めて探すか。`sought` は D3DPERF_EndEvent がもう探したか。
    ///
    /// # 契約
    /// - 拒む: 探す前の、D3DPERF_EndEvent と DebugSetMute でない関数なら `None`
    /// - 後: 印の始まりと終わりは -1、他は 0。初めて探すのは最初の D3DPERF_EndEvent だけ @kani(d3d9_marker_answers) @test(tests::only_the_first_end_searches_for_the_tool)
    #[flux_rs::spec(fn(Mark, bool) -> Option<(u32, bool)>)]
    const fn answer(self, sought: bool) -> Option<(u32, bool)> {
        let value = match self {
            Mark::End => return Some((NO_LEVEL, !sought)),
            Mark::Mute => return Some((0, false)),
            Mark::Begin => NO_LEVEL,
            Mark::Other => 0,
        };
        if sought { Some((value, false)) } else { None }
    }
}

/// 計測の関数の答え。初めて計測の道具を探すなら最後のエラーは ERROR_MOD_NOT_FOUND。
fn marked(state: Marking<'_>, mark: Mark) -> Result<Answer, Halt> {
    let (value, seeks) = mark.answer(*state.sought).ok_or_else(|| refused(D3d9Case::FirstMarker))?;
    if seeks {
        *state.sought = true;
        return Ok(Answer::fail(WinError::MOD_NOT_FOUND, value));
    }
    Ok(Answer::new(value))
}

/// D3DPERF_EndEvent。
///
/// # 契約
/// - 拒む: なし (いつも答える)
/// - 後: -1。プロセスで最初なら最後のエラーは ERROR_MOD_NOT_FOUND @test(tests::only_the_first_end_searches_for_the_tool)
pub fn end_event(state: Marking<'_>, (): ()) -> Result<Answer, Halt> {
    marked(state, Mark::End)
}

/// D3DPERF_BeginEvent。
///
/// # 契約
/// - 拒む: [`Mark::answer`] の拒むものなら止まる
/// - 後: -1 @test(tests::only_the_first_end_searches_for_the_tool)
pub fn begin_event(state: Marking<'_>, (_color, _name): (Color, Va)) -> Result<Answer, Halt> {
    marked(state, Mark::Begin)
}

/// D3DPERF_GetStatus。
///
/// # 契約
/// - 拒む: [`Mark::answer`] の拒むものなら止まる
/// - 後: 0 (計測の道具は無い) @test(tests::only_the_first_end_searches_for_the_tool)
pub fn get_status(state: Marking<'_>, (): ()) -> Result<Answer, Halt> {
    marked(state, Mark::Other)
}

/// D3DPERF_QueryRepeatFrame。
///
/// # 契約
/// - 拒む: [`Mark::answer`] の拒むものなら止まる
/// - 後: FALSE @test(tests::only_the_first_end_searches_for_the_tool)
pub fn query_repeat_frame(state: Marking<'_>, (): ()) -> Result<Answer, Halt> {
    marked(state, Mark::Other)
}

/// D3DPERF_SetMarker と D3DPERF_SetRegion。
///
/// # 契約
/// - 拒む: [`Mark::answer`] の拒むものなら止まる
/// - 後: 何も起こさない @test(tests::only_the_first_end_searches_for_the_tool)
pub fn set_mark(state: Marking<'_>, (_color, _name): (Color, Va)) -> Result<Answer, Halt> {
    marked(state, Mark::Other)
}

/// D3DPERF_SetOptions。
///
/// # 契約
/// - 拒む: [`Mark::answer`] の拒むものなら止まる
/// - 後: 何も起こさない @test(tests::only_the_first_end_searches_for_the_tool)
pub fn set_options(state: Marking<'_>, (_options,): (Flags,)) -> Result<Answer, Halt> {
    marked(state, Mark::Other)
}

/// DebugSetMute。
///
/// # 契約
/// - 拒む: なし (いつも答える)
/// - 後: 何も起こさず、最後のエラーも変えない @test(tests::only_the_first_end_searches_for_the_tool)
pub fn debug_set_mute(state: Marking<'_>, (): ()) -> Result<Answer, Halt> {
    marked(state, Mark::Mute)
}
