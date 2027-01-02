//! ページのアイコン (PSP_USEHICON・PSP_USEICONID) を並べた画像の並びを作り、タブの見出しの像にする。

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use super::messages::{IMAGE_ICON, LR_SHARED, PAGE_ICONS, PSP_USEHICON, SMALL_ICON, TCM_SETIMAGELIST};
use super::{Export, Procedure, Returns, Sheet, Target, Told, allocate, call, call_after, opening, paging, refused, value};
use crate::cases::Comctl32Case;
use crate::sheet::PSP_USEICONID;
use crate::sheet::template::TAB_ID;

/// ImageList_ReplaceIcon の、末尾に足す番号。
const APPEND: u32 = u32::MAX;
/// ImageList_ReplaceIcon の、足せなかった答え (-1)。
const NO_IMAGE: u32 = u32::MAX;

/// 見出しを足している途中のページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// シート。
    pub sheet: Sheet,
    /// シートのウィンドウ。
    pub hwnd: u32,
    /// ページの番号。
    pub index: u32,
    /// TCITEMW を使うか。
    pub encoding: Encoding,
    /// 見出しの文字。
    pub title: u32,
}

/// 並びに足すアイコン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// HICON。
    pub icon: u32,
    /// 足した後で壊すか (PSP_USEHICON のアイコンは comctl32 が壊す。guest/sheetpageicon.golden の both pages)。
    pub owned: bool,
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 番号のアイコンの LoadImage が戻った。
    Loaded { pending: Pending },
    /// ImageList_Create が戻った。
    Made { pending: Pending, picture: Picture },
    /// タブの TCM_SETIMAGELIST が戻った。
    Listed { pending: Pending, picture: Picture },
    /// ImageList_ReplaceIcon が戻った。
    Added { pending: Pending, picture: Picture },
    /// DestroyIcon が戻った。`image` は像の番号。
    Destroyed { pending: Pending, image: u32 },
}

/// ページの旗 `flags` と hIcon か pszIcon の欄 `icon` から、見出しを足し始める。`free` は先に返すブロック。
///
/// # 契約
/// - 拒む: 両方の旗、ウィザードのアイコン、NULL の HICON
/// - 後: アイコンを持たないページは TCITEM のブロック、他は LoadImage か画像の並びへの追加
///   @test(sake::guests sheetpageicon::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn begin(free: Returns, pending: Pending, flags: u32, icon: u32) -> Procedure {
    let given = flags & (PSP_USEHICON | PSP_USEICONID);
    if given == 0 {
        return titled(free, pending, None);
    }
    if pending.sheet.wizard() || given == PSP_USEHICON | PSP_USEICONID {
        return Err(refused(Comctl32Case::SheetPageShape));
    }
    if given == PSP_USEICONID {
        // 読むのは 16x16 の共有のアイコン (壊さない)。
        let args = vec![pending.sheet.instance, icon, IMAGE_ICON, SMALL_ICON, SMALL_ICON, LR_SHARED];
        return call_after(free, Target::Export(Export::LoadImage { encoding: pending.sheet.encoding }), args, Stage::Loaded { pending }.into());
    }
    if icon == 0 {
        return Err(refused(Comctl32Case::SheetPageShape));
    }
    listed(free, pending, Picture { icon, owned: true })
}

/// 呼んだ関数が戻った後の `stage` を続ける。読めない資源のアイコンと足せないアイコンの見出しは像を持たない
/// (guest/sheetpageicon.golden の page missing name と both pages)。
///
/// # 契約
/// - 拒む: 値の無い答えと、作れない画像の並び
/// - 後: 次の呼び出し @test(sake::guests sheetpageicon::the_default_host_matches_windows)
pub(super) fn resumed(stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    match stage {
        Stage::Loaded { pending } if result == 0 => titled(Returns::new(), pending, None),
        Stage::Loaded { pending } => listed(Returns::new(), pending, Picture { icon: result, owned: false }),
        Stage::Made { pending, picture } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetPageShape));
            }
            let pending = Pending { sheet: Sheet { images: result, ..pending.sheet }, ..pending };
            let args = vec![pending.hwnd, TAB_ID, TCM_SETIMAGELIST, 0, result];
            call(Export::SendItem { encoding: pending.encoding }, args, Stage::Listed { pending, picture })
        }
        Stage::Listed { pending, picture } => add(Returns::new(), pending, picture),
        Stage::Added { pending, picture } => {
            let image = (result != NO_IMAGE).then_some(result);
            if picture.owned {
                return call(Export::DestroyIcon, vec![picture.icon], Stage::Destroyed { pending, image: result });
            }
            titled(Returns::new(), pending, image)
        }
        Stage::Destroyed { pending, image } => titled(Returns::new(), pending, (image != NO_IMAGE).then_some(image)),
    }
}

/// 画像の並びがまだ無ければ作り、あれば足す。
fn listed(free: Returns, pending: Pending, picture: Picture) -> Procedure {
    if pending.sheet.images != 0 {
        return add(free, pending, picture);
    }
    let args = vec![SMALL_ICON, SMALL_ICON, PAGE_ICONS, 0, 1];
    call_after(free, Target::Export(Export::ImageListCreate), args, Stage::Made { pending, picture }.into())
}

fn add(free: Returns, pending: Pending, picture: Picture) -> Procedure {
    let args = vec![pending.sheet.images, APPEND, picture.icon];
    call_after(free, Target::Export(Export::ImageListAdd), args, Stage::Added { pending, picture }.into())
}

/// 見出しの TCITEM を置く。
fn titled(free: Returns, Pending { sheet, hwnd, index, encoding, title }: Pending, image: Option<u32>) -> Procedure {
    allocate(free, paging::item(title, image), opening::Stage::Itemized { sheet, hwnd, index, encoding })
}
