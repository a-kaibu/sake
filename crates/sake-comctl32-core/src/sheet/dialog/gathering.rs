//! 開く前にページのハンドルを揃える: PSH_PROPSHEETPAGE の構造体の並びからはページを作り、シートの大きさを決める。

use sake_winapi::encoding::Encoding;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::messages::{PSH_HASHELP, PSH_NOCONTEXTHELP, PSP_DLGINDIRECT, PSP_HASHELP, PSP_USECALLBACK, PSP_USETITLE, RT_DIALOG, PSP_PREMATURE, PSP_USEREFPARENT, PSP_USEHICON};
use super::{Export, Procedure, Sheet, Sheets, Told, allocate, call, handles, opening, pagelist, paging, refused, value, words};
use crate::cases::Comctl32Case;
use crate::sheet::{PSP_USEICONID, layout, template};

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
    pub encoding: Encoding,
    /// hwndParent。持ち主が無ければ 0。
    pub parent: u32,
    /// dwFlags。
    pub options: u32,
    /// PSH_USEHICON か PSH_USEICONID のアイコン。指定が無ければ 0。
    pub icon: u32,
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 作るページのハンドルを並べるブロックを取った。
    Listed { given: Given },
    /// `at` の PROPSHEETPAGE の `index` 番目のページを作った。
    Made { given: Given, block: u32, index: u32, at: u32 },
    /// ひな形の番地と大きさを並べるブロックを取った。
    Templated { given: Given, owned: u32 },
    /// 資源のひな形の FindResource が戻った。
    Found { wanted: Wanted, instance: u32 },
    /// その SizeofResource が戻った。`found` は FindResource の答え。
    Measured { wanted: Wanted, instance: u32, found: u32 },
    /// その LoadResource が戻った。
    Loaded { wanted: Wanted, size: u32 },
    /// 資源のひな形の写しのブロックを取った。
    Copied { wanted: Wanted },
}

/// 資源のひな形を探しているページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Wanted {
    /// 開く前の `index` 番目のページ。
    Opening { place: Place, index: u32 },
    /// 開いた後に足すページ。
    Adding(pagelist::Pending),
}

/// ひな形を探している途中のシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Place {
    /// 開くのに使う欄。
    pub given: Given,
    /// 閉じる時に返すハンドルの並び。
    pub owned: u32,
    /// ひな形の番地と大きさの並び。
    pub block: u32,
    /// 資源のひな形のページがあったか。
    pub resources: bool,
    /// PSP_HASHELP のページがあるか。
    pub helped: bool,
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
        Stage::Templated { given, owned } => locate(state, Place { given, owned, block: result, resources: false, helped: false }, 0),
        Stage::Found { wanted, instance } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            call(Export::SizeofResource, vec![instance, result], Stage::Measured { wanted, instance, found: result })
        }
        Stage::Measured { wanted, instance, found } => call(Export::LoadResource, vec![instance, found], Stage::Loaded { wanted, size: result }),
        Stage::Loaded { wanted, size } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            // 資源は書けないので、写しを作って様式を書き換えて使う。
            let mut copy = state.guest.read_vec(Va::new(result), sake_num::host_len(size)).map_err(|_| refused(Comctl32Case::SheetPageShape))?;
            template::restyle(&mut copy).ok_or_else(|| refused(Comctl32Case::SheetPageShape))?;
            allocate(Vec::new(), copy, Stage::Copied { wanted })
        }
        Stage::Copied { wanted: Wanted::Opening { place, index } } => {
            record(state, place.block, index, result, true)?;
            locate(state, place, index.saturating_add(1))
        }
        Stage::Copied { wanted: Wanted::Adding(pending) } => pagelist::placed(state, pending, result, true),
    }
}

/// `wanted` のページの資源のひな形 (`instance` の資源 `pointer`) を FindResource から引く。
///
/// # 契約
/// - 後: FindResource @test(sake::guests sheetres::the_default_host_matches_windows)
pub(super) fn load(encoding: Encoding, instance: u32, pointer: u32, wanted: Wanted) -> Procedure {
    call(Export::FindResource { encoding }, vec![instance, pointer, RT_DIALOG], Stage::Found { wanted, instance })
}

/// `at` の PROPSHEETPAGE のページを作る。
fn make(given: Given, block: u32, index: u32, at: u32) -> Procedure {
    call(Export::CreatePage { encoding: given.encoding }, vec![at], Stage::Made { given, block, index, at })
}

