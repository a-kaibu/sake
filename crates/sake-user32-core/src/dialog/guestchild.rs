//! テンプレートのゲストのクラスの項目の子を作る手順の計算 (Windows 実機 guest/dlgownclass.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::{CodePage, ansi};
use sake_winapi::args::Hwnd;

use crate::cases::User32Case;
use crate::dialog::end::Session;
use crate::dialog::layout::WS_EX_NOPARENTNOTIFY;
use crate::restyle::WS_CHILD;
use crate::template::Styles;
use crate::window::Family;

/// DLGC_DEFPUSHBUTTON。
const DLGC_DEFPUSHBUTTON: u32 = 0x0010;

/// 項目の様式で子を作るときの様式: WS_CHILD と WS_EX_NOPARENTNOTIFY を足す。
///
/// # 契約
/// - 後: 元の印は残り、WS_CHILD と WS_EX_NOPARENTNOTIFY を足す @test(a_child_keeps_its_bits)
#[must_use]
pub const fn made(Styles { style, ex_style }: Styles) -> Styles {
    Styles { style: style | WS_CHILD, ex_style: ex_style | WS_EX_NOPARENTNOTIFY }
}

/// 作成の手続きへ渡す文字列 `units` を、`encoding` が W なら UTF-16、そうでなければ ANSI の終わりの 0 付きのバイトにする。
///
/// # 契約
/// - 拒む: ANSI にできない文字なら `DialogTextNotAnsi`
/// - 後: 終わりの 0 (UTF-16 は 2 バイト) の付いた文字列 @test(a_text_ends_with_its_terminator)
pub fn terminated(units: &[u16], encoding: Encoding, code_page: CodePage) -> Result<Vec<u8>, User32Case> {
    if encoding == Encoding::Wide {
        return Ok(units.iter().chain(core::iter::once(&0)).flat_map(|unit| unit.to_le_bytes()).collect());
    }
    let mut bytes = ansi(units, code_page).ok_or(User32Case::DialogTextNotAnsi)?;
    bytes.push(0);
    Ok(bytes)
}

/// 作り終えた子 `child` の WM_GETDLGCODE の答え `code` を受けて、DLGC_DEFPUSHBUTTON ならダイアログ `hwnd` の既定の押しボタンにする。
///
/// # 契約
/// - 拒む: 既定の押しボタンがもうあれば `UnmeasuredDialogStyle`。`child` が直の子でないか、ダイアログでなければ `DialogDestroyedWhileCreating`
/// - 後: 上の通り。DLGC_DEFPUSHBUTTON でなければ何も変えない @test(a_default_button_is_taken_once)
pub fn default_by_code(session: &mut impl Session, hwnd: Hwnd, child: Hwnd, code: u32) -> Result<(), User32Case> {
    if code & DLGC_DEFPUSHBUTTON == 0 {
        return Ok(());
    }
    let destroyed = User32Case::DialogDestroyedWhileCreating;
    let Some(Family::Child { id, .. }) = session.windows().get(&child).map(|window| window.family) else {
        return Err(destroyed);
    };
    let modal = session.modal_mut(hwnd).ok_or(destroyed)?;
    if modal.def_chosen {
        return Err(User32Case::UnmeasuredDialogStyle);
    }
    (modal.def_id, modal.def_chosen) = (id, true);
    Ok(())
}
