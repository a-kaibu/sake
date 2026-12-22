//! 環境変数 (kernel32 の `GetEnvironmentVariableA`・`SetEnvironmentVariableA`・`GetEnvironmentStringsA`・
//! `GetEnvironmentStrings`・`FreeEnvironmentStringsA`・`GetEnvironmentStringsW`・`FreeEnvironmentStringsW`)。
//!
//! 環境はプロセスが持つ「名前=値」の並びで、初めは空。名前は大文字と小文字を区別せずに比べ、並びは
//! Windows と同じく名前の大文字にした順に保つ。`GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを
//! 新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、`FreeEnvironmentStringsA` がそれを返す
//! (guest/environ.golden)。`GetEnvironmentStringsW` は同じ並びを既定の ANSI コードページから UTF-16 にした写しを
//! 置く (guest/envw.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, access_violation, state};
use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

pub(super) mod expand;
pub(super) mod wide;

/// 環境変数の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "GetEnvironmentVariableA", get_environment_variable_a),
    api!(Kernel32, "SetEnvironmentVariableA", set_environment_variable_a),
    api!(Kernel32, "GetEnvironmentStringsA", get_environment_strings_a),
    // kernel32 は接尾辞の無い名前も ANSI の写しとして出す (guest/environ.golden の plain.*)。
    api!(Kernel32, "GetEnvironmentStrings", get_environment_strings_a),
    api!(Kernel32, "FreeEnvironmentStringsA", free_environment_strings_a),
    api!(Kernel32, "GetEnvironmentStringsW", get_environment_strings_w),
    api!(Kernel32, "FreeEnvironmentStringsW", free_environment_strings_w),
];

/// 名前と値の長さの上限 (Windows の環境変数の上限、0 を含まない)。
const MAX_TEXT: usize = 32_767;

/// プロセスの環境。
#[derive(Debug, Default)]
pub(in crate::win) struct Environment {
    /// 大文字にした名前から、元の名前と値へ。
    vars: BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
    /// `GetEnvironmentStringsA` が置いた写し: 先頭から長さへ。
    blocks: BTreeMap<u32, u32>,
    /// `GetEnvironmentStringsW` が置いた写し: 先頭から長さへ。
    wide_blocks: BTreeMap<u32, u32>,
}

impl Environment {
    /// 子のプロセスが受け継ぐ環境: 同じ変数の並びで、写しの区画は無い。
    ///
    /// # 契約
    /// - 後: 変数の並びが同じで、`GetEnvironmentStrings*` の写しの無い環境
    pub(in crate::win) fn inherited(&self) -> Environment {
        Environment { vars: self.vars.clone(), blocks: BTreeMap::new(), wide_blocks: BTreeMap::new() }
    }

    /// 名前 `name` (大文字と小文字を区別しない) の変数の値。
    ///
    /// # 契約
    /// - 拒む: 無い変数は `None`
    /// - 後: その変数の値のバイト (GetEnvironmentVariableA が書くもの) @test(sake::guests temppath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&[u8]>)]
    pub(in crate::win::kernel32) fn value(&self, name: &[u8]) -> Option<&[u8]> {
        self.vars.get(&key(name)).map(|(_, value)| value.as_slice())
    }

    /// 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた ANSI のバイト。
    ///
    /// # 契約
    /// - 後: 変数ごとに `名前=値` と 0、最後にもう一つ 0 (変数が無ければ 0 が二つ) @test(sake::guests environ::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 変数の数と長さはどれでも (並べるだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(in crate::win) fn block(&self) -> Vec<u8> {
        let mut block = Vec::new();
        for (name, value) in self.vars.values() {
            block.extend_from_slice(name);
            block.push(b'=');
            block.extend_from_slice(value);
            block.push(0);
        }
        if block.is_empty() {
            block.push(0);
        }
        block.push(0);
        block
    }
}

