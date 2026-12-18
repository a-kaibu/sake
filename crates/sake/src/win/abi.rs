//! ゲストとの受け渡し: ゲストのメモリの読み書きと、触れられなかったときの扱い。
//!
//! 処理の関数はゲストのメモリを `Env::mem` で直に触らず、ここの関数で読み書きする。触れられなかったこと
//! (ページが無い・権限が無い) は [`GuestError::Fault`] になり、kome の失敗 ([`End`]) と同じ `?` で上へ渡る。
//! 呼び出し元は API の性質に合わせて一つの方法で扱う:
//! - [`Guest::or_raise`] は、呼び出したスレッドのアクセス違反の例外にする (Windows がゲストの番地を確かめずに触る関数)。
//! - [`Guest::or_unsupported`] は、測っていないので扱わない使い方として止まる。
//! - [`Guest::or_none`] と [`Guest::or_fault`] は、触れられなかったことを API の答え (FALSE など) にする。
//!
//! ゲストの構造体は [`Layout`] で一度だけ配置を書き、[`read_value`] で読む。

use sake_cpu::exec::MemFault;

use super::api::{At, unsupported};
use super::{Env, Reply, Windows, access_violation};
use crate::end::End;
use crate::guest::Va;

/// ゲストのメモリを読み書きできなかった。
#[derive(Debug)]
pub(crate) enum GuestError {
    /// ゲストの番地に触れられなかった (ページが無い・権限が無い)。
    Fault(MemFault),
    /// 実行を止める失敗 (kome の失敗など)。
    End(End),
}

impl From<End> for GuestError {
    fn from(end: End) -> GuestError {
        GuestError::End(end)
    }
}

/// ゲストのメモリを読み書きした結果を、呼び出し元の扱い方に合わせて分ける。
pub(crate) trait Guest<T> {
    /// 触れられなければ、呼び出したスレッドのアクセス違反の例外の答え (`Err` の返事)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読み書きできれば値、触れられなければ `at` の access violation の答え
    /// - 失敗: 何も変えない
    fn or_raise(self, at: At) -> Result<Result<T, Reply>, End>;
    /// 触れられなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読み書きできれば値、触れられなければ `None`
    /// - 失敗: 何も変えない
    fn or_none(self) -> Result<Option<T>, End>;
    /// 触れられなければ、触れられなかった番地と触れ方。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読み書きできれば値、触れられなければその `MemFault`
    /// - 失敗: 何も変えない
    fn or_fault(self) -> Result<Result<T, MemFault>, End>;
    /// 触れられなければ、`api` の扱わない使い方 `case` として止める。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 触れられなければ `api` の `case` の `Unsupported`、止める失敗は `End`
    /// - 後: 読み書きできた値
    /// - 失敗: 何も変えない
    fn or_unsupported(self, api: &'static str, case: &'static str) -> Result<T, End>;
}

impl<T> Guest<T> for Result<T, GuestError> {
    fn or_raise(self, at: At) -> Result<Result<T, Reply>, End> {
        match self {
            Ok(value) => Ok(Ok(value)),
            Err(GuestError::Fault(fault)) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
            Err(GuestError::End(end)) => Err(end),
        }
    }
    fn or_none(self) -> Result<Option<T>, End> {
        self.or_fault().map(Result::ok)
    }
    fn or_fault(self) -> Result<Result<T, MemFault>, End> {
        match self {
            Ok(value) => Ok(Ok(value)),
            Err(GuestError::Fault(fault)) => Ok(Err(fault)),
            Err(GuestError::End(end)) => Err(end),
        }
    }
    fn or_unsupported(self, api: &'static str, case: &'static str) -> Result<T, End> {
        self.or_fault()?.map_err(|_| unsupported(api, case))
    }
}

/// ゲストのメモリに置く値の配置 (小さい端の順のバイト列)。読むためのバイトはスタックに置き、ヒープから取らない。
pub(crate) trait Layout: Sized {
    /// 値のバイトを `fill` で埋めて読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `fill` の失敗
    /// - 後: `fill` が埋めた値の大きさのバイトを小さい端の順に読んだ値
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn read_with(fill: impl FnOnce(&mut [u8]) -> Result<(), GuestError>) -> Result<Self, GuestError>;
}

impl Layout for u32 {
    fn read_with(fill: impl FnOnce(&mut [u8]) -> Result<(), GuestError>) -> Result<u32, GuestError> {
        let mut bytes = [0u8; 4];
        fill(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }
}

impl<const N: usize> Layout for [u32; N] {
    fn read_with(fill: impl FnOnce(&mut [u8]) -> Result<(), GuestError>) -> Result<[u32; N], GuestError> {
        let mut words = [[0u8; 4]; N];
        fill(words.as_flattened_mut())?;
        Ok(words.map(u32::from_le_bytes))
    }
}

impl<const N: usize> Layout for [u8; N] {
    fn read_with(fill: impl FnOnce(&mut [u8]) -> Result<(), GuestError>) -> Result<[u8; N], GuestError> {
        let mut bytes = [0u8; N];
        fill(&mut bytes)?;
        Ok(bytes)
    }
}

/// `addr` にある `T` を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からの値の大きさのバイトを読んだ値
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_value<T: Layout>(win: &Windows, env: &mut Env<'_>, addr: Va) -> Result<T, GuestError> {
    T::read_with(|bytes| read_into(win, env, addr, bytes))
}

/// `addr` から `out` の長さだけ読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からのバイトで `out` を埋めた
/// - 変える: env, out
/// - 失敗: 変えうる env, out — 読むために `Env::mem` で書き換えられる形で借りる。途中まで埋めた `out`。ゲストの状態は変えない
pub(crate) fn read_into(win: &Windows, env: &mut Env<'_>, addr: Va, out: &mut [u8]) -> Result<(), GuestError> {
    env.mem(win.process, |mem| mem.read(addr, out))?.map_err(GuestError::Fault)
}

/// `addr` から `len` バイトを読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からの `len` バイト
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_vec(win: &Windows, env: &mut Env<'_>, addr: Va, len: usize) -> Result<Vec<u8>, GuestError> {
    let mut bytes = vec![0u8; len];
    read_into(win, env, addr, &mut bytes)?;
    Ok(bytes)
}

/// `addr` へ `bytes` を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` から `bytes` を書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(crate) fn write_bytes(win: &Windows, env: &mut Env<'_>, addr: Va, bytes: &[u8]) -> Result<(), GuestError> {
    env.mem(win.process, |mem| mem.write(addr, bytes))?.map_err(GuestError::Fault)
}

