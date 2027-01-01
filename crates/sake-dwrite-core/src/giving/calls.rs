//! [`super`] の頼みを出す方法の一つずつ。

use sake_winapi::args::{ComObject, EnumNumber, Index};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Choice, Givers, Gives, Wanted, not_object};
use crate::cases::DwriteCase;
use crate::collections::{Model, rows};
use crate::fonts::matched::{Shape, first_match, ranked};
use crate::fonts::{font_of, texts};

/// E_FAIL: 並びの外の番号。
pub(crate) const E_FAIL: u32 = 0x8000_4005;
/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// IDWriteFontCollection::GetFontFamily。
///
/// # 契約
/// - 拒む: 集まりでないポインタは扱わない使い方。書けない出力先は access violation
/// - 後: まず出力先を NULL にする。並びの中の番号なら新しい家族を渡し、外なら E_FAIL @test(tests::a_family_is_given_by_its_index) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub struct FamilyOfCollection;

impl Gives for FamilyOfCollection {
    type Args = (ComObject, Index, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, Index(index), out): Self::Args) -> Result<Choice, Halt> {
        let families = givers.families(this)?;
        givers.emptied(out)?;
        let row = usize::try_from(index).ok().and_then(|index| families.get(index));
        Ok(match row {
            Some(row) => Choice::Give(Wanted::Family { collection: this.0, row }, out),
            None => Choice::Refuse(E_FAIL),
        })
    }
}

/// IDWriteFontCollection::GetFontFromFontFace。
///
/// # 契約
/// - 拒む: 集まりでないポインタ、書体の実体でない `face`、集まりに無い実体は扱わない使い方。NULL の `face` と書けない出力先は access violation
/// - 後: 実体と鍵の同じ書体を、新しい家族と共に渡す @test(tests::a_face_finds_its_font) @test(sake::guests dwobj::the_default_host_matches_windows)
pub struct FontOfFace;

impl Gives for FontOfFace {
    type Args = (ComObject, Va, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, face, out): Self::Args) -> Result<Choice, Halt> {
        let families = givers.families(this)?;
        givers.emptied(out)?;
        let _: [u8; 4] = givers.guest.read(face)?;
        let key = givers.table.face_key(face.get()).ok_or_else(not_object)?;
        let (row, look) = font_of(families, key).ok_or(Halt::Refused(DwriteCase::StrangeFace.into()))?;
        Ok(Choice::Give(Wanted::Found { collection: this.0, row, look }, out))
    }
}

/// IDWriteFontList::GetFontCollection。
///
/// # 契約
/// - 拒む: 一覧でも家族でもないポインタは扱わない使い方
/// - 後: 持っている集まりを、参照を一つ増やして渡す @test(tests::a_list_gives_its_collection_and_fonts) @test(sake::guests dwobj::the_default_host_matches_windows)
pub struct CollectionOfList;

impl Gives for CollectionOfList {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let (home, _) = givers.table.listed(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Held(home.collection), out))
    }
}

/// IDWriteFontList::GetFont。
///
/// # 契約
/// - 拒む: 一覧でも家族でもないポインタは扱わない使い方
/// - 後: 並びの中の番号なら書体を渡し、外なら E_FAIL @test(tests::a_list_gives_its_collection_and_fonts) @test(sake::guests dwobj::the_default_host_matches_windows)
pub struct FontOfList;

impl Gives for FontOfList {
    type Args = (ComObject, Index, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, Index(index), out): Self::Args) -> Result<Choice, Halt> {
        let (home, fonts) = givers.table.listed(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        let look = usize::try_from(index).ok().and_then(|index| fonts.get(index));
        Ok(match look {
            Some(look) => Choice::Give(Wanted::Font { home, look: *look }, out),
            None => Choice::Refuse(E_FAIL),
        })
    }
}

/// IDWriteFontFamily::GetFamilyNames。
///
/// # 契約
/// - 拒む: 家族でないポインタは扱わない使い方
/// - 後: 地域ごとの家族の名前を渡す @test(tests::a_family_gives_its_names_and_matches) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub struct NamesOfFamily;

impl Gives for NamesOfFamily {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let (row, _) = givers.table.family(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Strings(texts(row.names)), out))
    }
}

/// 家族の書体を形から選ぶ引数。
type Matching = (ComObject, EnumNumber, EnumNumber, EnumNumber, WordOut);

const fn wanted_shape(weight: EnumNumber, stretch: EnumNumber, style: EnumNumber) -> Shape {
    Shape { weight: weight.0.cast_signed(), stretch: stretch.0.cast_signed(), style: style.0.cast_signed() }
}

/// IDWriteFontFamily::GetFirstMatchingFont。
///
/// # 契約
/// - 拒む: 家族でないポインタと書体の無い家族は扱わない使い方
/// - 後: 形に一番合う書体を渡す @test(tests::a_family_gives_its_names_and_matches) @test(sake::guests dwmatch::the_default_host_matches_windows)
pub struct FirstMatch;

