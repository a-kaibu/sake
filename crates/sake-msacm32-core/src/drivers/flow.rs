//! アプリが足した駆動部の変換の流れの手順。決まりは Windows 実機 (guest/acmuser.golden) で測った。

use crate::script::{Shown, Values};
use sake_save::Save;
use crate::state::{Begun, Buffers, Candidate};
use super::manage;
use crate::script::{CLOSE, Param, STREAM_CLOSE, STREAM_CONVERT, STREAM_OPEN, STREAM_PREPARE, STREAM_SIZE, STREAM_UNPREPARE, Script, Step, TAG_DETAILS, Want, Whom, block, word};
use sake_mem::guest::le_bytes;
use sake_num::host_len;
use crate::answers::{INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED};
use super::OPEN_QUERY;
use crate::host::{Block, DONE, Offset, PREPARED, Status};
use crate::record::Record;
use crate::streams::layout::{kept, layout};
use sake_winapi::word::Word;

/// ACMDRVSTREAMSIZE のバイト数。番地の欄は無い。
const SIZE: u32 = 0x10;

/// ACMDRVSTREAMINSTANCE のバイト数。
const fn instance_size(width: Word) -> u32 {
    match width {
        Word::Narrow => 0x28,
        Word::Wide => 0x44,
    }
}

/// ACMFORMATTAGDETAILSW の fdwSupport の語の番号。
const TAG_SUPPORT_AT: usize = 4;

/// 流れを開く引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Beginning {
    /// 駆動部を探す種類と、その仕事 (ACMDRIVERDETAILS_SUPPORTF_CODEC か CONVERTER)。
    pub tag: u32,
    /// 仕事の種類か文字の種類。
    pub kind: u32,
    /// 元の形式と (四の倍数まで 0 で埋めた後の) 先の形式のバイト。
    pub formats: Vec<u8>,
    /// 先の形式の始まりの位置と、二つの形式のバイト数。
    pub second: u32,
    /// バイト数。
    pub size: u32,
    /// dwCallback と dwInstance と fdwOpen。
    pub callback: u64,
    /// 呼び手の dwInstance。
    pub instance: u64,
    /// 呼び手の旗。
    pub flags: u32,
    /// 作る HACMSTREAM。
    pub handle: u32,
    /// 開いた駆動部を決めたなら、その番号と受け手。
    pub opened: Option<(u32, Whom)>,
    /// 決めなければ、順に試す駆動部。
    pub candidates: Vec<Candidate>,
}

/// 流れを開く手順の終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// 流れを作らない答え。
    Answer(u32),
    /// 作った流れ。
    Made(Begun),
    /// Windows に入っている駆動部が開く。
    BuiltIn,
}

/// 元と先の形式を置き、流れの中身を作る。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: ACMDRVSTREAMINSTANCE の番地。後ろに元と先の形式の写し @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, Word, &Beginning) -> Result<u32, _>)]
fn place(script: &mut Script<'_>, width: Word, asked: &Beginning) -> Step<u32> {
    let at = script.ask(Want::Place(asked.size.saturating_add(instance_size(width))))?.value;
    script.ask(Want::Store { at: at.wrapping_add(instance_size(width)), bytes: asked.formats.clone() })?;
    Ok(at)
}

/// 置いた `at` を流れの中身にして、開けるか聞くか、開く。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: ACMDM_STREAM_OPEN の答え。聞くだけなら旗に ACM_STREAMOPENF_QUERY があり、HACMSTREAM は NULL @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, Whom, u32, &Beginning, bool) -> Result<u32, _>)]
fn offer(script: &mut Script<'_>, whom: Whom, at: u32, asked: &Beginning, query: bool) -> Step<u32> {
    let size = instance_size(whom.width);
    let from = at.wrapping_add(size);
    let (flags, handle) = if query { (asked.flags | OPEN_QUERY, 0) } else { (asked.flags, asked.handle) };
    let stream = Record::new(whom.width).dword(size).pointer(from).pointer(Block(from).field(Offset(asked.second))).pointer(0).long(asked.callback).long(asked.instance).dword(flags).dword(0).long(0).pointer(handle);
    script.ask(Want::Store { at, bytes: stream.bytes() })?;
    script.tell(whom, STREAM_OPEN, Values { first: at, second: 0 })
}

