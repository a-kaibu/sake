//! PSH_USEPSTARTPAGE の始めのページの番号を、開く前に揃ったページの題名から決める。照らし合わせは [`startpage`]。

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::gathering::Given;
use super::messages::PSH_USEPSTARTPAGE;
use super::{Sheets, handles, paging, refused};
use crate::cases::Comctl32Case;
use crate::sheet::startpage::{self, Text};

/// 題名の長さの上限 (単位)。
const LIMIT: usize = 4096;

/// 番地 `at` の題名。番号 (0x10000 未満) と、上限までに終わらない文字列は扱わない。
fn text(state: &mut Sheets<'_>, at: u32, encoding: Encoding) -> Result<Text, Halt> {
    if at <= 0xFFFF {
        return Err(refused(Comctl32Case::SheetShape));
    }
    let units = match encoding {
        Encoding::Wide => state.guest.wide_string(Va::new(at), LIMIT)?,
        Encoding::Ansi => state.guest.c_string(Va::new(at), LIMIT)?.map(|bytes| bytes.into_iter().map(u16::from).collect()),
    };
    Ok(Text { units: units.ok_or_else(|| refused(Comctl32Case::SheetShape))?, encoding })
}

/// シートの始めのページの番号。PSH_USEPSTARTPAGE でなければ nStartPage、あれば pStartPage の名前の題名のページ (NULL は初めのページ)。
///
/// # 契約
/// - 拒む: 番号の題名と名前、測っていない字の照らし合わせ
/// - 後: ページの番号 @test(sake::guests sheetstart::the_default_host_matches_windows)
pub(super) fn index(state: &mut Sheets<'_>, given: Given, block: u32) -> Result<u32, Halt> {
    if given.options & PSH_USEPSTARTPAGE == 0 {
        return Ok(given.start);
    }
    if given.start == 0 {
        return Ok(0);
    }
    let name = text(state, given.start, given.encoding)?;
    let all = handles(&mut state.guest, given.list, given.pages)?;
    let mut titles = Vec::new();
    for page in 0..given.pages {
        let (copy, _) = paging::page_at(state, &all, page)?;
        let [template, _] = paging::found(state, block, page)?;
        let (at, encoding) = paging::title_of(state, given.encoding, copy, template)?;
        titles.push(text(state, at, encoding)?);
    }
    startpage::chosen(&name, &titles).ok_or_else(|| refused(Comctl32Case::SheetShape))
}
