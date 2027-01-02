//! 色空間の関数。

use sake_winapi::encoding::Encoding;
use kome::Resource;
use sake_winapi::args::{DataLength, Hcolorspace, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{ColorSpace, INVALID_COLORSPACE, LENGTH_A, LENGTH_W, PROFILE_NOT_FOUND, checked, log_bytes, missing_profile, selected_error};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::objects::Deletion;

/// TRUE と FALSE。
const TRUE: u32 = 1;
const FALSE: u32 = 0;
/// LOGCOLORSPACE の見出しの後ろの名前の、ファイル名の長さ (MAX_PATH 文字)。
const NAME_A: usize = 260;
const NAME_W: usize = 520;

/// DC の色空間を替える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// DC。
    pub dc: Hgdi,
    /// 在る色空間。
    pub space: Hgdi,
}

/// 色空間の表と DC の色空間。
pub trait Spaces {
    /// 色空間を足す。ハンドルが尽きれば `None`。
    fn add_space(&mut self, space: ColorSpace) -> Option<Hgdi>;

    /// 生きている色空間。
    fn space(&self, handle: Hgdi) -> Option<ColorSpace>;

    /// 標準の色空間。
    fn standard_space(&self) -> Hgdi;

    /// sRGB のプロファイルの名前を、プロセスで初めて求めたなら真。
    fn first_profile_name(&mut self) -> bool;

    /// DC の選んでいる色空間。DC でなければ `None`。
    fn chosen(&self, dc: Hgdi) -> Option<Hgdi>;

    /// `handle` がプロファイルのパスを持つ DC (画面・窓・メモリ・拡張メタファイル) なら真。
    fn has_profile(&self, handle: Hgdi) -> bool;

    /// DC の色空間を替えて前のものを返す。DC でなければ `None`。
    fn swap(&mut self, selection: Selection) -> Option<Hgdi>;

    /// 色の管理を ON にしたことのある DC か。
    fn is_managed(&self, dc: Hgdi) -> bool;

    /// 消し方。消す種類ならハンドルを消したものとして残す。
    fn delete_space(&mut self, handle: Hgdi) -> Deletion;
}

/// 色空間の関数の借りる状態。
pub struct Colors<'a> {
    /// 色空間の表。
    pub spaces: &'a mut dyn Spaces,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `value` を返し、初めて sRGB の名前を求めたなら最後のエラーを 2 (ERROR_FILE_NOT_FOUND) にする。
fn named(spaces: &mut dyn Spaces, value: u32) -> Answer {
    if spaces.first_profile_name() { Answer::fail(WinError::FILE_NOT_FOUND, value) } else { Answer::new(value) }
}

/// ゲストの LOGCOLORSPACE (文字種 `encoding`) から色空間を作る。
///
/// 見出しが測った形でなければ ERROR_INVALID_COLORSPACE、種類 0 で名前が空でなければ ERROR_PROFILE_NOT_FOUND で NULL。
/// 他は作ってハンドルを返し、初めて sRGB の名前を求めたときだけ最後のエラーを 2 にする。
fn create(colors: Colors<'_>, at: Va, encoding: Encoding) -> Result<Answer, Halt> {
    let Colors { spaces, mut guest } = colors;
    let unreadable = Gdi32Case::UnreadableColorSpace;
    let head = refuse_fault(guest.read::<68>(at), unreadable)?;
    let mut words = [0u32; 17];
    for (slot, word) in words.iter_mut().zip(head.as_chunks::<4>().0) {
        *slot = u32::from_le_bytes(*word);
    }
    let Some(made) = checked(words, encoding.pick(LENGTH_A, LENGTH_W)) else {
        return Ok(Answer::fail(INVALID_COLORSPACE, 0));
    };
    if !made.profiled() {
        let mut bytes = vec![0u8; encoding.pick(NAME_A, NAME_W)];
        refuse_fault(guest.read_into(at.wrapping_add(68), &mut bytes), unreadable)?;
        let units: Vec<u16> = if encoding == Encoding::Wide { bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect() } else { bytes.iter().map(|byte| u16::from(*byte)).collect() };
        let name: Vec<u16> = units.into_iter().take_while(|unit| *unit != 0).collect();
        if !name.is_empty() {
            if missing_profile(&name) {
                return Ok(Answer::fail(PROFILE_NOT_FOUND, 0));
            }
            return Err(Halt::Refused(Gdi32Case::ColorProfile.into()));
        }
    }
    let handle = spaces.add_space(made).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(if made.profiled() { named(spaces, handle.0) } else { Answer::new(handle.0) })
}