/// 流れを開く手順。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 開いた駆動部を決めれば、その ACMDM_STREAM_OPEN の答え。決めなければ [`first`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Beginning) -> Result<Start, _>)]
pub(super) fn begin(script: &mut Script<'_>, asked: &Beginning) -> Step<Start> {
    let Some((serial, whom)) = asked.opened else { return first(script, asked) };
    let at = place(script, whom.width, asked)?;
    let query = asked.flags & OPEN_QUERY != 0;
    let answer = offer(script, whom, at, asked, query)?;
    if query || answer != NOERROR {
        return Ok(Start::Answer(answer));
    }
    Ok(Start::Made(Begun { serial, whom, at, owned: false }))
}

/// 駆動部を順に試して、初めに受け取るもので流れを開く。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 探す種類の説明、開くこと、開けるかの問いの全てに応じた初めの駆動部。無ければ最後のエラーを 0 にして ACMERR_NOTPOSSIBLE @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Beginning) -> Result<Start, _>)]
fn first(script: &mut Script<'_>, asked: &Beginning) -> Step<Start> {
    for candidate in &asked.candidates {
        let Candidate::Own { serial, whom } = *candidate else { return Ok(Start::BuiltIn) };
        if let Some(start) = tried(script, serial, whom, asked)? {
            return Ok(start);
        }
    }
    script.ask(Want::Quiet)?;
    Ok(Start::Answer(NOTPOSSIBLE))
}

/// 一つの駆動部を試す。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 探す種類の説明 (その fdwSupport に仕事が無いことを含む) か、開くことか、開けるかの問いを断れば `None` (開いていれば閉じる)。問いだけなら閉じて MMSYSERR_NOERROR、他は開いた流れ。開けると答えた後で断れば閉じてその答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, u32, Whom, &Beginning) -> Result<Option<Start>, _>)]
fn tried(script: &mut Script<'_>, serial: u32, whom: Whom, asked: &Beginning) -> Step<Option<Start>> {
    let told = script.show(whom, TAG_DETAILS, Shown { block: block(&[manage::TAG_SIZE, 0, asked.tag], host_len(manage::TAG_SIZE)), second: 1 })?;
    if told.value != NOERROR || word(&told.block, TAG_SUPPORT_AT) & asked.kind == 0 {
        return Ok(None);
    }
    let Ok(whom) = manage::open(script, whom)? else { return Ok(None) };
    let at = place(script, whom.width, asked)?;
    if offer(script, whom, at, asked, true)? != NOERROR {
        script.tell(whom, CLOSE, Values::default())?;
        return Ok(None);
    }
    if asked.flags & OPEN_QUERY != 0 {
        script.tell(whom, CLOSE, Values::default())?;
        return Ok(Some(Start::Answer(NOERROR)));
    }
    let answer = offer(script, whom, at, asked, false)?;
    if answer != NOERROR {
        script.tell(whom, CLOSE, Values::default())?;
        return Ok(Some(Start::Answer(answer)));
    }
    Ok(Some(Start::Made(Begun { serial, whom, at, owned: true })))
}

/// 大きさを聞く。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 断ればその答え、他は向き (`back` は先から元) の大きさ @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Script, &Begun, u32, bool) -> Result<Result<u32, u32>, _>)]
pub(super) fn size(script: &mut Script<'_>, begun: &Begun, bytes: u32, back: bool) -> Step<Result<u32, u32>> {
    let (words, at) = if back { ([SIZE, 1, 0, bytes], 2) } else { ([SIZE, 0, bytes, 0], 3) };
    let told = script.ask(Want::Send { whom: begun.whom, message: STREAM_SIZE, first: Param::Value(begun.at), second: Param::Block(le_bytes(&words)) })?;
    Ok(if told.value == NOERROR { Ok(word(&told.block, at)) } else { Err(told.value) })
}

/// 頭の番地と、読んだときの印と、元と先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct StreamHead {
    /// ACMSTREAMHEADER の番地。
    pub at: u32,
    /// fdwStatus。
    pub status: u32,
    /// 元と先。
    pub buffers: Buffers,
}

