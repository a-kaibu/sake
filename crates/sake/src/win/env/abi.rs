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

use sake_kernel32_core::memory::regions::At as Displaced;
use zerocopy::{FromBytes, IntoBytes};
use crate::win::cases::Case;
use sake_cpu::exec::MemFault;

use crate::win::api::{At, unsupported};
use kome::ProcessId;

use super::Env;
use crate::win::{Reply, access_violation};
use crate::end::End;
use crate::guest::Va;
use crate::host::Payload;
use crate::mem::Memory;
use crate::text::Wide;
use crate::win::word::Word;

/// ゲストのメモリを読み書きできなかった。
#[derive(Debug)]
pub enum GuestError {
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
pub trait Guest<T> {
    /// 触れられなければ、呼び出したスレッドのアクセス違反の例外の答え (`Err` の返事)。
    fn or_raise(self, at: At) -> Result<Result<T, Reply>, End>;
    /// 触れられなければ `None`。
    fn or_none(self) -> Result<Option<T>, End>;
    /// 触れられなければ、触れられなかった番地と触れ方。
    fn or_fault(self) -> Result<Result<T, MemFault>, End>;
    /// 触れられなければ、`api` の扱わない使い方 `case` として止める。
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
pub trait Layout: Sized {
    /// 値のバイトを `fill` で埋めて読む。
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<Self, GuestError>;
}

// ゲストは小さい端。ホストの値のバイトをそのまま読み書きするので、大きい端のホストでは作らない。
const _: () = assert!(cfg!(target_endian = "little"));

/// バイト列との対応を zerocopy が型から決める値。
pub(crate) trait Plain: FromBytes + IntoBytes {}

macro_rules! plain {
    ($($t:ty),*) => { $(impl Plain for $t {})* };
}
plain!(u8, u16, u32, u64, i8, i16, i32, i64, f32, f64);
impl<T: Plain, const N: usize> Plain for [T; N] where [T; N]: FromBytes + IntoBytes {}

/// 整数・浮動小数とその配列は、zerocopy がバイト列との対応を型から決める。
impl<T: Plain> Layout for T {
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<T, GuestError> {
        let mut value = T::new_zeroed();
        fill(value.as_mut_bytes())?;
        Ok(value)
    }
}

impl Layout for crate::win::geom::Rect<i32> {
    fn read_with<F: FnOnce(&mut [u8]) -> Result<(), GuestError>>(fill: F) -> Result<Self, GuestError> {
        let mut bytes = [0u8; 16];
        fill(&mut bytes)?;
        Ok(Self::from_bytes(bytes))
    }
}

/// `addr` にある `T` を読む。
pub fn read_value<T: Layout>(process: ProcessId, env: &mut Env<'_>, addr: Va) -> Result<T, GuestError> {
    T::read_with(|bytes| read_into(process, env, addr, bytes))
}

/// `addr` から `out` の長さだけ読む。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, &mut [u8]) -> Result<(), GuestError>)]
pub fn read_into(process: ProcessId, env: &mut Env<'_>, addr: Va, out: &mut [u8]) -> Result<(), GuestError> {
    env.mem(process, |mem| mem.read(addr, out))?.map_err(GuestError::Fault)
}

/// 置き場を取る前に、読めることを確かめる長さ。長さはゲストが決めるので、確かめずに取ると、読めない長さの分だけホストのメモリを使う。
const UNCHECKED: usize = 1 << 16;

/// `addr` から `len` バイトを読む。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Vec<u8>, GuestError>)]
pub fn read_vec(process: ProcessId, env: &mut Env<'_>, addr: Va, len: usize) -> Result<Vec<u8>, GuestError> {
    if len > UNCHECKED {
        probe(process, env, addr, len, sake_cpu::exec::Access::Read)?;
    }
    let mut bytes = vec![0u8; len];
    read_into(process, env, addr, &mut bytes)?;
    Ok(bytes)
}

/// [`read_vec`] と同じく読み、ホストへ渡す内容にする (確保は一度)。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Payload, GuestError>)]
pub fn read_payload(process: ProcessId, env: &mut Env<'_>, addr: Va, len: usize) -> Result<Payload, GuestError> {
    if len > UNCHECKED {
        probe(process, env, addr, len, sake_cpu::exec::Access::Read)?;
    }
    Payload::filled(len, |bytes| read_into(process, env, addr, bytes))
}

/// `addr` へ `bytes` を書く。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, &[u8]) -> Result<(), GuestError>)]
pub fn write_bytes(process: ProcessId, env: &mut Env<'_>, addr: Va, bytes: &[u8]) -> Result<(), GuestError> {
    env.mem(process, |mem| mem.write(addr, bytes))?.map_err(GuestError::Fault)
}


/// `addr` へ 32 ビットの値 `value` を小さい端の順に書く。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, u32) -> Result<(), GuestError>)]
pub fn write_u32(process: ProcessId, env: &mut Env<'_>, addr: Va, value: u32) -> Result<(), GuestError> {
    write_bytes(process, env, addr, &value.to_le_bytes())
}

/// `addr` の 32 ビットの値を `change` で書き換え、前の値を返す。CPU の読んで書く一つの命令と同じく、
/// 触れられなければ書く触れ方の失敗。
///
/// # 契約
/// - 拒む: 書けなければ書く触れ方の `Fault`、kome の失敗なら `End`
/// - 後: `addr` へ `change(前の値)` を書き、前の値を返す @test(sake::guests intercmp::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 触れるために `Env::mem` で書き換えられる形で借りる。ゲストのメモリは変えない
/// - 順序: 書けることを確かめてから読む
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
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Option<Vec<u8>>, GuestError>)]
pub fn read_c_string(process: ProcessId, env: &mut Env<'_>, addr: Va, limit: usize) -> Result<Option<Vec<u8>>, GuestError> {
    env.mem(process, |mem| mem.read_c_string(addr, limit))?.map_err(GuestError::Fault)
}

