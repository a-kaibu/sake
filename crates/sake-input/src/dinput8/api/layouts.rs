//! SetDataFormat: データの形式を読んで受ける。

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use sake_dinput_core::device::{DI_OK, DIERR_ACQUIRED, DIERR_INVALIDPARAM};
use sake_input_core::dinput::described::{Described, describe};
use sake_input_core::dinput::keyboard::{FORMAT_SIZE, Header, header};
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::custom::{self, Part};
use sake_dinput_core::object::Gear;
use super::*;

/// IDirectInputDevice8::SetDataFormat — 状態の形を据える。
///
/// # 契約
/// - 拒む: 装置でないポインタと、[`shaped()`] の測っていない形式なら `End`。形式を読めなければ access violation
/// - 後: NULL は E_POINTER、形の誤りは DIERR_INVALIDPARAM ([`header`])、取得していれば DIERR_ACQUIRED、決まった形式は据えて DI_OK、他は [`shaped()`] の答え。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 形式を読むために借りる。装置は変えない
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn set_data_format(ctx: &mut Ctx<'_, '_, Dinput8>, (this, format): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetDataFormat";
    device(ctx, API, this.0)?;
    if format.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    // 大きさを先に確かめる: 古い大きさの構造体の後ろは読まない。
    match ctx.read_or_raise::<u32>(format)? {
        Ok(FORMAT_SIZE) => {}
        Ok(_) => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Err(reply) => return Ok(reply),
    }
    let words = match ctx.read_or_raise::<[u32; 6]>(format)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if header(words) == Header::Invalid {
        return Ok(Reply::Return(DIERR_INVALIDPARAM));
    }
    let gear = gear(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    if acquired(ctx, API, this.0, front)? {
        return Ok(Reply::Return(DIERR_ACQUIRED));
    }
    let layout = match shaped(ctx, this.0, words, gear)? {
        Ok(layout) => layout,
        Err(reply) => return Ok(reply),
    };
    let result = device(ctx, API, this.0)?.set_format(front, layout);
    if result == DI_OK {
        forget_app_data(ctx, API, this.0)?;
    }
    Ok(Reply::Return(result))
}

/// 装置の応用の値を忘れる。
pub(super) fn forget_app_data(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<(), End> {
    let body = identity(ctx, api, this)?;
    ctx.dll_mut().app.forget(body);
    Ok(())
}

/// 装置の形式と、その形式の中の位置で据えた応用の値を忘れる。
pub(super) fn forget_format(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<(), End> {
    device(ctx, api, this)?.forget_format();
    forget_app_data(ctx, api, this)
}

/// 頭 `words` の形式を装置 `gear` に据える形 ([`describe`])。据えられなければ、その答え。
///
/// # 契約
/// - 拒む: 測っていない形式なら `End`。オブジェクトを読めなければ access violation
/// - 後: 頭の受けない旗と割り当てられない形式は DIERR_INVALIDPARAM、数があって表が NULL なら E_POINTER、状態が大きすぎれば ERROR_ARITHMETIC_OVERFLOW の HRESULT。割り当てられないか大きすぎれば前の形式を忘れる @test(sake::guests dinputformat::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 形式を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32, [u32; 6], Gear) -> Result<Result<Layout, Reply>, End>)]
fn shaped(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32, words: [u32; 6], gear: Gear) -> Result<Result<Layout, Reply>, End> {
    const API: &str = "IDirectInputDevice8::SetDataFormat";
    let kind = match gear {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    };
    let read = |at| match object_part(ctx, at) {
        Ok(Ok(part)) => Ok(part),
        Ok(Err(reply)) => Err(Ok(reply)),
        Err(end) => Err(Err(end)),
    };
    let described = match describe(words, kind, read) {
        Ok(described) => described,
        Err(Ok(reply)) => return Ok(Err(reply)),
        Err(Err(end)) => return Err(end),
    };
    let (result, forgets) = match described {
        Described::Standard(layout) => return Ok(Ok(layout)),
        Described::Assigned(custom) => {
            let number = u32::try_from(ctx.dll_mut().intern(*custom)).map_err(|_| state("DirectInput のデータの形式の数が 32 ビットを超えた"))?;
            return Ok(Ok(Layout::Custom { number, size: custom.size() }));
        }
        Described::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherDataFormat)),
        Described::Refused => (DIERR_INVALIDPARAM, false),
        Described::NullTable => (E_POINTER, false),
        Described::Unassignable => (DIERR_INVALIDPARAM, true),
        Described::Overflow => (ARITHMETIC_OVERFLOW, true),
    };
    if forgets {
        forget_format(ctx, API, this)?;
    }
    Ok(Err(Reply::Return(result)))
}

/// `at` の DIOBJECTDATAFORMAT。
///
/// # 契約
/// - 拒む: 読めなければ access violation
/// - 後: 構造体の中身 (GUID は NULL なら `None`) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32) -> Result<Result<Part, Reply>, End>)]
pub(super) fn object_part(ctx: &mut Ctx<'_, '_, Dinput8>, at: u32) -> Result<Result<Part, Reply>, End> {
    let [guid_at, offset, kind, flags] = match ctx.read_or_raise::<[u32; 4]>(Va::new(at))? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    let part = Part { guid: None, offset, kind, flags };
    if guid_at == 0 {
        return Ok(Ok(part));
    }
    Ok(ctx.read_or_raise::<[u8; 16]>(Va::new(guid_at))?.map(|guid| Part { guid: Some(guid), ..part }))
}
