//! メニューの行そのものへの InsertMenuItemA は、並べ方を Windows 実機で測っていないので扱わない (sake だけの手順)。
//! 実機と比べる手順は sake::guests insertmenu が確かめる。

use sake::end::{End, Unsupported};
use sake::run::{Arguments, Options, Program};
use sake::win::cases::{Case, User32Case};
use sake_host_fake::Behavior;
use sake_testkit::INSERTMENU;
use sake_wasm::dispatch::Limits;

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

#[test]
fn inserting_into_the_menu_bar_itself_stops() {
    let program = Program::exe(INSERTMENU).with_arguments(Arguments::new("b").unwrap());
    let (outcome, seen, _) = translate::same(program, Behavior::default(), Options::default(), Limits::DEFAULT);
    assert_eq!(outcome.end, End::Unsupported(Unsupported::Api { api: "InsertMenuItemA", case: Case::User32(User32Case::InsertIntoMenuBar) }));
    assert_eq!(String::from_utf8_lossy(&seen.stdout), "class.ok=0x00000001\r\nwindow.ok=0x00000001\r\n");
}