/// [`read_c_string`] を短い名前なら確保しない置き場へ読む。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Option<sake_winapi::guest::Short<u8>>, GuestError>)]
pub fn read_short_c_string(process: ProcessId, env: &mut Env<'_>, addr: Va, limit: usize) -> Result<Option<sake_winapi::guest::Short<u8>>, GuestError> {
    env.mem(process, |mem| mem.read_c_string_into(addr, limit))?.map_err(GuestError::Fault)
}

/// `addr` から 0 で終わる UTF-16 の文字列を、終わりの 0 を含めずに読む (W 版の関数の文字列の引数を読む唯一の口)。
///
/// # 契約
/// - 拒む: 終わりまでに触れられなければ `Fault`、kome の失敗なら `End`
/// - 後: 終わりの 0 を含めない単位の並み (対になっていないサロゲートもそのまま)。`limit` 単位までに 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize) -> Result<Option<Wide>, GuestError>)]
pub fn read_wide(process: ProcessId, env: &mut Env<'_>, addr: Va, limit: usize) -> Result<Option<Wide>, GuestError> {
    Ok(env.mem(process, |mem| mem.read_wide_string(addr, limit))?.map_err(GuestError::Fault)?.map(Wide::new))
}

/// `addr` から `len` バイトへ `access` で触れられるかを確かめる。内容は読まない。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize, sake_cpu::exec::Access) -> Result<(), GuestError>)]
pub fn probe(process: ProcessId, env: &mut Env<'_>, addr: Va, len: usize, access: sake_cpu::exec::Access) -> Result<(), GuestError> {
    env.mem(process, |mem| mem.probe(addr, len, access))?.map_err(GuestError::Fault)
}

/// `pieces` の番地へ、それぞれのバイトを前から順に書く。
#[flux_rs::spec(fn(ProcessId, &mut Env, &[(u32, &[u8])]) -> Result<(), GuestError>)]
pub(crate) fn write_pieces(process: ProcessId, env: &mut Env<'_>, pieces: &[(u32, &[u8])]) -> Result<(), GuestError> {
    pieces.iter().try_for_each(|(at, bytes)| write_bytes(process, env, Va::new(*at), bytes))
}

/// 一度借りたゲストのメモリで続けて読み書きする所 ([`batch`])。一バイトずつ読んでは書くような、
/// 呼ぶたびに借り直すと重い手順に使う。
pub struct Batch<'a, 'm> {
    /// 借りたメモリ。
    mem: &'a mut Memory<'m>,
}

