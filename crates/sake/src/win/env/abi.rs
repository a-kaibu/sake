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

use crate::win::cases::Case;
use sake_cpu::exec::MemFault;

use crate::win::api::{At, unsupported};
use kome::ProcessId;

use super::Env;
use crate::win::{Reply, access_violation};
use crate::end::End;
use crate::guest::Va;
use crate::mem::Memory;
use crate::text::Wide;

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
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読み書きできれば値、触れられなければ `at` の access violation の答え
    /// - 失敗: 何も変えない
    fn or_raise(self, at: At) -> Result<Result<T, Reply>, End>;
    /// 触れられなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読み書きできれば値、触れられなければ `None`
    /// - 失敗: 何も変えない
    fn or_none(self) -> Result<Option<T>, End>;
    /// 触れられなければ、触れられなかった番地と触れ方。
    ///
    /// # 契約
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読み書きできれば値、触れられなければその `MemFault`
    /// - 失敗: 何も変えない
    fn or_fault(self) -> Result<Result<T, MemFault>, End>;
    /// 触れられなければ、`api` の扱わない使い方 `case` として止める。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ `api` の `case` の `Unsupported`、止める失敗は `End`
    /// - 後: 読み書きできた値
    /// - 失敗: 何も変えない
    fn or_unsupported(self, api: &'static str, case: impl Into<Case>) -> Result<T, End>;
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
    fn or_unsupported(self, api: &'static str, case: impl Into<Case>) -> Result<T, End> {
        self.or_fault()?.map_err(|_| unsupported(api, case))
    }
}

/// ゲストのメモリに置く値の配置 (小さい端の順のバイト列)。読むためのバイトはスタックに置き、ヒープから取らない。
pub(crate) trait Layout: Sized {
    /// 値のバイトを `fill` で埋めて読む。
    ///
    /// # 契約
    /// - 拒む: `fill` の失敗
    /// - 後: `fill` が埋めた値の大きさのバイトを小さい端の順に読んだ値
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (fill の埋めたバイトを読むだけ)
    #[flux_rs::spec(fn<F>(F) -> Result<Self, GuestError>)]
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<Self, GuestError>;
}

impl Layout for u32 {
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (fill の埋めたバイトを読むだけ)
    #[flux_rs::spec(fn<F>(F) -> Result<u32, GuestError>)]
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<u32, GuestError> {
        let mut bytes = [0u8; 4];
        fill(&mut bytes)?;
        Ok(Self::from_le_bytes(bytes))
    }
}

/// 数を並べた配列の [`Layout`]。
macro_rules! number_arrays {
    ($($number:ty),+) => {$(
        impl<const N: usize> Layout for [$number; N] {
            ///
            /// 篩型で絞らない: 整数を受け取らず返さない (fill の埋めたバイトを読むだけ)
            #[flux_rs::spec(fn<F>(F) -> Result<[$number; _], GuestError>)]
            fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<[$number; N], GuestError> {
                let mut numbers = [[0u8; size_of::<$number>()]; N];
                fill(numbers.as_flattened_mut())?;
                Ok(numbers.map(<$number>::from_le_bytes))
            }
        }
    )+};
}

number_arrays!(u32, i32, u16, i16, i8, f32, f64);

impl<const N: usize> Layout for [u8; N] {
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (fill の埋めたバイトを読むだけ)
    #[flux_rs::spec(fn<F>(F) -> Result<[u8; _], GuestError>)]
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<[u8; N], GuestError> {
        let mut bytes = [0u8; N];
        fill(&mut bytes)?;
        Ok(bytes)
    }
}

impl Layout for crate::win::geom::Rect<i32> {
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (fill の埋めたバイトを読むだけ)
    #[flux_rs::spec(fn<F>(F) -> Result<crate::win::geom::Rect<i32>, GuestError>)]
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<Self, GuestError> {
        let mut bytes = [0u8; 16];
        fill(&mut bytes)?;
        Ok(Self::from_bytes(bytes))
    }
}

/// `addr` にある `T` を読む。
///
/// # 契約
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からの値の大きさのバイトを読んだ値
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_value<T: Layout>(process: ProcessId, env: &mut Env<'_>, addr: Va) -> Result<T, GuestError> {
    T::read_with(|bytes| read_into(process, env, addr, bytes))
}

/// `addr` から `out` の長さだけ読む。
///
/// # 契約
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からのバイトで `out` を埋めた
/// - 変える: env, out
/// - 失敗: 変えうる env, out — 読むために `Env::mem` で書き換えられる形で借りる。途中まで埋めた `out`。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, &mut [u8]) -> Result<(), GuestError>)]
pub(crate) fn read_into(process: ProcessId, env: &mut Env<'_>, addr: Va, out: &mut [u8]) -> Result<(), GuestError> {
    env.mem(process, |mem| mem.read(addr, out))?.map_err(GuestError::Fault)
}

