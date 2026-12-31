//! SetDataFormat: データの形式を読んで受ける。

use sake_input_core::dinput::custom::Part;
use sake_input_core::dinput::described::{Described, describe};
use sake_input_core::dinput::keyboard::{FORMAT_SIZE, Header, header};
use sake_input_core::dinput::layout::Layout;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::holding::acquired;
use super::{Desk, E_POINTER, View, device, front, gear, gear_kind};
use crate::cases::Dinput8Case;
use crate::device::{DI_OK, DIERR_ACQUIRED, DIERR_INVALIDPARAM};
use crate::object::intern;

/// HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW)。大きすぎる状態の形式の答え。
const ARITHMETIC_OVERFLOW: u32 = 0x8007_0216;

/// 読む途中の失敗。
enum Stop {
    /// ゲストのメモリの失敗。
    Memory(Halt),
}

/// IDirectInputDevice8::SetDataFormat — 状態の形を据える。
///
/// # Errors
///
/// 装置でないポインタと測っていない形式は拒む。形式を読めなければ access violation。
///
/// # 契約
/// - 後: NULL は E_POINTER、形の誤りは DIERR_INVALIDPARAM ([`header`])、取得していれば DIERR_ACQUIRED、決まった形式は据えて DI_OK。割り当てられないか大きすぎる形式は前の形式を忘れる。最後のエラーは変えない @test(a_format_is_checked_before_it_is_kept) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
pub fn set_data_format<D: Desk>(mut view: View<'_, D>, (this, format): (ComObject, Va)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    if format.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    // 大きさを先に確かめる: 古い大きさの構造体の後ろは読まない。
    if u32::from_le_bytes(view.guest.read::<4>(format)?) != FORMAT_SIZE {
        return Ok(Answer::new(DIERR_INVALIDPARAM));
    }
    let words: [u32; 6] = words(view.guest.read::<24>(format)?);
    if header(words) == Header::Invalid {
        return Ok(Answer::new(DIERR_INVALIDPARAM));
    }
    let gear = gear(view.objects, this.0)?.1;
    if acquired(&mut view, this.0)? {
        return Ok(Answer::new(DIERR_ACQUIRED));
    }
    let described = describe(words, gear_kind(gear), |at| object_part(&mut view.guest, at).map_err(Stop::Memory)).map_err(|Stop::Memory(halt)| halt)?;
    let (result, forgets) = match described {
        Described::Standard(layout) => return keep(&mut view, this.0, layout),
        Described::Assigned(custom) => {
            let size = custom.size();
            let number = u32::try_from(intern(view.formats, *custom)).map_err(|_| Halt::Broken(sake_core::end::Broken::State("DirectInput のデータの形式の数が 32 ビットを超えた")))?;
            return keep(&mut view, this.0, Layout::Custom { number, size });
        }
        Described::Unmeasured => return Err(Halt::Refused(Dinput8Case::OtherDataFormat.into())),
        Described::Refused => (DIERR_INVALIDPARAM, false),
        Described::NullTable => (E_POINTER, false),
        Described::Unassignable => (DIERR_INVALIDPARAM, true),
        Described::Overflow => (ARITHMETIC_OVERFLOW, true),
    };
    if forgets {
        device(view.objects, this.0)?.forget_format();
        forget_app_data(&mut view, this.0)?;
    }
    Ok(Answer::new(result))
}

/// 形式 `layout` を装置に据える。
fn keep<D: Desk>(view: &mut View<'_, D>, this: u32, layout: Layout) -> Result<Answer, Halt> {
    let front = front(view, this)?;
    let result = device(view.objects, this)?.set_format(front, layout);
    if result == DI_OK {
        forget_app_data(view, this)?;
    }
    Ok(Answer::new(result))
}

/// 装置の応用の値を忘れる。
///
/// # Errors
///
/// 装置でないポインタは拒む。
pub fn forget_app_data<D>(view: &mut View<'_, D>, this: u32) -> Result<(), Halt> {
    let body = view.objects.identity(this).ok_or(Halt::Refused(Dinput8Case::NotDevice.into()))?;
    view.app.forget(body);
    Ok(())
}

/// 4 の倍数の長さの並びを、リトルエンディアンの語に分ける。
fn words<const BYTES: usize, const WORDS: usize>(bytes: [u8; BYTES]) -> [u32; WORDS] {
    let (chunks, _) = bytes.as_chunks::<4>();
    core::array::from_fn(|at| chunks.get(at).copied().map(u32::from_le_bytes).absent_default(Absent::PastEnd))
}

/// `at` の DIOBJECTDATAFORMAT (GUID は NULL なら `None`)。
fn object_part(guest: &mut Guest<'_>, at: u32) -> Result<Part, Halt> {
    let bytes = guest.read::<16>(Va::new(at))?;
    let [guid_at, offset, kind, flags] = words(bytes);
    let guid = if guid_at == 0 { None } else { Some(guest.read::<16>(Va::new(guid_at))?) };
    Ok(Part { guid, offset, kind, flags })
}
