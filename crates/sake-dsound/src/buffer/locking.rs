//! バッファの中身を Lock し Unlock する。

use sake_dsound_core::clock;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Offset};
use crate::cases::DsoundCase;
use super::super::api::{DS_OK, DSERR_PRIOLEVELNEEDED, E_INVALIDARG, dwrite};
use super::super::{Kind, playback};
use sake_dsound_core::lock;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use super::super::Dsound;
use sake::win::api::unsupported;
use sake::win::{Reply, state};
use super::*;

/// 協調レベルごとの、一次バッファの SetFormat と Lock の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PrimaryAccess {
    /// SetFormat の答え (DS_OK なら形式を覚える)。
    pub(crate) set_format: u32,
    /// Lock の答え。
    pub(crate) lock: u32,
}

/// 協調レベル `level` (0 は据えていない) の装置の一次バッファの答え。
///
/// # 契約
/// - 拒む: 4 (DSSCL_WRITEPRIMARY) 以上は `None` (測っていない)
/// - 後: SetFormat は 0 と 1 (DSSCL_NORMAL) なら DSERR_PRIOLEVELNEEDED、2 と 3 なら DS_OK。Lock はどれも DSERR_PRIOLEVELNEEDED @kani(dsound_primary_access) @test(sake::guests dsprimary::the_default_host_matches_windows)
pub(crate) const fn primary_access(level: u32) -> Option<PrimaryAccess> {
    match level {
        0 | 1 => Some(PrimaryAccess { set_format: DSERR_PRIOLEVELNEEDED, lock: DSERR_PRIOLEVELNEEDED }),
        2 | 3 => Some(PrimaryAccess { set_format: DS_OK, lock: DSERR_PRIOLEVELNEEDED }),
        _ => None,
    }
}

/// 一次バッファを作った装置 `device` の協調レベル。
///
/// # 契約
/// - 拒む: 装置を既に手放していれば `End` (手放した後の一次バッファは測っていない)
/// - 後: 今の協調レベル (0 は据えていない) @test(sake::guests dsprimary::the_default_host_matches_windows)
pub(super) fn coop_level(ctx: &Ctx<'_, '_, Dsound>, api: &'static str, device: u32) -> Result<u32, End> {
    match ctx.dll().objects.get(&device).map(|object| &object.kind) {
        Some(Kind::Device(device)) => Ok(device.coop_level),
        Some(Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) | None => {
            Err(unsupported(api, DsoundCase::PrimaryOutlivesDevice))
        }
    }
}

/// 装置 `device` の一次バッファの Lock。`targets` は四つの出力先。
///
/// # 契約
/// - 拒む: NULL の出力先 (一次バッファでは測っていない)、[`primary_access`] の拒む協調レベル、書けない出力先なら `End`
/// - 後: 四つの出力を 0 にして、[`lock::mode`] の受けない旗は E_INVALIDARG、他は [`primary_access`] の答え @test(sake::guests dsoundrandom::the_default_host_matches_windows) @test(sake::guests dsprimary::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, [u32; 4], u32) -> Result<Reply, End>)]
pub(super) fn lock_primary(ctx: &mut Ctx<'_, '_, Dsound>, device: u32, targets: [u32; 4], flags: u32) -> Result<Reply, End> {
    if targets.contains(&0) {
        return Err(unsupported(API, DsoundCase::LockPrimaryBuffer));
    }
    let answer = match lock::mode(flags) {
        Some(_) => primary_access(coop_level(ctx, API, device)?).ok_or(unsupported(API, DsoundCase::LockPrimaryBuffer))?.lock,
        None => E_INVALIDARG,
    };
    for out in targets {
        dwrite(ctx, API, out, &[0; 4])?;
    }
    Ok(Reply::Return(answer))
}

