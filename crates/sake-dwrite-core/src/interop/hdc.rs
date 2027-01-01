//! IDWriteGdiInterop::CreateFontFaceFromHdc: DC に選んだ GDI の書体と、DirectWrite の書体の実体。
//!
//! 引数の扱いと、太字と斜体の模倣の選び方は CI の Windows Server で測った (docs/measured/dwrite.md の「GDI との行き来」)。

use sake_winapi::args::{ComObject, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calls::Interop;
use crate::cases::DwriteCase;
use crate::fonts::{Collections, FontRow, Look};
use crate::matching::{BOLD, BOLDER, OBLIQUE};

const S_OK: u32 = 0;
const E_INVALIDARG: u32 = 0x8007_0057;
const E_FAIL: u32 = 0x8000_4005;
const DWRITE_E_FILEFORMAT: u32 = 0x8898_5000;

/// DC に選んである GDI の書体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selected<'a> {
    /// DC でないハンドル。
    NoDc,
    /// ビットマップの書体。
    Raster,
    /// 登録した書体。
    Registered,
    /// 機械のフォントの面。
    Face {
        /// ファイルの名前。
        file: &'a str,
        /// ファイルの中の面の番号。
        face: usize,
        /// GDI が太字を合成するか。測っていない太さなら `None`。
        bold: Option<bool>,
        /// 斜体を頼んだか。
        italic: bool,
    },
}

/// 機械の集まりの、ファイル `file` の面 `face` の模倣の無い書体と、その家族の書体。
fn listed(machine: &'static Collections, file: &str, face: usize) -> Option<(&'static FontRow, &'static [&'static FontRow])> {
    let face = u32::try_from(face).ok()?;
    machine.shapes.iter().find_map(|family| {
        let row = family.fonts.iter().find(|row| {
            let name = row.path.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case(file));
            name && row.index == face && row.simulations == 0
        })?;
        Some((*row, family.fonts))
    })
}

/// DC の書体 `selected` の実体の書体。実体が無ければ Windows の返す HRESULT。
///
/// # Errors
/// 登録した書体、測っていない太さ、機械に無い太字か斜体のファイルを Windows が選ぶ頼み、集まりに無い面。
///
/// # 契約
/// - 後: 太字と斜体は、家族にその書体が無いときに模倣を足す @test(tests::a_simulation_is_added_only_without_a_real_face) @test(sake::guests dwhdc::the_default_host_matches_windows)
pub fn realized(machine: &'static Collections, selected: Selected<'_>) -> Result<Result<Look, u32>, DwriteCase> {
    let (file, face, bold, italic) = match selected {
        Selected::NoDc => return Ok(Err(E_FAIL)),
        Selected::Raster => return Ok(Err(DWRITE_E_FILEFORMAT)),
        Selected::Registered => return Err(DwriteCase::RegisteredFont),
        Selected::Face { file, face, bold, italic } => (file, face, bold.ok_or(DwriteCase::GdiWeight)?, italic),
    };
    let (row, family) = listed(machine, file, face).ok_or(DwriteCase::StrangeFace)?;
    let real = |wanted: fn(&FontRow) -> bool| family.iter().any(|other| other.simulations == 0 && wanted(other));
    let bold = bold && row.shape.weight <= BOLDER;
    let italic = italic && row.shape.style == 0;
    if (bold && real(|other| other.shape.weight > BOLDER)) || (italic && real(|other| other.shape.style != 0)) {
        return Err(DwriteCase::AbsentFontFile);
    }
    let added = if bold { BOLD } else { 0 } | if italic { OBLIQUE } else { 0 };
    Ok(Ok(Look { row, added }))
}

/// DC `dc` の書体の実体を、工場 `factory` から渡してもらう頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DcFace {
    /// 工場。
    pub factory: u32,
    /// DC。
    pub dc: Hdc,
}

/// [`DcFace`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 実体のポインタ。
    Made(u32),
    /// 作れないときの HRESULT。
    Failed(u32),
    /// 扱わない使い方。
    Refused(DwriteCase),
}

impl Ask for DcFace {
    type Reply = Outcome;
}

/// IDWriteGdiInterop::CreateFontFaceFromHdc。
pub struct CreateFontFaceFromHdc;

impl Operation for CreateFontFaceFromHdc {
    type Args = (ComObject, Hdc, WordOut);
    type State<'a> = Interop<'a>;
    type Ask = DcFace;
    type Next = WordOut;

    fn start(mut interop: Interop<'_>, (this, dc, out): Self::Args) -> Result<Step<DcFace, WordOut>, Halt> {
        let factory = interop.factory(this)?;
        interop.guest.write(out.at(), &out.encoded(0))?;
        if dc.0 == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        Ok(Step::Ask(DcFace { factory, dc }, out))
    }

    fn resume(mut interop: Interop<'_>, out: WordOut, outcome: Outcome) -> Result<Step<DcFace, WordOut>, Halt> {
        let (status, cleared) = match outcome {
            Outcome::Made(face) => {
                interop.guest.write(out.at(), &out.encoded(face))?;
                (S_OK, true)
            }
            Outcome::Failed(status) => (status, status == DWRITE_E_FILEFORMAT),
            Outcome::Refused(case) => return Err(Halt::Refused(case.into())),
        };
        // 書体を GDI から引いた呼び出しは、最後のエラーを 0 にする (guest/dwhdc.golden)。
        Ok(Step::Done(if cleared { Answer::fail(WinError::SUCCESS, status) } else { Answer::new(status) }))
    }
}

#[cfg(test)]
mod tests;
