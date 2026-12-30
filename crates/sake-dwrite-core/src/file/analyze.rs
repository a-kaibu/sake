//! IDWriteFontFile::Analyze。最後のエラーを 0 にする準備の順は、殻に頼む。

#[cfg(test)]
mod tests;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_save::Save;

use super::file_kind;
use crate::cases::DwriteCase;
use crate::faces::calls::{Glyphs, Needed};
use crate::first::Work;

/// S_OK。
const S_OK: u32 = 0;

/// 準備の後に書く出力先と値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Told {
    /// 出力先。
    places: [Va; 4],
    /// 値。
    words: [u32; 4],
}

/// IDWriteFontFile::Analyze。
///
/// 後: 受けるかに 1、ファイルと実体の種類に、書体の集まりなら 3 と 2、一つの書体なら 2 と 1、実体の数を書いて S_OK。初めての書体の実体の準備なら最後のエラーが 0。
pub struct Analyze;

impl Operation for Analyze {
    type Args = (ComObject, Va, Va, Va, Va);
    type State<'a> = Glyphs<'a>;
    type Ask = Needed;
    type Next = Told;

    /// # 契約
    /// - 後: 書体の表の準備を頼む @test(tests::a_file_tells_its_kind_and_faces) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwkey::the_default_host_matches_windows) @test(sake::guests dwfirstfile::the_default_host_matches_windows)
    fn start(glyphs: Glyphs<'_>, (this, supported, kind, face, faces): Self::Args) -> Result<Step<Needed, Told>, Halt> {
        let (_, row) = glyphs.table.file(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
        let told = Told { places: [supported, kind, face, faces], words: [1, file_kind(row.kind), row.kind, row.faces] };
        Ok(Step::Ask(Needed::Works(Work::Table), told))
    }

    fn resume(mut glyphs: Glyphs<'_>, told: Told, _: Option<(u32, u32)>) -> Result<Step<Needed, Told>, Halt> {
        for (out, word) in told.places.into_iter().zip(told.words) {
            glyphs.guest.write(out, &word.to_le_bytes())?;
        }
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
