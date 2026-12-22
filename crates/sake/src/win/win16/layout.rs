//! 16 ビットの構造体を、ゲストのメモリから読んで 32 ビットの形にし、32 ビットの形を 16 ビットの形で書く。

use sake_win16::layout::{self, Field, Misfit, Process};
use sake_win16::names::Names;

use super::outside;
use crate::end::End;
use crate::guest::Va;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

impl Names for Windows {
    /// [`Handles`](sake_win16::names::Handles) の番号。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きたか、32 ビットのプロセスなら `None`
    /// - 後: [`Handles`](sake_win16::names::Handles) の番号 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    /// - 変える: self
    /// - 失敗: 変えうる self — 番号が尽きたときは表のまま
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u16>)]
    fn narrow(&mut self, value: u32) -> Option<u16> {
        self.win16.system.as_mut()?.handles.narrow(value)
    }

    /// [`Handles`](sake_win16::names::Handles) のハンドル。
    ///
    /// # 契約
    /// - 後: [`Handles`](sake_win16::names::Handles) のハンドル @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&Self, u16) -> u32)]
    fn wide(&self, value: u16) -> u32 {
        self.win16.system.as_ref().map_or(u32::from(value), |system| system.handles.wide(value))
    }
}

impl Process for Windows {
    /// 最初のタスクの自動データのセレクターと、資源を置いたイメージの基底。
    ///
    /// # 契約
    /// - 後: 最初のタスクの自動データのセレクターと、資源を置いたイメージの基底 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&Self) -> (u16, u32))]
    fn instance(&self) -> (u16, u32) {
        (self.win16.system.as_ref().map_or(0, |system| system.instance), self.core.image_base)
    }

    /// 番号はそのまま、名前は番地。
    ///
    /// # 契約
    /// - 拒む: far ポインターが指す所が無ければ `None`
    /// - 後: 番号はそのまま、名前は番地 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    fn name(&self, far: u32) -> Option<u32> {
        if far >> 16 == 0 { Some(far) } else { self.linear(far).map(Va::get) }
    }
}

/// 変換できない訳を、止まる理由にする。
///
/// # 契約
/// - 後: 番号が尽きたなら資源の限り、長さは内部の障害、指す所が無いのは扱わない使い方 @test(sake::win16 what_is_not_listed_is_named)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(Misfit) -> End)]
pub(super) fn refused(misfit: Misfit) -> End {
    match misfit {
        Misfit::Numbers => End::Limit(kome::Resource::HostMemory),
        Misfit::Length => state("16 ビットの構造体の長さ"),
        Misfit::Pointer => outside(),
    }
}

/// 番地 `at` の `len` バイト。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: `at` からの `len` バイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, Va, usize) -> Result<Vec<u8>, End>)]
pub(super) fn bytes16(win: &Windows, env: &mut Env<'_>, at: Va, len: usize) -> Result<Vec<u8>, End> {
    let mut bytes = vec![0; len];
    abi::read_into(win.core.process, env, at, &mut bytes).or_fault()?.map_err(|_| outside())?;
    Ok(bytes)
}

/// 番地 `at` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: `at` から `bytes` が並ぶ @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, Va, &[u8]) -> Result<(), End>)]
pub(super) fn put16(win: &Windows, env: &mut Env<'_>, at: Va, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(win.core.process, env, at, bytes).or_fault()?.map_err(|_| outside())
}

/// far ポインター `far` の構造体を読み、32 ビットの形にする。
///
/// # 契約
/// - 拒む: 指す所が無いか読めなければ `End`
/// - 後: 構造体の 32 ビットの形 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, u32, &[Field]) -> Result<Vec<u8>, End>)]
pub(super) fn widened_at(win: &Windows, env: &mut Env<'_>, far: u32, fields: &[Field]) -> Result<Vec<u8>, End> {
    let bytes = bytes16(win, env, Va::new(win.far(far)?), layout::thin_len(fields))?;
    layout::widen(win, fields, &bytes).map_err(refused)
}

/// 32 ビットの形 `wide` を、far ポインター `far` へ 16 ビットの形で書く。
///
/// # 契約
/// - 拒む: 指す所が無いか書けなければ `End`
/// - 後: `far` に 16 ビットの形が並ぶ (`far` が 0 なら何もしない) @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 番号を付けた後か、書く途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, u32, &[Field], &[u8]) -> Result<(), End>)]
pub(super) fn narrowed_to(win: &mut Windows, env: &mut Env<'_>, far: u32, fields: &[Field], wide: &[u8]) -> Result<(), End> {
    if far == 0 {
        return Ok(());
    }
    let bytes = layout::narrow(win, fields, wide).map_err(refused)?;
    put16(win, env, Va::new(win.far(far)?), &bytes)
}
