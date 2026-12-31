//! `CreateMetaFile` と `CreateEnhMetaFile` の引数の読み方。

use sake_geom::Rect;
use sake_kernel32_core::codepage::{self, cp932};
use sake_winapi::args::Hdc;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Making, Next, Wanted, open_dc, refused};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::metafile::{self, Drawing, Heading, Recording};
use crate::state::Surface;

/// 説明の長さの上限。これより長い説明は測っていない。
const DESCRIPTION_LIMIT: usize = 0x1_0000;

/// 名前 `name` (NULL ならメモリ) の先に `recording` の DC を作る。空の名前は ERROR_INVALID_NAME で NULL。
fn create(state: &mut Making<'_>, (name, wide): (Va, bool), recording: Recording) -> Result<Step<Wanted, Next>, Halt> {
    if name.get() == 0 {
        return open_dc(state, recording, None);
    }
    // 1 単位の内に NUL がある名前は空。
    let empty = if wide { state.guest.wide_string(name, 1)?.is_some() } else { state.guest.c_string(name, 1)?.is_some() };
    if empty {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_NAME, 0)));
    }
    Ok(Step::Ask(Wanted::Open { name, wide, format: recording.format() }, Next::Record(recording)))
}

/// `CreateMetaFileA` と `CreateMetaFileW`。
pub(super) fn windows(state: &mut Making<'_>, (name, wide): (Va, bool)) -> Result<Step<Wanted, Next>, Halt> {
    create(state, (name, wide), Recording::Windows(Drawing::default()))
}

/// 参照の DC の値 `reference` を使えるか。DC でも GDI のオブジェクトでもない値は偽。画面とウィンドウの DC の他は断る。
fn usable_reference(state: &Making<'_>, reference: Hgdi) -> Result<bool, Halt> {
    match state.files.surface(reference) {
        Some(Surface::Screen | Surface::Window(_)) => Ok(true),
        Some(Surface::Bitmap(_) | Surface::Frame(_)) => Err(refused(Gdi32Case::OtherReferenceDc)),
        None if state.files.is_object(reference) => Err(refused(Gdi32Case::OtherReferenceDc)),
        None => Ok(false),
    }
}

/// CreateEnhMetaFile に渡した枠 (NULL なら無し)。
fn asked_frame(state: &mut Making<'_>, at: Va) -> Result<Option<Rect<i32>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let [left, top, right, bottom] = state.guest.words::<4>(at)?.map(u32::cast_signed);
    Ok(Some(Rect { left, top, right, bottom }))
}

/// 説明の番地 `at` を、初めて NUL が 2 つ続く所まで読む。`wide` なら単位が 2 バイト、他は既定の ANSI コードページのバイト。
fn description(state: &mut Making<'_>, at: Va, wide: bool) -> Result<Vec<u16>, Halt> {
    let mut at = at;
    let mut bytes = Vec::new();
    let mut units = Vec::new();
    while units.len() < DESCRIPTION_LIMIT {
        if wide {
            units.push(u16::from_le_bytes(state.guest.read::<2>(at)?));
            at = at.wrapping_add(2);
        } else {
            let [byte] = state.guest.read::<1>(at)?;
            bytes.push(byte);
            units.push(u16::from(byte));
            at = at.wrapping_add(1);
        }
        if let Some(length) = metafile::description_length(&units) {
            if wide {
                units.truncate(length);
                return Ok(units);
            }
            bytes.truncate(length);
            return codepage::widen(&bytes, state.code_page, cp932::Invalid::Fail).ok_or(refused(Gdi32Case::UntranslatableDescription));
        }
    }
    Err(refused(Gdi32Case::DescriptionTooLong))
}

/// `CreateEnhMetaFileA` と `CreateEnhMetaFileW`: DC でない値を参照に渡すと、最後のエラーを変えずに NULL (guest/gdimeta.golden の
/// badreference)。逆向きの枠は ERROR_INVALID_PARAMETER で NULL。
pub(super) fn enhanced(state: &mut Making<'_>, [reference, name, frame, text]: [u32; 4], wide: bool) -> Result<Step<Wanted, Next>, Halt> {
    let reference = Hdc(reference);
    if reference.0 != 0 && !usable_reference(state, Hgdi(reference.0))? {
        return Ok(Step::Done(Answer::new(0)));
    }
    let frame = asked_frame(state, Va::new(frame))?;
    if frame.is_some_and(|frame| !metafile::accepts(frame)) {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }
    let described = if text == 0 { Vec::new() } else { description(state, Va::new(text), wide)? };
    if state.screen != metafile::MEASURED.pixels {
        return Err(refused(Gdi32Case::MetafileOtherScreen));
    }
    let heading = Heading { frame, description: described, device: metafile::MEASURED };
    create(state, (Va::new(name), wide), Recording::Enhanced(Drawing::default(), heading))
}