/// `addr` から `len` バイトを読む。
///
/// # 契約
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からの `len` バイト
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Vec<u8>, GuestError>)]
pub(crate) fn read_vec(process: ProcessId, env: &mut Env<'_>, addr: Va, len: usize) -> Result<Vec<u8>, GuestError> {
    let mut bytes = vec![0u8; len];
    read_into(process, env, addr, &mut bytes)?;
    Ok(bytes)
}

/// `addr` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` から `bytes` を書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, &[u8]) -> Result<(), GuestError>)]
pub(crate) fn write_bytes(process: ProcessId, env: &mut Env<'_>, addr: Va, bytes: &[u8]) -> Result<(), GuestError> {
    env.mem(process, |mem| mem.write(addr, bytes))?.map_err(GuestError::Fault)
}


/// `addr` へ 32 ビットの値 `value` を小さい端の順に書く。
///
/// # 契約
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` からの 4 バイトに `value` を書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, u32) -> Result<(), GuestError>)]
pub(crate) fn write_u32(process: ProcessId, env: &mut Env<'_>, addr: Va, value: u32) -> Result<(), GuestError> {
    write_bytes(process, env, addr, &value.to_le_bytes())
}

/// `addr` の 32 ビットの値を `change` で書き換え、前の値を返す。CPU の読んで書く一つの命令と同じく、
/// 触れられなければ書く触れ方の失敗。
///
/// # 契約
/// - 拒む: 書けなければ書く触れ方の `Fault`、kome の失敗なら `End`
/// - 後: `addr` へ `change(前の値)` を書き、前の値を返す @test(sake::guests intercmp::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 触れるために `Env::mem` で書き換えられる形で借りる。ゲストのメモリは変えない
/// - 順序: 書けることを確かめてから読む
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn<F>(ProcessId, &mut Env, Va, F) -> Result<u32, GuestError>)]
pub(crate) fn modify_u32<F: Fn(u32) -> u32>(process: ProcessId, env: &mut Env<'_>, addr: Va, change: F) -> Result<u32, GuestError> {
    env.mem(process, |mem| {
        let mut bytes = [0; 4];
        mem.probe(addr, bytes.len(), sake_cpu::exec::Access::Write)?;
        mem.read(addr, &mut bytes)?;
        let old = u32::from_le_bytes(bytes);
        mem.write(addr, &change(old).to_le_bytes())?;
        Ok(old)
    })?
    .map_err(GuestError::Fault)
}

/// `addr` から 0 で終わるバイト列を、終わりの 0 を含めずに最大 `limit` バイトまで読む。
///
/// # 契約
/// - 拒む: 終わりまでに触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: 終わりの 0 を含めないバイト列。`limit` バイトまでに 0 が無ければ `None`
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 上限はどの値でも (読み出すだけ — 返す長さは上限以下だが Vec の長さを Flux は結べない)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Option<Vec<u8>>, GuestError>)]
pub(crate) fn read_c_string(process: ProcessId, env: &mut Env<'_>, addr: Va, limit: usize) -> Result<Option<Vec<u8>>, GuestError> {
    env.mem(process, |mem| mem.read_c_string(addr, limit))?.map_err(GuestError::Fault)
}

/// `addr` から 0 で終わる UTF-16 の文字列を、終わりの 0 を含めずに読む (W 版の関数の文字列の引数を読む唯一の口)。
///
/// # 契約
/// - 拒む: 終わりまでに触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: 終わりの 0 を含めない単位の並み (対になっていないサロゲートもそのまま)。`limit` 単位までに 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 上限はどの値でも (読み出すだけ — 返す長さは上限以下だが Vec の長さを Flux は結べない)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Option<Wide>, GuestError>)]
pub(crate) fn read_wide(process: ProcessId, env: &mut Env<'_>, addr: Va, limit: usize) -> Result<Option<Wide>, GuestError> {
    Ok(env.mem(process, |mem| mem.read_wide_string(addr, limit))?.map_err(GuestError::Fault)?.map(Wide::new))
}

/// `addr` から `len` バイトへ `access` で触れられるかを確かめる。内容は読まない。
///
/// # 契約
/// - 拒む: 範囲のどこかに触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: 範囲の全てへ `access` できる
/// - 変える: env
/// - 失敗: 変えうる env — 確かめるために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize, sake_cpu::exec::Access) -> Result<(), GuestError>)]
pub(crate) fn probe(process: ProcessId, env: &mut Env<'_>, addr: Va, len: usize, access: sake_cpu::exec::Access) -> Result<(), GuestError> {
    env.mem(process, |mem| mem.probe(addr, len, access))?.map_err(GuestError::Fault)
}

/// `pieces` の番地へ、それぞれのバイトを前から順に書く。
///
/// # 契約
/// - 拒む: どれかに触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: 全ての番地へ書いた
/// - 変える: env
/// - 失敗: 変えうる env — 前の部分を書いた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, &[(u32, &[u8])]) -> Result<(), GuestError>)]
pub(crate) fn write_pieces(process: ProcessId, env: &mut Env<'_>, pieces: &[(u32, &[u8])]) -> Result<(), GuestError> {
    pieces.iter().try_for_each(|(at, bytes)| write_bytes(process, env, Va::new(*at), bytes))
}

/// 一度借りたゲストのメモリで続けて読み書きする所 ([`batch`])。一バイトずつ読んでは書くような、
/// 呼ぶたびに借り直すと重い手順に使う。
pub(crate) struct Batch<'a, 'm> {
    /// 借りたメモリ。
    mem: &'a mut Memory<'m>,
}

impl Batch<'_, '_> {
    /// `addr` から `out` の長さだけ読む。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ、その fault
    /// - 後: `addr` からのバイトで `out` を埋めた
    /// - 変える: self.mem, out
    /// - 失敗: 変えうる self.mem, out — 理由を覚える
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, &mut [u8]) -> Result<(), MemFault>)]
    pub(crate) fn read(&mut self, addr: Va, out: &mut [u8]) -> Result<(), MemFault> {
        self.mem.read(addr, out)
    }

    /// `addr` へ `bytes` を書く。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ、その fault
    /// - 後: `addr` から `bytes` を書いた
    /// - 変える: self.mem
    /// - 失敗: 変えうる self.mem — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<(), MemFault>)]
    pub(crate) fn write(&mut self, addr: Va, bytes: &[u8]) -> Result<(), MemFault> {
        self.mem.write(addr, bytes)
    }

    /// `addr` の 32 ビットの値。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ、その fault
    /// - 後: `addr` からの 4 バイトを小さい端の順に読んだ値
    /// - 変える: self.mem
    /// - 失敗: 変えうる self.mem — 理由を覚える
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<u32, MemFault>)]
    pub(crate) fn read_u32(&mut self, addr: Va) -> Result<u32, MemFault> {
        self.mem.read_u32(addr)
    }

    /// `addr` へ 32 ビットの値 `value` を書く。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ、その fault
    /// - 後: `addr` からの 4 バイトに `value` を書いた
    /// - 変える: self.mem
    /// - 失敗: 変えうる self.mem — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, u32) -> Result<(), MemFault>)]
    pub(crate) fn write_u32(&mut self, addr: Va, value: u32) -> Result<(), MemFault> {
        self.mem.write_u32(addr, value)
    }
}

/// ゲストのメモリを一度借りて、`steps` で続けて読み書きする。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `steps` の結果
/// - 変える: env
/// - 失敗: 変えうる env — `steps` が書いた所は残る
pub(crate) fn batch<R>(process: ProcessId, env: &mut Env<'_>, mut steps: impl FnMut(&mut Batch<'_, '_>) -> R) -> Result<R, End> {
    env.mem(process, |mem| steps(&mut Batch { mem }))
}

/// `addr` へ `text` と終わりの 0 を書く。
///
/// # 契約
/// - 拒む: 触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: `addr` から `text` を書き、その次に 0 を書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, &[u8]) -> Result<(), GuestError>)]
pub(crate) fn write_c_string(process: ProcessId, env: &mut Env<'_>, addr: Va, text: &[u8]) -> Result<(), GuestError> {
    let end = addr.wrapping_add(u32::try_from(text.len()).map_err(|_| GuestError::End(crate::win::state("書く文字列の長さ")))?);
    env.mem(process, |mem| mem.write(addr, text).and_then(|()| mem.write(end, &[0])))?.map_err(GuestError::Fault)
}

/// 名前の引数: `addr` から 0 で終わる名前を、終わりの 0 を含めずに読む。`max` バイトより長い名前は
/// 測っていないので `too_long` (API の扱わない使い方) で止める。
///
/// # 契約
/// - 拒む: 終わりまでに触れられなければ `Fault`。`max` バイトより長ければ `too_long`、kome の失敗なら `End`
/// - 後: 名前のバイト (終わりの 0 を含めない、長さ `max` まで)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 上限はどの値でも (読み出すだけ — 返す長さは上限以下だが Vec の長さを Flux は結べない)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize, End) -> Result<Vec<u8>, GuestError>)]
pub(crate) fn read_name(process: ProcessId, env: &mut Env<'_>, addr: Va, max: usize, too_long: End) -> Result<Vec<u8>, GuestError> {
    read_c_string(process, env, addr, max.saturating_add(1))?.ok_or(GuestError::End(too_long))
}
