//! 開く前にページのハンドルを揃える: PSH_PROPSHEETPAGE の構造体の並びからはページを作り、シートの大きさを決める。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Export, Procedure, Sheet, Sheets, Told, allocate, call, copy_of, handles, opening, refused, value, words};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, template};

/// PROPSHEETHEADER の欄のうち、開くのに使うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Given {
    /// hInstance。
    pub instance: u32,
    /// pszCaption。
    pub caption: u32,
    /// pfnCallback。呼ばないなら 0。
    pub callback: u32,
    /// phpage か ppsp。
    pub list: u32,
    /// nPages。
    pub pages: u32,
    /// nStartPage。
    pub start: u32,
    /// 適用のボタンを出すか。
    pub apply: bool,
    /// PropertySheetW か。
    pub wide: bool,
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 作るページのハンドルを並べるブロックを取った。
    Listed { given: Given },
    /// `at` の PROPSHEETPAGE の `index` 番目のページを作った。
    Made { given: Given, block: u32, index: u32, at: u32 },
}

/// PSH_PROPSHEETPAGE のシート: ハンドルの並びを置くブロックを取る。
///
/// # 契約
/// - 後: ページの数の語のブロック @test(sake::guests sheetforms::the_default_host_matches_windows)
pub(super) fn gather(given: Given) -> Procedure {
    let zeros = vec![0; sake_num::host_len(given.pages.saturating_mul(4))];
    allocate(Vec::new(), zeros, Stage::Listed { given })
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 読めない構造体と、作れないページ
/// - 後: 次のページの作成か、枠のひな形 @test(sake::guests sheetforms::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    match stage {
        Stage::Listed { given } => make(given, result, 0, given.list),
        Stage::Made { given, block, index, at } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            state.guest.write(Va::new(block.wrapping_add(index.wrapping_mul(4))), &result.to_le_bytes()).map_err(|_| refused(Comctl32Case::OutOfHeap))?;
            let next = index.saturating_add(1);
            if next < given.pages {
                // 並びの次の構造体は、この構造体の dwSize の後にある。
                let [size] = words::<1>(&mut state.guest, at)?;
                return make(given, block, next, at.wrapping_add(size));
            }
            framed(state, Given { list: block, ..given }, block)
        }
    }
}

/// `at` の PROPSHEETPAGE のページを作る。
fn make(given: Given, block: u32, index: u32, at: u32) -> Procedure {
    call(Export::CreatePage { wide: given.wide }, vec![at], Stage::Made { given, block, index, at })
}

/// ハンドルの並びの揃ったシートの大きさを決めて、枠のひな形を置く。`owned` は閉じる時に返す並びのブロック。
///
/// # 契約
/// - 拒む: 知らないページと、A と W の違うページ
/// - 後: 枠のひな形のブロックを取る @test(sake::guests sheetpages::the_default_host_matches_windows)
pub(super) fn framed(state: &mut Sheets<'_>, given: Given, owned: u32) -> Procedure {
    let mut copies = Vec::new();
    for handle in handles(&mut state.guest, given.list, given.pages)? {
        let wide = state.pages.get(&handle).ok_or_else(|| refused(Comctl32Case::UnknownPage))?.kept.is_none();
        if wide != given.wide {
            return Err(refused(Comctl32Case::MixedPages));
        }
        copies.push(copy_of(state.pages, handle)?);
    }
    let page = copies.get(sake_num::host_len(given.start)).copied().ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    // シートの大きさは全てのページの大きい方の幅と高さで決まる (guest/sheetpages.golden の wider second)。
    let size = extent_of(state, page)?;
    let mut largest = size;
    for copy in copies {
        largest = layout::Units(largest).covering(layout::Units(extent_of(state, copy)?)).0;
    }
    let larger = if largest == size { 0 } else { largest };
    let Given { instance, caption, callback, list, pages, start, apply, wide } = given;
    let sheet = Sheet { instance, caption, callback, page, list, pages, start, larger, wide, apply, owned };
    allocate(Vec::new(), template::frame(), opening::Stage::Framed { sheet })
}

/// ページの写し `page` のひな形の大きさ (cx と cy の 4 バイト)。
fn extent_of(state: &mut Sheets<'_>, page: u32) -> Result<u32, Halt> {
    let [_, _, _, pointer, ..] = super::page_fields(&mut state.guest, page)?;
    let [size] = words::<1>(&mut state.guest, pointer.wrapping_add(14))?;
    Ok(size)
}