/// ハンドルの並びの揃ったシートのページを確かめて、ひな形の番地と大きさを並べるブロックを取る。`owned` は閉じる時に返す並びのブロック。
///
/// # 契約
/// - 拒む: 知らないページと、A と W の違うページ
/// - 後: ページの数の 8 バイトずつのブロックを取る @test(sake::guests sheetres::the_default_host_matches_windows)
pub(super) fn framed(state: &mut Sheets<'_>, given: Given, owned: u32) -> Procedure {
    for handle in handles(&mut state.guest, given.list, given.pages)? {
        let encoding = state.pages.get(&handle).ok_or_else(|| refused(Comctl32Case::UnknownPage))?.encoding();
        if encoding != given.encoding {
            return Err(refused(Comctl32Case::MixedPages));
        }
    }
    let zeros = vec![0; sake_num::host_len(given.pages.saturating_mul(8))];
    allocate(Vec::new(), zeros, Stage::Templated { given, owned })
}

/// `index` 番目のページのひな形を探す。資源のひな形は FindResource から引き、終われば [`sized`]。
///
/// # 契約
/// - 拒む: PSP_DLGINDIRECT・PSP_USETITLE・PSP_USECALLBACK・PSP_HASHELP・PSP_USEREFPARENT・PSP_PREMATURE・PSP_USEHICON・PSP_USEICONID の他の旗
/// - 後: FindResource か次のページ @test(sake::guests sheetres::the_default_host_matches_windows)
fn locate(state: &mut Sheets<'_>, place: Place, index: u32) -> Procedure {
    let mut index = index;
    let mut place = place;
    while index < place.given.pages {
        let all = handles(&mut state.guest, place.given.list, place.given.pages)?;
        let (_, [_, flags, instance, pointer, ..]) = paging::page_at(state, &all, index)?;
        if flags & !(PSP_DLGINDIRECT | PSP_USETITLE | PSP_USECALLBACK | PSP_HASHELP | PSP_USEREFPARENT | PSP_PREMATURE | PSP_USEHICON | PSP_USEICONID) != 0 {
            return Err(refused(Comctl32Case::SheetPageShape));
        }
        place.helped |= flags & PSP_HASHELP != 0;
        if flags & PSP_DLGINDIRECT == 0 {
            place.resources = true;
            return load(place.given.encoding, instance, pointer, Wanted::Opening { place, index });
        }
        record(state, place.block, index, pointer, false)?;
        index = index.saturating_add(1);
    }
    sized(state, place)
}

/// `index` 番目のページのひな形の番地と、閉じる時に返す写しかを並びに置く。
fn record(state: &mut Sheets<'_>, block: u32, index: u32, address: u32, copied: bool) -> Result<(), Halt> {
    let at = block.wrapping_add(index.wrapping_mul(8));
    state.guest.write(Va::new(at), &super::bytes_of(&[address, u32::from(copied)])).map_err(|_| refused(Comctl32Case::OutOfHeap))
}

/// 全てのページのひな形が分かったので、シートの大きさを決めて、枠のひな形を置く。
///
/// # 契約
/// - 拒む: 読めないひな形
/// - 後: 枠のひな形のブロックを取る @test(sake::guests sheetpages::the_default_host_matches_windows)
fn sized(state: &mut Sheets<'_>, Place { given, owned, block, resources, helped }: Place) -> Procedure {
    let Given { instance, caption, callback, list, pages, start: _, apply, encoding, parent, options, icon } = given;
    let help = helped || options & PSH_HASHELP != 0;
    let start = super::starting::index(state, given, block)?;
    // シートの大きさは全てのページの大きい方の幅と高さで決まる (guest/sheetpages.golden の wider second)。
    let size = paging::extent(state, block, start)?;
    let mut largest = size;
    for index in 0..pages {
        largest = layout::Units(largest).covering(layout::Units(paging::extent(state, block, index)?)).0;
    }
    let larger = if largest == size { 0 } else { largest };
    let all = handles(&mut state.guest, list, pages)?;
    let (page, _) = paging::page_at(state, &all, start)?;
    let sheet = Sheet { instance, caption, callback, page, list, pages, start, larger, encoding, apply, owned, templates: block, resources, parent, options, help, icon, images: 0, dropped: None };
    let frame = if sheet.wizard() { template::wizard() } else { template::frame(options & PSH_NOCONTEXTHELP == 0) };
    allocate(Vec::new(), frame, opening::Stage::Framed { sheet })
}
