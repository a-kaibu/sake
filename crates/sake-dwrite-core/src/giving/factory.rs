//! IDWriteFactory::CreateFontFace: 書体のファイルから実体を作る。

use sake_winapi::args::{ComObject, DataLength, EnumNumber, Index};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;

use super::{Choice, Givers, Gives, Wanted, not_object};
use crate::cases::DwriteCase;
use crate::collections::{Model, rows};
use crate::fonts::{FamilyRow, FontRow, Look};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// DWRITE_E_FILEFORMAT。
const E_FILEFORMAT: u32 = 0x8898_5000;

/// DWRITE_FONT_FACE_TYPE。
mod face_type {
    pub const CFF: u32 = 0;
    pub const TRUETYPE: u32 = 1;
    pub const COLLECTION: u32 = 2;
    pub const BITMAP: u32 = 5;
    pub const UNKNOWN: u32 = 6;
    /// 名前のある種類の次の値。
    pub const END: u32 = 8;
}

/// 呼び出し元の頼んだ種類 `asked` を、種類 `actual` の書体のファイルで作る実体の種類にする (guest/dwnew の make)。
enum Typed {
    /// 実体の種類。
    Face(u32),
    /// 呼び出しの失敗。
    Refused(u32),
}

/// 種類の合わせ方。測っていない組は `None`。
const fn typed(asked: u32, actual: u32) -> Option<Typed> {
    use face_type::{BITMAP, CFF, COLLECTION, END, TRUETYPE, UNKNOWN};
    if asked == BITMAP || asked >= END {
        return Some(Typed::Refused(E_INVALIDARG));
    }
    match (asked, actual) {
        (UNKNOWN, _) => Some(Typed::Face(actual)),
        (COLLECTION, COLLECTION) | (CFF | TRUETYPE, TRUETYPE) => Some(Typed::Face(asked)),
        (COLLECTION, TRUETYPE) | (CFF | TRUETYPE, COLLECTION) => Some(Typed::Refused(E_FILEFORMAT)),
        _ => None,
    }
}

/// 実体を作る引数: 工場、種類、ファイルの数、ファイルのポインタの並び、ファイルの中の番号、模倣、出力先。
type Creating = (ComObject, EnumNumber, DataLength, Va, Index, EnumNumber, WordOut);

/// IDWriteFactory::CreateFontFace。
///
/// # 契約
/// - 拒む: 工場でないポインタ、ファイルでないポインタ、測っていない種類の組、一つの番号に幾つもの形を持つファイルは扱わない使い方。読み書きできない並びと出力先は access violation
/// - 後: まず出力先を NULL にする。模倣が 3 より大きい、ファイルの数が 1 でない、種類が BITMAP か 8 以上、番号がファイルに無ければ E_INVALIDARG、種類がファイルに合わなければ DWRITE_E_FILEFORMAT。他は工場の実体を渡す @test(tests::a_factory_makes_faces_from_files) @test(sake::guests dwfiles::the_default_host_matches_windows)
pub struct FaceOfFiles;

impl Gives for FaceOfFiles {
    type Args = Creating;

    fn choose(givers: &mut Givers<'_>, (this, EnumNumber(asked), DataLength(count), files, Index(index), EnumNumber(simulations), out): Creating) -> Result<Choice, Halt> {
        if !givers.table.holds_factory(this) {
            return Err(not_object());
        }
        givers.emptied(out)?;
        if simulations > 3 || count != 1 {
            return Ok(Choice::Refuse(E_INVALIDARG));
        }
        let file = u32::from_le_bytes(givers.guest.read(files)?);
        let first = givers.table.file_row(ComObject(file)).ok_or_else(not_object)?;
        if index >= first.faces {
            return Ok(Choice::Refuse(E_INVALIDARG));
        }
        let row = numbered(rows(givers.machine, Model::Shapes, false), first.path, index)?;
        match typed(asked, row.kind) {
            Some(Typed::Refused(result)) => Ok(Choice::Refuse(result)),
            Some(Typed::Face(kind)) => Ok(Choice::Give(Wanted::Made { factory: this.0, file, look: Look { row, added: simulations }, kind }, out)),
            None => Err(Halt::Refused(DwriteCase::StrangeFace.into())),
        }
    }
}

/// ファイル `path` の番号 `index` の、模倣していない書体。
fn numbered(families: &'static [FamilyRow], path: &str, index: u32) -> Result<&'static FontRow, Halt> {
    let mut found: Option<&'static FontRow> = None;
    for family in families {
        for row in family.fonts {
            if row.path != path || row.index != index || row.simulations != 0 {
                continue;
            }
            match found {
                Some(known) if known.instance != row.instance => return Err(Halt::Refused(DwriteCase::StrangeFace.into())),
                _ => found = Some(row),
            }
        }
    }
    found.ok_or(Halt::Refused(DwriteCase::StrangeFace.into()))
}