/// 写しの文字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    /// ANSI (`GetEnvironmentStringsA`)。
    Narrow,
    /// UTF-16 (`GetEnvironmentStringsW`)。
    Wide,
}

/// 比べるための名前 (ASCII の英字を大文字に)。
///
/// # 契約
/// - 後: ASCII の英字を大文字にした名前
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
fn key(name: &[u8]) -> Vec<u8> {
    name.to_ascii_uppercase()
}

/// `addr` の 0 で終わる文字。読めなければ例外、長すぎれば `None`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` の 0 で終わる文字。長すぎれば `None`、読めなければ access violation を上げる答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Option<Vec<u8>>, Reply>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    let at = ctx.at();
    match abi::read_c_string(ctx.process(), ctx.env(), Va::new(addr), MAX_TEXT.saturating_add(1)).or_fault()? {
        Ok(text) => Ok(Ok(text)),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

/// # 契約
/// - 拒む: 名前が長すぎる、または値の長さを表せなければ `End`
/// - 後: 無い変数は ENVVAR_NOT_FOUND で 0。収まらなければ何も書かず 0 を含めた要る大きさ。収まれば 0 で終えて書き長さを返す。読み書きできなければ例外
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_environment_variable_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    const API: &str = "GetEnvironmentVariableA";
    let name = match read_text(ctx, name)? {
        Ok(Some(name)) => name,
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOver32767Chars)),
        Err(reply) => return Ok(reply),
    };
    if !ctx.dll().environment.vars.contains_key(&key(&name)) {
        return ctx.fail(WinError::ENVVAR_NOT_FOUND, 0);
    }
    let (kernel32, _, env) = ctx.parts();
    let Some((_, value)) = kernel32.environment.vars.get(&key(&name)) else {
        return Err(state("確かめた環境変数が無い"));
    };
    let length = u32::try_from(value.len()).map_err(|_| state("値の長さ"))?;
    if length >= size {
        // 収まらなければ、0 を含めた要る大きさを返し、何も書かない。
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    if let Err(reply) = abi::write_c_string(process, env, Va::new(buffer), value).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(length))
}

/// # 契約
/// - 拒む: 名前か値が長すぎれば `End`
/// - 後: 空の名前か先頭の後に = のある名前は INVALID_PARAMETER。値の指し先が 0 なら消す。そうでなければ値を入れる (既にある変数は元の綴りを保つ)。読めなければ例外
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_environment_variable_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, value): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetEnvironmentVariableA";
    let name = match read_text(ctx, name)? {
        Ok(Some(name)) => name,
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOrValueOver32767Chars)),
        Err(reply) => return Ok(reply),
    };
    // 先頭の後の = は名前に入らない (先頭の = は "=C:" などの隠れた変数の名前)。
    if name.is_empty() || name.iter().skip(1).any(|&byte| byte == b'=') {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if value == 0 {
        ctx.dll_mut().environment.vars.remove(&key(&name));
        return Ok(Reply::Return(TRUE));
    }
    let value = match read_text(ctx, value)? {
        Ok(Some(value)) => value,
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOrValueOver32767Chars)),
        Err(reply) => return Ok(reply),
    };
    let upper = key(&name);
    // 既にある変数は、元の名前の綴りを保って値だけを変える。
    let spelled = ctx.dll().environment.vars.get(&upper).map_or(name, |(spelled, _)| spelled.clone());
    ctx.dll_mut().environment.vars.insert(upper, (spelled, value));
    Ok(Reply::Return(TRUE))
}

/// ANSI の並びを既定の ANSI コードページから UTF-16 (リトルエンディアンのバイト) にする。
///
/// # 契約
/// - 拒む: 932 の置き換える変換が失敗すれば `End`
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ文字 (0 も一文字) の UTF-16 のバイト、1252 は MultiByteToWideChar(1252, 0) と同じ表の文字のバイト @test(sake::guests envw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], crate::run::CodePage) -> Result<Vec<u8>, End>)]
fn widen(block: &[u8], code_page: crate::run::CodePage) -> Result<Vec<u8>, End> {
    let units: Vec<u16> = match code_page {
        crate::run::CodePage::Western => block.iter().map(|byte| crate::win::kernel32::codepage::western_unit(*byte)).collect(),
        crate::run::CodePage::Japanese => crate::win::kernel32::codepage::cp932::decode(block, crate::win::kernel32::codepage::cp932::Invalid::Replace).map_err(|_| state("932 の置き換える変換が失敗した"))?,
    };
    Ok(crate::guest::le_bytes(&units))
}

