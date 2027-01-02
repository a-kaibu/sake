//! 一覧が親へ送る知らせの中身を、状態から作る ([`sake_user32_core::listview::notice`])。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake_user32_core::listview::notice::{self, Ask, Note, Sender};

use super::API;
use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;

/// 知らせを送る一覧。
fn sender(user: &User, hwnd: Hwnd) -> Result<Sender<'_>, End> {
    let Some(Inherited::List(list)) = user.inherited.get(&hwnd) else {
        return Err(unsupported(API, User32Case::DerivedControlState));
    };
    Ok(Sender { hwnd: hwnd.0, id: list.id, encoding: list.encoding, rows: &list.rows })
}

/// NMLISTVIEW などの中身。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウか、知らせる項目が無ければ `End`
/// - 後: [`notice::bytes`] @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn note_bytes(user: &User, hwnd: Hwnd, note: Note) -> Result<Vec<u8>, End> {
    notice::bytes(&sender(user, hwnd)?, note).ok_or(sake::win::state("知らせる項目が無い"))
}

/// NMLVDISPINFO の中身。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウか、項目が無ければ `End`
/// - 後: [`notice::ask_bytes`] @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn ask_bytes(user: &User, hwnd: Hwnd, ask: Ask) -> Result<Vec<u8>, End> {
    notice::ask_bytes(&sender(user, hwnd)?, ask).ok_or(sake::win::state("問う項目が無い"))
}