/// `CreateColorSpaceA`
///
/// # Errors
///
/// 読めない LOGCOLORSPACE、測っていないプロファイルの名前、ハンドルが尽きたとき。
pub fn create_color_space_a(colors: Colors<'_>, (space,): (Va,)) -> Result<Answer, Halt> {
    create(colors, space, Encoding::Ansi)
}

/// `CreateColorSpaceW`
///
/// # Errors
///
/// [`create_color_space_a`] と同じ。
pub fn create_color_space_w(colors: Colors<'_>, (space,): (Va,)) -> Result<Answer, Halt> {
    create(colors, space, Encoding::Wide)
}

/// `GetColorSpace`: DC の選んでいる色空間。DC でなければ ERROR_INVALID_PARAMETER で NULL。
///
/// # Errors
///
/// 無い。
pub fn get_color_space(colors: Colors<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    match colors.spaces.chosen(Hgdi(dc.0)) {
        Some(space) => Ok(Answer::new(space.0)),
        None => Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    }
}

/// DC の色空間を在る色空間に替えて前のハンドルを返す (SetColorSpace と SelectObject)。
///
/// # Errors
///
/// DC でないハンドル (Windows で測っていない)。
pub fn choose(spaces: &mut dyn Spaces, Selection { dc, space }: Selection) -> Result<Answer, Halt> {
    let managed = spaces.is_managed(dc);
    let old = spaces.swap(Selection { dc, space }).ok_or(Halt::Refused(Gdi32Case::NotDc.into()))?;
    Ok(match selected_error(old == space, managed, space == spaces.standard_space()) {
        Some(error) => Answer::fail(error, old.0),
        None => Answer::new(old.0),
    })
}

/// `SetColorSpace`: NULL の DC は ERROR_INVALID_HANDLE、色空間でないハンドルは ERROR_INVALID_COLORSPACE で NULL。
///
/// # Errors
///
/// NULL でも DC でもないハンドル。
pub fn set_color_space(colors: Colors<'_>, (dc, space): (Hdc, Hcolorspace)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let space = Hgdi(space.0);
    if colors.spaces.space(space).is_none() {
        return Ok(Answer::fail(INVALID_COLORSPACE, 0));
    }
    choose(colors.spaces, Selection { dc: Hgdi(dc.0), space })
}

/// 色空間を `size` バイトの `out` へ書く (文字種 `encoding`)。
///
/// 色空間でなければ ERROR_INVALID_PARAMETER、大きさが足りなければ ERROR_INSUFFICIENT_BUFFER で FALSE。
fn read(colors: Colors<'_>, (space, out, size): (Hcolorspace, Va, DataLength), encoding: Encoding) -> Result<Answer, Halt> {
    let Colors { spaces, mut guest } = colors;
    let Some(found) = spaces.space(Hgdi(space.0)) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    if size.0 < encoding.pick(LENGTH_A, LENGTH_W) {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE));
    }
    refuse_fault(guest.write(out, &log_bytes(&found, encoding)), Gdi32Case::UnwritableOut)?;
    Ok(if found.profiled() { named(spaces, TRUE) } else { Answer::new(TRUE) })
}

/// `GetLogColorSpaceA`
///
/// # Errors
///
/// 書けない出力先。
pub fn get_log_color_space_a(colors: Colors<'_>, args: (Hcolorspace, Va, DataLength)) -> Result<Answer, Halt> {
    read(colors, args, Encoding::Ansi)
}

/// `GetLogColorSpaceW`
///
/// # Errors
///
/// 書けない出力先。
pub fn get_log_color_space_w(colors: Colors<'_>, args: (Hcolorspace, Va, DataLength)) -> Result<Answer, Halt> {
    read(colors, args, Encoding::Wide)
}

/// `DeleteColorSpace`: 標準の色空間は消さずに TRUE、作ったものは消して TRUE。DC に選んであるものと色空間でないハンドルは FALSE。
///
/// # Errors
///
/// 消し方を断る種類 (色空間には無い)。
pub fn delete_color_space(colors: Colors<'_>, (space,): (Hcolorspace,)) -> Result<Answer, Halt> {
    let space = Hgdi(space.0);
    if colors.spaces.space(space).is_none() {
        return Ok(Answer::new(FALSE));
    }
    // 標準のオブジェクトは TRUE を返すだけで残る (guest/colorsp.golden の delete.stock と held.back)。
    match colors.spaces.delete_space(space) {
        Deletion::Refuse(case) => Err(Halt::Refused(case.into())),
        Deletion::Missing | Deletion::Destroy => Ok(Answer::new(FALSE)),
        Deletion::Untouched | Deletion::Keep | Deletion::Doom | Deletion::Remove => Ok(Answer::new(TRUE)),
    }
}
