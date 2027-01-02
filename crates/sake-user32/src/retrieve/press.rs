//! 子を押したときの、先祖への WM_PARENTNOTIFY。

use sake::end::End;
use sake::win::state;

use crate::child::WM_PARENTNOTIFY;
use crate::input::{WS_EX_NOPARENTNOTIFY, point_lparam};
use crate::seq::{Step, Words};
use crate::{Hwnd, Point, User};

/// 点 `pt` (画面の座標) で子 `hwnd` を `message` で押したことを、先祖の全てへ内側から順に、受ける窓のクライアントの点で知らせる段。
/// 押した窓が WS_EX_NOPARENTNOTIFY なら知らせない (間の窓の指定は止めない。Windows 実機 guest/nestpush.golden)。
///
/// # 契約
/// - 拒む: 宛先か先祖が無ければ内部の不変条件の違反
/// - 後: 上の順の段 @test(sake::guests nestpush::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows)
pub(super) fn steps(user: &User, hwnd: Hwnd, message: u32, pt: Point) -> Result<Vec<Step>, End> {
    let missing = || state("押したウィンドウの先祖が無い");
    let quiet = user.window(hwnd.0).ok_or(missing())?.ex_style & WS_EX_NOPARENTNOTIFY != 0;
    let mut told = Vec::new();
    let mut at = hwnd;
    while !quiet && let Some(parent) = user.parent_of(at) {
        let origin = user.window(parent.0).ok_or(missing())?.client();
        told.push(Step::tell(parent, Words { message: WM_PARENTNOTIFY, wparam: message, lparam: point_lparam(origin.to_client(pt)) }));
        at = parent;
    }
    Ok(told)
}