/// 頭を用意する。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: 元の大きさを断るか、ACMDM_STREAM_PREPARE に MMSYSERR_NOTSUPPORTED でない失敗を答えればその答え、他は管理の欄と PREPARED の印を書いて MMSYSERR_NOERROR @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Begun, u32, &StreamHead) -> Result<u32, _>)]
pub(super) fn prepare(script: &mut Script<'_>, begun: &Begun, handle: u32, head: &StreamHead) -> Step<u32> {
    if let Err(answer) = size(script, begun, head.buffers.given, false)? {
        return Ok(answer);
    }
    let answer = script.tell(begun.whom, STREAM_PREPARE, Values { first: begun.at, second: head.at })?;
    if answer != NOERROR && answer != NOTSUPPORTED {
        return Ok(answer);
    }
    let bytes = kept(begun.whom.width, Some((handle, head.buffers)));
    script.ask(Want::Store { at: head.at.wrapping_add(layout(begun.whom.width).kept), bytes })?;
    script.store(head.at.wrapping_add(4), &[head.status | PREPARED])?;
    Ok(NOERROR)
}

/// 変換する。使った数と書いた数は呼び手が 0 にしてある。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: DONE の印を下ろし旗を置いた頭を渡した ACMDM_STREAM_CONVERT の答え。MMSYSERR_NOERROR なら DONE の印を立てる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Begun, &StreamHead, u32) -> Result<u32, _>)]
pub(super) fn convert(script: &mut Script<'_>, begun: &Begun, head: &StreamHead, flags: u32) -> Step<u32> {
    script.store(head.at.wrapping_add(4), &[Status(head.status).undone()])?;
    script.store(head.at.wrapping_add(layout(begun.whom.width).flags), &[flags])?;
    let answer = script.tell(begun.whom, STREAM_CONVERT, Values { first: begun.at, second: head.at })?;
    if answer == NOERROR {
        script.store(head.at.wrapping_add(4), &[head.status | DONE])?;
    }
    Ok(answer)
}

/// 用意した頭を下ろす。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: ACMDM_STREAM_UNPREPARE に MMSYSERR_NOTSUPPORTED でない失敗を答えればその答え、他は管理の欄を 0 にし PREPARED の印を下ろして、元と先が用意したとき (`before`) と同じなら MMSYSERR_NOERROR、違えば MMSYSERR_INVALPARAM。頭の大きさは、知らせる前に用意したときのものに戻る @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Begun, &StreamHead, &Buffers) -> Result<u32, _>)]
pub(super) fn unprepare(script: &mut Script<'_>, begun: &Begun, head: &StreamHead, before: &Buffers) -> Step<u32> {
    let layout = layout(begun.whom.width);
    script.store(head.at.wrapping_add(layout.flags), &[0])?;
    for (at, kept) in [(layout.given, before.given), (layout.room, before.room)] {
        script.store(Block(head.at).field(Offset(at)), &[kept])?;
    }
    let answer = script.tell(begun.whom, STREAM_UNPREPARE, Values { first: begun.at, second: head.at })?;
    if answer != NOERROR && answer != NOTSUPPORTED {
        return Ok(answer);
    }
    script.ask(Want::Store { at: head.at.wrapping_add(layout.kept), bytes: kept(begun.whom.width, None) })?;
    script.store(head.at.wrapping_add(4), &[Status(head.status).unprepared()])?;
    Ok(if *before == head.buffers { NOERROR } else { INVALPARAM })
}

/// 流れを閉じる。
///
/// # 契約
/// - 拒む: 答えの要ること
/// - 後: ACMDM_STREAM_CLOSE の答え。断らなければ、流れのために開いた駆動部を閉じる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Begun) -> Result<u32, _>)]
pub(super) fn end(script: &mut Script<'_>, begun: &Begun) -> Step<u32> {
    let answer = script.tell(begun.whom, STREAM_CLOSE, Values { first: begun.at, second: 0 })?;
    if answer == NOERROR && begun.owned {
        script.tell(begun.whom, CLOSE, Values::default())?;
    }
    Ok(answer)
}
