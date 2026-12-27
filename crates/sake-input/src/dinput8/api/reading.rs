//! 装置の状態と能力を読む。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength};
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use super::super::device::{DI_OK, DIERR_INVALIDPARAM};
use sake_user32::Travel;
use sake_input_core::dinput::layout::{Layout, Moves, Place};
use sake_input_core::dinput::custom::{self, Value};
use sake_input_core::dinput::{caps, mouse};
use sake_num::{Absent, OrAbsent};
use super::super::object::{Edition, Gear};
use super::super::needs;
use super::*;

/// IDirectInputDevice8::GetDeviceState — 今の状態を読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。書けない番地なら access violation
/// - 後: [`Device::readable`] の失敗の値なら何も書かない。読めれば、取得してから届いたキーの出来事だけの状態か、前に読んでからのマウスの動きと押しているボタンを書いて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_device_state(ctx: &mut Ctx<'_, '_, Dinput8>, (this, size, data): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetDeviceState";
    let gear = gear(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    let (layout, since) = match device(ctx, API, this.0)?.readable(front, size.0) {
        Ok(read) => read,
        Err(result) => return Ok(Reply::Return(result)),
    };
    let written = match (gear, layout) {
        (_, Layout::Custom { number, .. }) => {
            let custom = ctx.dll().formats.get(host_len(number)).copied().ok_or(state("DirectInput のデータの形式の表に番号が無い"))?;
            let state = custom_state(ctx, this.0, gear, &custom, since)?;
            ctx.write_or_raise(data, state.as_slice())?
        }
        (Gear::Keyboard, _) => {
            let state = needs::keys_since(ctx, since);
            ctx.write_or_raise(data, &state)?
        }
        (Gear::Mouse(_), Layout::Keyboard | Layout::Nothing) => return Err(unsupported(API, Dinput8Case::OtherDataFormat)),
        (Gear::Mouse(_), Layout::Mouse) => {
            let Travel { x, y, wheel } = axes(ctx, API, this.0)?;
            let axes = Moves { x, y, wheel };
            let state = mouse::state(axes, needs::buttons(ctx));
            ctx.write_or_raise(data, &state)?
        }
        (Gear::Mouse(_), Layout::Axis(axis, place)) => {
            let Travel { x, y, wheel } = axes(ctx, API, this.0)?;
            let axes = Moves { x, y, wheel };
            let moved = axis.of(axes);
            match place {
                Place::Whole => ctx.write_or_raise(data, &moved.to_le_bytes())?,
                Place::Late => ctx.write_or_raise(data, &mouse::late(moved))?,
            }
        }
    };
    Ok(match written {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}

/// IDirectInputDevice8::Poll — キーボードとマウスは読むものが無いので、取得の状態だけを答える。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::poll`] の答え @test(sake::guests dinputcaps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn poll(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Poll";
    let edition = edition(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    Ok(Reply::Return(device(ctx, API, this.0)?.poll(front, edition)))
}

/// 装置の種類 (データの形式の側の呼び名)。
pub(crate) const fn gear_kind(gear: Gear) -> custom::Kind {
    match gear {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    }
}

/// 呼び出し側の構造体 `at` の dwSize。
///
/// # 契約
/// - 拒む: 読めない番地なら access violation
/// - 後: NULL は E_POINTER の答え、他は `at` の語 @test(sake::guests dinputcaps::the_default_host_matches_windows) @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va) -> Result<Result<u32, Reply>, End>)]
pub(crate) fn asked_size(ctx: &mut Ctx<'_, '_, Dinput8>, at: Va) -> Result<Result<u32, Reply>, End> {
    if at.get() == 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    ctx.read_or_raise(at)
}

/// IDirectInputDevice8::GetCapabilities — DIDEVCAPS を書く。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。読み書きできない番地なら access violation
/// - 後: NULL は E_POINTER、知らない dwSize は E_INVALIDARG で何も書かず、他は [`caps::words`] を dwSize の後に書いて DI_OK @test(sake::guests dinputcaps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_capabilities(ctx: &mut Ctx<'_, '_, Dinput8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetCapabilities";
    let classic = edition(ctx, API, this.0)? == Edition::Classic;
    let kind = gear_kind(gear(ctx, API, this.0)?);
    let size = match asked_size(ctx, out)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    let Some(words) = caps::words(kind, classic, size) else {
        return Ok(Reply::Return(DIERR_INVALIDPARAM));
    };
    let mut at = out;
    for word in words.iter().take(caps::count(size)) {
        at = at.wrapping_add(4);
        if let Err(reply) = ctx.write_or_raise(at, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(DI_OK))
}

/// 自作の形式 `custom` の今の状態。
///
/// # 契約
/// - 拒む: マウスの装置でマウスでないポインタなら `End`
/// - 後: キーボードは取得してからのキーの状態、マウスは相対なら前に読んでからの動き、絶対なら取得していた間の動きの合計と
///   押しているボタンを [`custom::Custom::write`] で並べたもの @test(sake::guests dinputformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32, Gear, &custom::Custom, u64) -> Result<Vec<u8>, End>)]
pub(super) fn custom_state(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32, gear: Gear, custom: &custom::Custom, since: u64) -> Result<Vec<u8>, End> {
    let mut state = vec![0; host_len(custom.size())];
    match gear {
        Gear::Keyboard => {
            let keys = needs::keys_since(ctx, since);
            custom.write(&mut state, |number| Value::Button(keys.get(number).copied().absent_default(Absent::PastEnd)));
        }
        Gear::Mouse(_) => {
            let absolute = device(ctx, "IDirectInputDevice8::GetDeviceState", this)?.absolute().absent(Absent::Unset, custom.is_absolute());
            let (moved, total) = read_mouse(ctx, this)?;
            let [x, y, wheel] = moves(if absolute { total } else { moved });
            let [left, right, middle] = needs::buttons(ctx);
            let objects = [Value::Axis(x), Value::Axis(y), Value::Axis(wheel), Value::Button(left), Value::Button(right), Value::Button(middle)];
            custom.write(&mut state, |number| objects.get(number).copied().absent(Absent::PastEnd, Value::Button(0)));
        }
    }
    Ok(state)
}

/// 右・下・前の回転の順の動き。
///
/// # 契約
/// - 後: 合計の三つの軸 @test(sake::guests dinput5::the_default_host_matches_windows)
pub(super) const fn moves(travel: Travel) -> [i32; 3] {
    [travel.x, travel.y, travel.wheel]
}