impl Gives for FirstMatch {
    type Args = Matching;

    fn choose(givers: &mut Givers<'_>, (this, weight, stretch, style, out): Matching) -> Result<Choice, Halt> {
        let (row, home) = givers.table.family(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        let look = first_match(row, wanted_shape(weight, stretch, style)).ok_or(Halt::Refused(DwriteCase::EmptyFamily.into()))?;
        Ok(Choice::Give(Wanted::Font { home, look }, out))
    }
}

/// IDWriteFontFamily::GetMatchingFonts。
///
/// # 契約
/// - 拒む: 家族でないポインタは扱わない使い方
/// - 後: 形に合う順の書体の一覧を渡す @test(tests::a_family_gives_its_names_and_matches) @test(sake::guests dwmatch::the_default_host_matches_windows)
pub struct AllMatches;

impl Gives for AllMatches {
    type Args = Matching;

    fn choose(givers: &mut Givers<'_>, (this, weight, stretch, style, out): Matching) -> Result<Choice, Halt> {
        let (row, home) = givers.table.family(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::List { home, fonts: ranked(row.real, wanted_shape(weight, stretch, style)) }, out))
    }
}

/// IDWriteFont::GetFontFamily。
///
/// # 契約
/// - 拒む: 書体でないポインタは扱わない使い方
/// - 後: 持っている家族を、参照を一つ増やして渡す @test(tests::a_font_gives_its_family_and_names) @test(sake::guests dwobj::the_default_host_matches_windows)
pub struct FamilyOfFont;

impl Gives for FamilyOfFont {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let (_, home) = givers.table.font_in(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Held(home.family), out))
    }
}

/// IDWriteFont::GetFaceNames。
///
/// # 契約
/// - 拒む: 書体でないポインタは扱わない使い方
/// - 後: 地域ごとの書体の名前を渡す @test(tests::a_font_gives_its_family_and_names) @test(sake::guests dwfonts::the_default_host_matches_windows)
pub struct NamesOfFont;

impl Gives for NamesOfFont {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let (look, _) = givers.table.font_in(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Strings(look.names()), out))
    }
}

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

/// IDWriteFont::CreateFontFace。
///
/// # 契約
/// - 拒む: 書体でないポインタは扱わない使い方。書けない出力先は access violation
/// - 後: まず出力先を NULL にし、書体の実体を渡す @test(tests::a_face_and_its_file_are_given) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
pub struct FaceOfFont;

impl Gives for FaceOfFont {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        let (look, home) = givers.table.font_in(this).ok_or_else(not_object)?;
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Face { collection: home.collection, look }, out))
    }
}

/// IDWriteFontFace::GetFiles。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタは扱わない使い方。読み書きできない数と、書けない並びは access violation
/// - 後: 数が NULL なら E_INVALIDARG。並びが NULL なら数を 1 にして S_OK。数が 1 なら自分のファイルを参照を一つ増やして渡し、他の数は何も変えずに E_INVALIDARG。最後のエラーは変えない @test(tests::a_face_and_its_file_are_given) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
pub struct FilesOfFace;

impl Gives for FilesOfFace {
    type Args = (ComObject, Va, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, count, files): Self::Args) -> Result<Choice, Halt> {
        let file = givers.table.face_file(this).ok_or_else(not_object)?;
        if count.get() == 0 {
            return Ok(Choice::Refuse(E_INVALIDARG));
        }
        if files.at().get() == 0 {
            givers.guest.write(count, &1_u32.to_le_bytes())?;
            return Ok(Choice::Refuse(S_OK));
        }
        if u32::from_le_bytes(givers.guest.read(count)?) != 1 {
            return Ok(Choice::Refuse(E_INVALIDARG));
        }
        Ok(Choice::Give(Wanted::Held(file), files))
    }
}

/// IDWriteFontFile::GetLoader。
///
/// # 契約
/// - 拒む: ファイルでないポインタは扱わない使い方。書けない出力先は access violation
/// - 後: プロセスで一つの読み手を参照を一つ増やして渡す @test(tests::a_face_and_its_file_are_given) @test(sake::guests dwobj::the_default_host_matches_windows)
pub struct LoaderOfFile;

impl Gives for LoaderOfFile {
    type Args = (ComObject, WordOut);

    fn choose(givers: &mut Givers<'_>, (this, out): Self::Args) -> Result<Choice, Halt> {
        if !givers.table.holds_file(this) {
            return Err(not_object());
        }
        givers.emptied(out)?;
        Ok(Choice::Give(Wanted::Loader, out))
    }
}

/// IDWriteFontList::GetFontCount。
///
/// # Errors
/// 一覧でも家族でもないポインタ。
///
/// # 契約
/// - 後: 書体の数 @test(tests::a_list_gives_its_collection_and_fonts) @test(sake::guests dwobj::the_default_host_matches_windows)
pub fn get_font_count(givers: Givers<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (_, fonts) = givers.table.listed(this).ok_or_else(not_object)?;
    u32::try_from(fonts.len()).map(Answer::new).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))
}