/// 環境の写しを新しい区画に置いて番地を返す。
///
/// # 契約
/// - 拒む: 長さを表せない、または写しを書けなければ `End`
/// - 後: 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた写し (`width` の文字) を新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests environ::the_default_host_matches_windows) @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
fn copy_out(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width) -> Result<Reply, End> {
    let narrow = ctx.dll().environment.block();
    let block = match width {
        Width::Narrow => narrow,
        Width::Wide => widen(&narrow, ctx.core().code_page)?,
    };
    let len = u32::try_from(block.len()).ok().and_then(PageLen::granules).ok_or(state("環境の長さ"))?;
    let Ok(base) = needs::allocate(ctx, len, crate::win::kernel32::vm::Origin::Environment)? else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    abi::write_bytes(ctx.process(), ctx.env(), base, &block).or_fault()?.map_err(|_| state("環境の写しを書けない"))?;
    let blocks = match width {
        Width::Narrow => &mut ctx.dll_mut().environment.blocks,
        Width::Wide => &mut ctx.dll_mut().environment.wide_blocks,
    };
    blocks.insert(base.get(), len.get());
    Ok(Reply::Return(base.get()))
}

/// # 契約
/// - 拒む: 長さを表せない、または写しを書けなければ `End`
/// - 後: 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた写しを新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_environment_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    copy_out(ctx, Width::Narrow)
}

/// # 契約
/// - 拒む: 1252 で ASCII でない環境、長さを表せない、または写しを書けなければ `End`
/// - 後: GetEnvironmentStringsA と同じ並びを既定の ANSI コードページから UTF-16 にした写しを新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    copy_out(ctx, Width::Wide)
}

/// 写しを返す。
///
/// # 契約
/// - 拒む: `width` の写しを返す関数が返していなければ `End` (呼ぶ側が確かめてある内部の不変条件の違反)、外せなければ `End`
/// - 後: 写しの区画を外して TRUE @test(sake::guests environ::the_default_host_matches_windows) @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Width) -> Result<Reply, End>)]
fn free_block(ctx: &mut Ctx<'_, '_, Kernel32>, block: u32, width: Width) -> Result<Reply, End> {
    let blocks = match width {
        Width::Narrow => &mut ctx.dll_mut().environment.blocks,
        Width::Wide => &mut ctx.dll_mut().environment.wide_blocks,
    };
    blocks.remove(&block).ok_or(crate::win::state("返していない環境の写し"))?;
    needs::release(ctx, Va::new(block))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: GetEnvironmentStringsA の返していない指し先、または外せなければ `End`
/// - 後: 写しの区画を外して TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn free_environment_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (block,): (u32,)) -> Result<Reply, End> {
    if !ctx.dll().environment.blocks.contains_key(&block) {
        return Err(unsupported("FreeEnvironmentStringsA", Kernel32Case::NotEnvironmentStringsA));
    }
    free_block(ctx, block, Width::Narrow)
}

/// # 契約
/// - 拒む: GetEnvironmentStringsW の返していない指し先、または外せなければ `End`
/// - 後: 写しの区画を外して TRUE @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn free_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (block,): (u32,)) -> Result<Reply, End> {
    if !ctx.dll().environment.wide_blocks.contains_key(&block) {
        return Err(unsupported("FreeEnvironmentStringsW", Kernel32Case::NotEnvironmentStringsW));
    }
    free_block(ctx, block, Width::Wide)
}