/// Lock — 実機: 出力先と旗と範囲を確かめ、折り返すと二つに分ける (guest/dslock.golden、dsound.golden の lockw-b1=640・b2=1360)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクト、書けない出力先、[`primary_access`] の拒む協調レベルの一次バッファ、一次バッファへの NULL の出力先なら `End`
/// - 後: 一次バッファは範囲を見ずに四つの出力を 0 にして [`primary_access`] の答え @test(sake::guests dsprimary::the_default_host_matches_windows)。二次バッファは [`lock::outs`] の出力先に 0 を書き、出力先の組・旗・範囲の誤りと錠の重なりは E_INVALIDARG ([`refuse_lock`])。DSBLOCK_FROMWRITECURSOR は書き込み位置から、DSBLOCK_ENTIREBUFFER は全体の長さ。他は、折り返すときは二つの部分の番地と長さを書いて DS_OK。二つめの出力先が NULL なら一つめの部分だけを書く @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dslock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Offset, DataLength, Va, Va, Va, Va, Flags)) -> Result<Reply, End>)]
pub(crate) fn lock_buffer(ctx: &mut Ctx<'_, '_, Dsound>, (this, offset, bytes, p1, b1, p2, b2, flags): (ComObject, Offset, DataLength, Va, Va, Va, Va, Flags)) -> Result<Reply, End> {
    let now = ctx.now();
    let locked = buffer(ctx, API, this.0)?;
    let (size, primary, memory, cursor) = (locked.bytes.get(), locked.primary, locked.memory, locked.write_position(now));
    let targets = [p1, b1, p2, b2].map(Va::get);
    if let Some(device) = primary {
        return lock_primary(ctx, device, targets, flags.0);
    }
    let outs = lock::outs(targets.map(|out| out != 0));
    for (out, zeroed) in targets.into_iter().zip(outs.zeroed) {
        if zeroed {
            dwrite(ctx, API, out, &[0; 4])?;
        }
    }
    let Some(mode) = lock::mode(flags.0).filter(|_| outs.complete) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let start = if mode.from_cursor { cursor } else { offset.0 };
    let length = if mode.entire { size } else { bytes.0 };
    let Some((first_len, second_len)) = lock::split(size, lock::Held { at: start, len: length }) else { return refuse_lock(ctx, mode) };
    let (base, _len) = memory.ok_or(state("二次バッファのデータが無い"))?;
    // 複製元・複製先のどちらで書き換えても、既に消費した音は変えない。
    let pending: Vec<_> = ctx.dll().objects.iter().filter_map(|(&addr, object)| {
        let Kind::Buffer(other) = &object.kind else { return None };
        (other.memory == memory && other.output.is_some()).then_some(addr)
    }).collect();
    for addr in pending {
        playback::advance(ctx, addr)?;
    }
    // 折り返した二つは別々の錠: 二つめが重なって断られても、一つめは錠されたまま残る。
    for range in [lock::Held { at: start, len: first_len }, lock::Held { at: 0, len: second_len }] {
        if range.len == 0 {
            continue;
        }
        let others = held_elsewhere(ctx, memory, this.0);
        if !buffer_mut(ctx, API, this.0)?.hold(&others, range) {
            return refuse_lock(ctx, mode);
        }
    }
    if mode.from_cursor {
        ctx.dll_mut().cursor_locked = true;
    }
    let second = if second_len == 0 { 0 } else { base };
    for (out, value) in targets.into_iter().zip([clock::Memory(base).address(start), first_len, second, second_len]) {
        if out != 0 {
            dwrite(ctx, API, out, &value.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(DS_OK))
}

/// `memory` を分け合う他のバッファ (複製元と複製先) が錠している範囲。
#[flux_rs::spec(fn(&Ctx<Dsound>, Option<(u32, u32)>, u32) -> Vec<lock::Held>)]
pub(super) fn held_elsewhere(ctx: &Ctx<'_, '_, Dsound>, memory: Option<(u32, u32)>, this: u32) -> Vec<lock::Held> {
    let mut others = Vec::new();
    for (&addr, object) in &ctx.dll().objects {
        if addr != this {
            others.extend_from_slice(object.kind.held_on(memory));
        }
    }
    others
}

/// 断る錠の答え。書き込み位置からの錠は、まだ一度も成功していなければ最後のエラーも変える。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, lock::Mode) -> Result<Reply, End>)]
pub(super) fn refuse_lock(ctx: &mut Ctx<'_, '_, Dsound>, mode: lock::Mode) -> Result<Reply, End> {
    if mode.from_cursor && !ctx.dll().cursor_locked {
        return ctx.fail(WinError::SXS_KEY_NOT_FOUND, E_INVALIDARG);
    }
    Ok(Reply::Return(E_INVALIDARG))
}

/// Unlock — 指した先頭の錠を外す。長さは見ない。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトと、[`lock::release`] の測っていない組なら `End`
/// - 後: 一次バッファは DS_OK。二次バッファは [`lock::release`] の答え @test(sake::guests dsoundrandom::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn unlock(ctx: &mut Ctx<'_, '_, Dsound>, (this, p1, _b1, p2, _b2): (ComObject, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    let unlocked = buffer(ctx, API, this.0)?;
    if unlocked.primary.is_some() {
        return Ok(Reply::Return(DS_OK));
    }
    let (base, _len) = unlocked.memory.ok_or(state("二次バッファのデータが無い"))?;
    let [first, second] = [p1, p2].map(|at| (at.get() != 0).then_some(clock::Memory(base).offset(at.get())));
    match buffer_mut(ctx, API, this.0)?.release(first, second) {
        lock::Release::Done => Ok(Reply::Return(DS_OK)),
        lock::Release::Refused => Ok(Reply::Return(E_INVALIDARG)),
        lock::Release::Unmeasured => Err(unsupported(API, DsoundCase::UnmeasuredUnlock)),
    }
}
