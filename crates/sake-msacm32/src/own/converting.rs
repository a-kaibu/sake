//! 自前のドライバの形式の提案と、変換を開く流れ。

use sake_msacm32_core::host::Formats;
use sake_num::{Absent, OrAbsent as _};
use super::super::Msacm32;
use super::super::driver::{INVALPARAM, NOTPOSSIBLE, Place, SUPPORT_CODEC, load};
use sake_msacm32_core::format::TAG_PCM;
use super::super::stream::{OPEN_ASYNC, OpenArgs};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use super::*;

/// acmFormatSuggest の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    /// HACMDRIVER。
    pub(crate) handle: u32,
    /// 元の形式。
    pub(crate) from: u32,
    /// 写す先とバイト数。
    pub(crate) to: u32,
    pub(crate) room: u32,
    /// fdwSuggest。
    pub(crate) flags: u32,
}

/// acmFormatSuggest の、足した駆動部の答え。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 読めない形式は `Unsupported`。[`start`] の拒むもの
/// - 後: 開いた駆動部を決めず、扱う足した駆動部も無ければ `None`。開いた駆動部の扱わない種類を求めれば ACMERR_NOTPOSSIBLE、種類を決めずに最も大きい形式に足りない写す先は MMSYSERR_INVALPARAM (最後のエラーは変えない)、他は [`manage::suggest`] の答え。PCM の元の種類を決めない問いは PCM を求めるものとして始める @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Asked) -> Result<Option<Reply>, End>)]
pub(crate) fn suggest(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, asked: Asked) -> Result<Option<Reply>, End> {
    let Asked { handle, from, to, room, flags } = asked;
    if ctx.dll().handles.added.is_empty() {
        return Ok(None);
    }
    let (source, given) = shape(ctx, api, from)?;
    let wished = if flags & SUGGEST_TAG == 0 { None } else { Some(short(ctx, api, to)?) };
    if handle != 0 {
        let Some(whom) = ctx.dll().handles.own_opened(handle) else { return Ok(None) };
        let open = ctx.dll().handles.opened_own.get(&handle).map(|open| open.whom).absent(Absent::NotFound, whom);
        let Some(size) = ctx.dll().handles.own_named(handle).and_then(|added| added.size(wished)) else { return Ok(Some(Reply::Return(NOTPOSSIBLE))) };
        if wished.is_none() && room < size {
            return Ok(Some(Reply::Return(INVALPARAM)));
        }
        let sizer = wished.map(|tag| (whom, tag));
        let asked = Suggestion { from, given, to, room, flags, sizer, before: vec![open], built_in: None, after: Vec::new(), searching: false, implied: false };
        return start(ctx, Operation::Suggest(asked)).map(Some);
    }
    let implied = wished.is_none() && source == u32::from(TAG_PCM);
    let (wished, flags) = if implied { (Some(source), flags | SUGGEST_TAG) } else { (wished, flags) };
    let state = &ctx.dll().handles;
    let whoms = |global: bool| -> Vec<Whom> { state.both(global, Pair { from: source, to: wished }).into_iter().map(|(_, whom)| whom).collect() };
    let (before, after) = (whoms(false), whoms(true));
    if before.is_empty() && after.is_empty() {
        return Ok(None);
    }
    let sizer = wished.and_then(|tag| match state.describer(tag) {
        Pick::Own(whom) => Some((whom, tag)),
        Pick::Other => None,
    });
    if wished.is_none() && room < Place::largest(None).max(state.own_largest(None)).absent_default(Absent::Empty) {
        return Ok(Some(Reply::Return(INVALPARAM)));
    }
    let built_in = super::super::suggest::built_in(ctx, api, Asked { handle, from, to, room, flags }, source, wished)?;
    let asked = Suggestion { from, given, to, room, flags, sizer, before, built_in, after, searching: true, implied };
    start(ctx, Operation::Suggest(asked)).map(Some)
}

/// 番地 `at` の 16 ビットの欄 (形式の種類の番号か cbSize)。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 小さい端の順の値 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<u32, End>)]
pub(crate) fn short(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32) -> Result<u32, End> {
    let bytes: [u8; 2] = abi::read_value(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    Ok(u32::from(u16::from_le_bytes(bytes)))
}

/// acmStreamOpen の、足した駆動部の答え。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 足した駆動部へのフィルターは `OwnFilter`、尽きた HACMSTREAM、読めない形式は `Unsupported`。[`start`] の拒むもの
/// - 後: 足した駆動部が関わらなければ `None`。開いた駆動部を決めた非同期の流れと、その駆動部のしない仕事 (同じ種類どうしの変換器か、違う種類の圧縮器) は ACMERR_NOTPOSSIBLE、他は [`flow::begin`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, OpenArgs) -> Result<Option<Reply>, End>)]
pub(crate) fn begin(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, args: OpenArgs) -> Result<Option<Reply>, End> {
    let opened = ctx.dll().handles.opened_own.get(&args.driver).copied();
    if opened.is_none() && (args.driver != 0 || args.filter != 0 || args.flags & OPEN_ASYNC != 0 || ctx.dll().handles.added.is_empty()) {
        return Ok(None);
    }
    if args.filter != 0 {
        return Err(unsupported(api, Msacm32Case::OwnFilter));
    }
    if args.flags & OPEN_ASYNC != 0 {
        return Ok(Some(Reply::Return(NOTPOSSIBLE)));
    }
    let (source, given) = shape(ctx, api, args.from)?;
    let (target, room) = shape(ctx, api, args.to)?;
    // 同じ種類どうしは変換器、違えば圧縮器の仕事で、駆動部は PCM でない側の種類で探す。
    let kind = if source == target { SUPPORT_CONVERTER } else { SUPPORT_CODEC };
    let tag = if source == u32::from(TAG_PCM) { target } else { source };
    let state = &ctx.dll().handles;
    let (mut candidates, after) = (state.openers(false, Want { tag, kind }), state.openers(true, Want { tag, kind }));
    if let Some(open) = opened
        && state.added.get(&open.serial).is_none_or(|added| added.support & kind == 0)
    {
        return Ok(Some(Reply::Return(NOTPOSSIBLE)));
    }
    if opened.is_none() {
        if candidates.is_empty() && after.is_empty() {
            return Ok(None);
        }
        load(ctx)?;
        if super::super::stream::converts(ctx, args)? {
            candidates.push(Candidate::BuiltIn);
        }
        candidates.extend(after);
    }
    let handle = ctx.dll_mut().handles.issue_stream().ok_or(unsupported(api, Msacm32Case::StreamsRunOut))?;
    // PCM の形式の後ろの cbSize は 0。
    let placed = Formats { given, room };
    let second = placed.second();
    let mut formats = read_format(ctx, api, args.from, given)?;
    formats.resize(host_len(second), 0);
    formats.extend(read_format(ctx, api, args.to, room)?);
    let size = placed.size();
    formats.resize(host_len(size), 0);
    let opened = opened.map(|open| (open.serial, open.whom));
    let asked = Beginning { tag, kind, formats, second, size, callback: args.callback, instance: args.instance, flags: args.flags, handle, opened, candidates };
    start(ctx, Operation::Begin { asked, args }).map(Some)
}

/// 形式の `size` バイト。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: ゲストのメモリのバイト @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read_format(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32, size: u32) -> Result<Vec<u8>, End> {
    abi::read_vec(ctx.process(), ctx.env(), Va::new(at), host_len(size)).or_unsupported(api, Msacm32Case::UnreadableArgs)
}
