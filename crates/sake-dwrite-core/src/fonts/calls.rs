//! 書体 (IDWriteFont) の、機械の書体のファイルを読む方法。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_font::sysface::FontFile;
use sake_winapi::args::{ComObject, EnumNumber, Number};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::coverage::measured;
use crate::faces::calls::{Glyphs, broken, file_of, machine_face};
use crate::fonts::{Look, Texts};
use crate::giving::Wanted;

/// S_OK。
const S_OK: u32 = 0;

/// 情報の文字列の番号 (DWRITE_INFORMATIONAL_STRING_ID) が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Information {
    /// 名前表の、この番号の文字列。
    Name(u16),
    /// meta の表の、この印の並び。
    Scripts([u8; 4]),
}

/// 番号 `id` の情報の文字列が指すもの。
///
/// # 契約
/// - 拒む: 文字列の無い番号 (0 と 22 以上) なら `None`
/// - 後: 名前表の番号か meta の印 @kani(dwrite_information_ids) @test(sake::guests dwfont::the_default_host_matches_windows)
#[must_use]
pub const fn information(id: u32) -> Option<Information> {
    Some(match id {
        1 => Information::Name(0),
        2 => Information::Name(5),
        3 => Information::Name(7),
        4 => Information::Name(8),
        5 => Information::Name(9),
        6 => Information::Name(12),
        7 => Information::Name(10),
        8 => Information::Name(11),
        9 => Information::Name(13),
        10 => Information::Name(14),
        11 => Information::Name(1),
        12 => Information::Name(2),
        13 => Information::Name(16),
        14 => Information::Name(17),
        15 => Information::Name(19),
        16 => Information::Name(4),
        17 => Information::Name(6),
        18 => Information::Name(20),
        19 => Information::Name(21),
        20 => Information::Scripts(*b"dlng"),
        21 => Information::Scripts(*b"slng"),
        _ => return None,
    })
}

/// 名前表の言語 `language` の地域の名前。
///
/// # 契約
/// - 拒む: 測った書体に無い言語なら `None`
/// - 後: 0x409 は en-us、0x411 は ja-jp @test(sake::guests dwfont::the_default_host_matches_windows)
const fn locale_of(language: u16) -> Option<&'static str> {
    match language {
        0x0409 => Some("en-us"),
        0x0411 => Some("ja-jp"),
        _ => None,
    }
}

/// 文字のグリフ `glyph` の、文字が在るかの答え。
///
/// # 契約
/// - 後: グリフ 0 (無い文字) なら 0、他は 1 @kani(dwrite_present)
#[flux_rs::spec(fn(u16) -> u32{v: v <= 1})]
#[must_use]
pub const fn present(glyph: u16) -> u32 {
    if glyph == 0 { 0 } else { 1 }
}

fn font(glyphs: &Glyphs<'_>, this: ComObject) -> Result<Look, Halt> {
    glyphs.table.font(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))
}

/// IDWriteFont::HasCharacter。
///
/// # Errors
/// 書体でないポインタ。機械に無くて持つ文字を測ってもいないか、読めない書体のファイル。書けない出力先。
///
/// # 契約
/// - 後: 文字のグリフが 0 でなければ (機械に無いファイルは測った表に文字があれば) 1、他は 0 を書いて S_OK。最後のエラーは変えない @test(tests::a_missing_file_answers_only_what_was_measured) @test(sake::guests dwfont::the_default_host_matches_windows)
pub fn has_character(mut glyphs: Glyphs<'_>, (this, point, exists): (ComObject, Number, Va)) -> Result<Answer, Halt> {
    let look = font(&glyphs, this)?;
    glyphs.guest.write(exists, &[0; 4])?;
    let has = match machine_face(glyphs.files, look) {
        Some((file, face)) => present(file.glyph(face, point.0).ok_or_else(broken)?),
        None => u32::from(measured(look, point.0).ok_or_else(|| Halt::Refused(DwriteCase::AbsentFontFile.into()))?),
    };
    glyphs.guest.write(exists, &has.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// 書体 `look` の、情報 `information` の文字列。
fn informed(files: &[FontFile], look: Look, information: Information) -> Result<Texts, Halt> {
    let (file, face) = file_of(files, look)?;
    Ok(match information {
        Information::Name(id) => {
            let mut texts = Vec::new();
            for (language, text) in file.strings(face, id).ok_or_else(broken)? {
                texts.push((locale_of(language).ok_or_else(|| Halt::Refused(DwriteCase::StrangeLanguage.into()))?.to_owned(), text));
            }
            texts
        }
        Information::Scripts(tag) => file.script_tags(face, tag).ok_or_else(broken)?.into_iter().map(|script| (String::new(), script.encode_utf16().collect())).collect(),
    })
}

/// IDWriteFont::GetInformationalStrings。
///
/// 後: まず文字列を NULL、在るかを 0 にする。書体のファイルに在れば新しい文字列と 1 を書く。答えは常に S_OK で、最後のエラーは変えない。
pub struct GetInformationalStrings;

impl Operation for GetInformationalStrings {
    type Args = (ComObject, EnumNumber, WordOut, Va);
    type State<'a> = Glyphs<'a>;
    type Ask = Wanted;
    type Next = WordOut;

    /// # 契約
    /// - 後: 文字列が在れば、新しい文字列のオブジェクトを頼む @test(tests::an_unknown_id_gives_no_strings) @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
    fn start(mut glyphs: Glyphs<'_>, (this, id, out, exists): Self::Args) -> Result<Step<Wanted, WordOut>, Halt> {
        let look = font(&glyphs, this)?;
        glyphs.guest.write(out.at(), &out.encoded(0))?;
        glyphs.guest.write(exists, &[0; 4])?;
        let Some(information) = information(id.0) else { return Ok(Step::Done(Answer::new(S_OK))) };
        let texts = informed(glyphs.files, look, information)?;
        if texts.is_empty() {
            return Ok(Step::Done(Answer::new(S_OK)));
        }
        glyphs.guest.write(exists, &1_u32.to_le_bytes())?;
        Ok(Step::Ask(Wanted::Strings(texts), out))
    }

    fn resume(mut glyphs: Glyphs<'_>, out: WordOut, address: u32) -> Result<Step<Wanted, WordOut>, Halt> {
        glyphs.guest.write(out.at(), &out.encoded(address))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