impl Batch<'_, '_> {
    /// `addr` から `out` の長さだけ読む。
    #[flux_rs::spec(fn(&mut Self, Va, &mut [u8]) -> Result<(), MemFault>)]
    pub fn read(&mut self, addr: Va, out: &mut [u8]) -> Result<(), MemFault> {
        self.mem.read(addr, out)
    }

    /// `addr` へ `bytes` を書く。
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<(), MemFault>)]
    pub fn write(&mut self, addr: Va, bytes: &[u8]) -> Result<(), MemFault> {
        self.mem.write(addr, bytes)
    }

    /// `addr` の 32 ビットの値。
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<u32, MemFault>)]
    pub fn read_u32(&mut self, addr: Va) -> Result<u32, MemFault> {
        self.mem.read_u32(addr)
    }

    /// `addr` へ 32 ビットの値 `value` を書く。
    #[flux_rs::spec(fn(&mut Self, Va, u32) -> Result<(), MemFault>)]
    pub fn write_u32(&mut self, addr: Va, value: u32) -> Result<(), MemFault> {
        self.mem.write_u32(addr, value)
    }

    /// `at` の、番地の幅 `word` の語を読む。
    ///
    /// # 契約
    /// - 拒む: 触れられなければその `MemFault`
    /// - 後: 0 を上に広げた値 @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 理由を覚える
    #[flux_rs::spec(fn(&mut Self, Word, Va) -> Result<u64, MemFault>)]
    pub fn read_word(&mut self, word: Word, at: Va) -> Result<u64, MemFault> {
        match word {
            Word::Narrow => self.read_u32(at).map(u64::from),
            Word::Wide => {
                let mut bytes = [0; 8];
                self.read(at, &mut bytes)?;
                Ok(u64::from_le_bytes(bytes))
            }
        }
    }

    /// `at` に、番地の幅 `word` で番地か 0 から始まる数 `value` を書く。
    ///
    /// # 契約
    /// - 拒む: 触れられなければその `MemFault`
    /// - 後: 語は `value` (広い語の上は 0) @test(sake::guests x64locks::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 一部を書いた後で触れられない所に当たる
    #[flux_rs::spec(fn(&mut Self, Word, Va, u32) -> Result<(), MemFault>)]
    pub fn write_word(&mut self, word: Word, at: Va, value: u32) -> Result<(), MemFault> {
        match word {
            Word::Narrow => self.write_u32(at, value),
            Word::Wide => self.write(at, &u64::from(value).to_le_bytes()),
        }
    }
}

/// ゲストのメモリを一度借りて、`steps` で続けて読み書きする。
pub fn batch<R>(process: ProcessId, env: &mut Env<'_>, mut steps: impl FnMut(&mut Batch<'_, '_>) -> R) -> Result<R, End> {
    env.mem(process, |mem| steps(&mut Batch { mem }))
}

/// `addr` へ `text` と終わりの 0 を書く。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, &[u8]) -> Result<(), GuestError>)]
pub fn write_c_string(process: ProcessId, env: &mut Env<'_>, addr: Va, text: &[u8]) -> Result<(), GuestError> {
    let end = Displaced { base: addr.get(), offset: u32::try_from(text.len()).map_err(|_| GuestError::End(crate::win::state("書く文字列の長さ")))? }.address();
    env.mem(process, |mem| mem.write(addr, text).and_then(|()| mem.write(Va::new(end), &[0])))?.map_err(GuestError::Fault)
}

/// 名前の引数: `addr` から 0 で終わる名前を、終わりの 0 を含めずに読む。`max` バイトより長い名前は
/// 測っていないので `too_long` (API の扱わない使い方) で止める。
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, usize, End) -> Result<Vec<u8>, GuestError>)]
pub fn read_name(process: ProcessId, env: &mut Env<'_>, addr: Va, max: usize, too_long: End) -> Result<Vec<u8>, GuestError> {
    read_c_string(process, env, addr, max.saturating_add(1))?.ok_or(GuestError::End(too_long))
}
