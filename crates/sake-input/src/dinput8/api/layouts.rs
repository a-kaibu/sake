//! SetDataFormat: データの形式を読んで受ける。

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use super::super::device::{DI_OK, DIERR_ACQUIRED, DIERR_INVALIDPARAM};
use sake_input_core::dinput::guids::KEY;
use sake_input_core::dinput::keyboard::{FORMAT_SIZE, Header, OBJECT_SIZE, header, is_key};
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::custom::{self, Assignment, Part};
use sake_input_core::dinput::{keyboard, mouse};
use super::super::object::Gear;
use super::*;

/// IDirectInputDevice8::SetDataFormat — 状態の形を据える。
///
/// # 契約
/// - 拒む: 装置でないポインタと、[`custom()`] の測っていない形式なら `End`。形式を読めなければ access violation
/// - 後: NULL は E_POINTER、形の誤りは DIERR_INVALIDPARAM ([`header`])、取得していれば DIERR_ACQUIRED、決まった形式は据えて DI_OK、他は [`custom()`] の答え。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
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
    let layout = match standard(ctx, words, gear)? {
        Ok(Some(layout)) => layout,
        Ok(None) => match custom(ctx, this.0, words, gear)? {
            Ok(layout) => layout,
            Err(reply) => return Ok(reply),
        },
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

/// 頭 `words` の形式が、装置 `gear` の決まった形式 (`c_dfDIKeyboard`・`c_dfDIMouse`) そのものなら、その形。
///
/// # 契約
/// - 拒む: オブジェクトを読めなければ access violation
/// - 後: 頭と全てのオブジェクトが決まった形式と同じなら `Some` @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 形式を読むために借りる。装置は変えない
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, [u32; 6], Gear) -> Result<Result<Option<Layout>, Reply>, End>)]
pub(super) fn standard(ctx: &mut Ctx<'_, '_, Dinput8>, words: [u32; 6], gear: Gear) -> Result<Result<Option<Layout>, Reply>, End> {
    let (objects, count, layout) = match (header(words), gear) {
        (Header::Keyboard(objects), Gear::Keyboard) => (objects, keyboard::STATE_LEN, Layout::Keyboard),
        (Header::Unmeasured, Gear::Mouse(_)) if mouse::is_mouse(words) => {
            let [_, _, _, _, count, objects] = words;
            (objects, count, Layout::Mouse)
        }
        (Header::Keyboard(_) | Header::Invalid | Header::Unmeasured, _) => return Ok(Ok(None)),
    };
    for index in 0..count {
        let part = match object_part(ctx, objects.wrapping_add(index.wrapping_mul(OBJECT_SIZE)))? {
            Ok(part) => part,
            Err(reply) => return Ok(Err(reply)),
        };
        let words = [part.offset, part.kind, part.flags];
        let known = match gear {
            Gear::Keyboard => part.guid == Some(KEY) && u8::try_from(index).is_ok_and(|index| is_key(index, words)),
            Gear::Mouse(_) => mouse::is_part(index, part.guid, words),
        };
        if !known {
            return Ok(Ok(None));
        }
    }
    Ok(Ok(Some(layout)))
}

/// 自作の形式の形 ([`Assignment`])。割り当てられなければ装置の前の形式も忘れて、その答え。
///
/// # 契約
/// - 拒む: DIOBJECTDATAFORMAT の大きさが 16 でないか、状態の大きさが 0x10000 より大きく 0x7FFFFFFC より小さいもの (測っていない) なら `End`。オブジェクトを読めなければ access violation
/// - 後: 頭の受けない旗は DIERR_INVALIDPARAM、数があって表が NULL なら E_POINTER で、どちらも装置は変えない。状態が大きすぎれば ERROR_ARITHMETIC_OVERFLOW の HRESULT、割り当てられなければ DIERR_INVALIDPARAM で、どちらも前の形式を忘れる @test(sake::guests dinputformat::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 形式を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32, [u32; 6], Gear) -> Result<Result<Layout, Reply>, End>)]
pub(super) fn custom(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32, words: [u32; 6], gear: Gear) -> Result<Result<Layout, Reply>, End> {
    const API: &str = "IDirectInputDevice8::SetDataFormat";
    let [_, object_size, flags, data_size, count, objects] = words;
    if object_size != OBJECT_SIZE || (MEASURED_STATE < data_size && data_size < OVERFLOWING_STATE) {
        return Err(unsupported(API, Dinput8Case::OtherDataFormat));
    }
    if data_size >= OVERFLOWING_STATE {
        forget_format(ctx, API, this)?;
        return Ok(Err(Reply::Return(ARITHMETIC_OVERFLOW)));
    }
    if objects == 0 && count != 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    let kind = match gear {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    };
    let Some(mut assignment) = Assignment::new(kind, sake_input_core::dinput::custom::Header { flags, size: data_size }) else { return Ok(Err(Reply::Return(DIERR_INVALIDPARAM))) };
    for index in 0..count {
        let part = match object_part(ctx, objects.wrapping_add(index.wrapping_mul(OBJECT_SIZE)))? {
            Ok(part) => part,
            Err(reply) => return Ok(Err(reply)),
        };
        let Some(next) = assignment.take(part) else {
            forget_format(ctx, API, this)?;
            return Ok(Err(Reply::Return(DIERR_INVALIDPARAM)));
        };
        assignment = next;
    }
    let custom = assignment.finish();
    let number = u32::try_from(ctx.dll_mut().intern(custom)).map_err(|_| state("DirectInput のデータの形式の数が 32 ビットを超えた"))?;
    Ok(Ok(Layout::Custom { number, size: custom.size() }))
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
