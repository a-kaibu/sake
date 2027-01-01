//! 書体の実体 (IDWriteFontFace3) の名前を渡す方法。

use sake_winapi::args::ComObject;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;

use super::{Choice, Givers, Gives, Wanted, not_object};
use crate::cases::DwriteCase;
use crate::collections::{Model, rows};
use crate::fonts::{font_of, texts};

/// IDWriteFontFace3::GetFaceNames。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタは扱わない使い方
/// - 後: 地域ごとの書体の名前を渡す @test(tests::a_face_gives_its_names) @test(sake::guests dwnewer::the_default_host_matches_windows)
pub struct NamesOfFace;

impl Gives for NamesOfFace {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let look = givers.table.face(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Strings(look.names()), out))
    }
}

/// IDWriteFontFace3::GetFamilyNames。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタと、システムの集まりに無い実体は扱わない使い方
/// - 後: 実体の書体を持つ、太さ・幅・傾きの家族の地域ごとの名前を渡す @test(tests::a_face_gives_its_names) @test(sake::guests dwnewer::the_default_host_matches_windows)
pub struct FamilyNamesOfFace;

impl Gives for FamilyNamesOfFace {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let look = givers.table.face(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        let families = rows(givers.machine, Model::Shapes, false);
        let (row, _) = font_of(families, look.key()).ok_or(Halt::Refused(DwriteCase::StrangeFace.into()))?;
        Ok(Choice::Give(Wanted::Strings(texts(row.names)), out))
    }
}
