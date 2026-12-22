//! メニューの行そのものへの InsertMenuItemA は、行を並べ直さずに足して TRUE で、最後のエラーを変えない (足した後の行の並べ方は
//! sake::guests formbar が Windows の答えと比べる)。実機と比べる手順は sake::guests insertmenu が確かめる。

use sake::end::End;
use sake::run::{Arguments, Options, Program};
use sake_host_fake::Behavior;
use sake_testkit::INSERTMENU;
use sake_wasm::dispatch::Limits;

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

#[test]
fn inserting_into_the_menu_bar_itself_succeeds() {
    let program = Program::exe(INSERTMENU).with_arguments(Arguments::new("b").unwrap());
    let (outcome, seen, _) = translate::same(program, Behavior::default(), Options::default(), Limits::DEFAULT);
    assert_eq!(outcome.end, End::Exited { code: 46, exception: None });
    assert_eq!(String::from_utf8_lossy(&seen.stdout), "class.ok=0x00000001\r\nwindow.ok=0x00000001\r\nbar=0x00000001 error=0x000004d2\r\n");
}
