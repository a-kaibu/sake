//! 環境変数 (kernel32 の `GetEnvironmentVariableA`・`SetEnvironmentVariableA`・`GetEnvironmentStringsA`・
//! `FreeEnvironmentStringsA`)。
//!
//! 環境はプロセスが持つ「名前=値」の並びで、初めは空。名前は大文字と小文字を区別せずに比べ、並びは
//! Windows と同じく名前の大文字にした順に保つ。`GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを
//! 新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、`FreeEnvironmentStringsA` がそれを返す
//! (guest/environ.golden)。

use std::collections::BTreeMap;

use super::api::{Api, At, FALSE, TRUE, api, unsupported, write_guest};
use super::error::WinError;
use super::{Env, GRANULE, Reply, Windows, access_violation, state};
use crate::end::End;
use crate::guest::{Va, align_up};

/// 環境変数の関数。
pub static APIS: [Api; 4] = [
    api!("kernel32", "GetEnvironmentVariableA", get_environment_variable_a, 3),
    api!("kernel32", "SetEnvironmentVariableA", set_environment_variable_a, 2),
    api!("kernel32", "GetEnvironmentStringsA", get_environment_strings_a, 0),
    api!("kernel32", "FreeEnvironmentStringsA", free_environment_strings_a, 1),
];

/// 名前と値の長さの上限 (Windows の環境変数の上限、0 を含まない)。
const MAX_TEXT: usize = 32_767;

/// プロセスの環境。
#[derive(Debug, Default)]
pub(super) struct Environment {
    /// 大文字にした名前から、元の名前と値へ。
    vars: BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
    /// `GetEnvironmentStringsA` が置いた写し: 先頭から長さへ。
    blocks: BTreeMap<u32, u32>,
}

/// 比べるための名前 (ASCII の英字を大文字に)。
fn key(name: &[u8]) -> Vec<u8> {
    name.to_ascii_uppercase()
}

/// `addr` の 0 で終わる文字。読めなければ例外、長すぎれば `None`。
fn read_text(win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    match env.mem(win.process, |mem| mem.read_c_string(Va::new(addr), MAX_TEXT.saturating_add(1)))? {
        Ok(text) => Ok(Ok(text)),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

fn get_environment_variable_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name, buffer, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetEnvironmentVariableA";
    let name = match read_text(win, env, at, name)? {
        Ok(Some(name)) => name,
        Ok(None) => return Err(unsupported(API, "32767 文字を超える名前")),
        Err(reply) => return Ok(reply),
    };
    let Some((_, value)) = win.environment.vars.get(&key(&name)) else {
        return win.fail(env, at.thread, WinError::ENVVAR_NOT_FOUND, 0);
    };
    let length = u32::try_from(value.len()).map_err(|_| state("値の長さ"))?;
    if length >= size {
        // 収まらなければ、0 を含めた要る大きさを返し、何も書かない。
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    let mut text = value.clone();
    text.push(0);
    if let Err(reply) = write_guest(win, env, at, buffer, &text)? {
        return Ok(reply);
    }
    if length == 0 {
        // 空の値は 0 を返すので、最後のエラーを 0 にして「無い」と見分ける。
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    Ok(Reply::Return(length))
}

fn set_environment_variable_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name, value]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SetEnvironmentVariableA";
    let name = match read_text(win, env, at, name)? {
        Ok(Some(name)) => name,
        Ok(None) => return Err(unsupported(API, "32767 文字を超える名前か値")),
        Err(reply) => return Ok(reply),
    };
    // 先頭の後の = は名前に入らない (先頭の = は "=C:" などの隠れた変数の名前)。
    if name.is_empty() || name.iter().skip(1).any(|&byte| byte == b'=') {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE);
    }
    if value == 0 {
        win.environment.vars.remove(&key(&name));
        return Ok(Reply::Return(TRUE));
    }
    let value = match read_text(win, env, at, value)? {
        Ok(Some(value)) => value,
        Ok(None) => return Err(unsupported(API, "32767 文字を超える名前か値")),
        Err(reply) => return Ok(reply),
    };
    let upper = key(&name);
    // 既にある変数は、元の名前の綴りを保って値だけを変える。
    let spelled = win.environment.vars.get(&upper).map_or(name, |(spelled, _)| spelled.clone());
    win.environment.vars.insert(upper, (spelled, value));
    Ok(Reply::Return(TRUE))
}

fn get_environment_strings_a(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    let mut block = Vec::new();
    for (name, value) in win.environment.vars.values() {
        block.extend_from_slice(name);
        block.push(b'=');
        block.extend_from_slice(value);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    let len = u32::try_from(block.len()).ok().and_then(|len| align_up(len, GRANULE)).ok_or(state("環境の長さ"))?;
    let Some(base) = win.find_user(env, len)? else {
        return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0);
    };
    if env.commit(win.process, base, len, kome::Prot::READ_WRITE)?.is_err() {
        return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0);
    }
    env.mem(win.process, |mem| mem.write(base, &block))?.map_err(|_| state("環境の写しを書けない"))?;
    win.environment.blocks.insert(base.get(), len);
    Ok(Reply::Return(base.get()))
}

fn free_environment_strings_a(win: &mut Windows, env: &mut Env<'_>, _: At, [block]: [u32; 1]) -> Result<Reply, End> {
    let Some(len) = win.environment.blocks.remove(&block) else {
        return Err(unsupported("FreeEnvironmentStringsA", "GetEnvironmentStringsA の返していない指し先"));
    };
    win.unmap(env, Va::new(block), len)?;
    Ok(Reply::Return(TRUE))
}
