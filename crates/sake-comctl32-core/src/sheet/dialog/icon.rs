//! ヘッダーのアイコン (PSH_USEHICON・PSH_USEICONID) を、シートの小さいアイコンにする。

use sake_save::Save;

use super::messages::{ICON_SMALL, IMAGE_ICON, LR_SHARED, PSH_USEICONID, SMALL_ICON, WM_SETICON};
use super::{Export, Procedure, Sheet, Sheets, Told, call, opening, value};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 番号のアイコンの LoadImage が戻った。
    Loaded { sheet: Sheet, hwnd: u32 },
    /// WM_SETICON が戻った。
    Placed { sheet: Sheet, hwnd: u32 },
}

/// シート `hwnd` のアイコンを置いてから題名を付ける。PSH_USEICONID のアイコンは hInstance の資源から
/// 16x16 の共有のアイコンとして読む (シートは壊さない)。
///
/// # 契約
/// - 後: LoadImage か WM_SETICON か、題名 @test(sake::guests sheeticon::the_default_host_matches_windows)
pub(super) fn set(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32) -> Procedure {
    if sheet.icon == 0 {
        return opening::title(state, sheet, hwnd);
    }
    if sheet.options & PSH_USEICONID != 0 {
        let args = vec![sheet.instance, sheet.icon, IMAGE_ICON, SMALL_ICON, SMALL_ICON, LR_SHARED];
        return call(Export::LoadImage { encoding: sheet.encoding }, args, Stage::Loaded { sheet, hwnd });
    }
    place(sheet, hwnd, sheet.icon)
}

/// 呼んだ関数が戻った後の `stage` を続ける。読めないアイコンは置かない (guest/sheeticon.golden の sheet stock name)。
///
/// # 契約
/// - 拒む: 値の無い答え
/// - 後: WM_SETICON か題名 @test(sake::guests sheeticon::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    match stage {
        Stage::Loaded { sheet, hwnd } if result != 0 => place(sheet, hwnd, result),
        Stage::Loaded { sheet, hwnd } | Stage::Placed { sheet, hwnd } => opening::title(state, sheet, hwnd),
    }
}

/// アイコン `icon` をシートの小さいアイコンにする。
fn place(sheet: Sheet, hwnd: u32, icon: u32) -> Procedure {
    call(Export::Send, vec![hwnd, WM_SETICON, ICON_SMALL, icon], Stage::Placed { sheet, hwnd })
}
