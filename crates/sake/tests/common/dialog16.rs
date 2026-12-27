//! 16 ビットのダイアログを出す試験の共通の手順。機械のフォントを持つホストで走らせる。

use super::machine_fonts;
use sake::end::End;
use sake::run::{CodePage, Options};
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::ne::{Label, Program, Word};
use sake_windows::Run;

/// 機械のフォントを持つホスト `host` で `program` を走らせた終わり方。
pub fn on_machine_fonts(program: Program, mut host: FakeHost) -> Result<End, String> {
    let exe = program.build().ok_or_else(|| "組めないプログラム".to_owned())?;
    let options = Options { code_page: CodePage::Western, step_limit: 20_000_000, ..Options::default() };
    machine_fonts::with_machine_fonts(|fonts| Ok(host.run(sake::run::Program::exe(&exe).with_fonts(fonts), options).end))
}

/// 資源の名前が位置 `name` の文字列の雛形のダイアログを手続き `procedure` の DialogBox で出し、EndDialog の値 7 が返って
/// 終わることを確かめる。
pub fn returns_seven(mut program: Program, procedure: Label, name: u16) {
    let [address] = program.rooms([4]);
    program.put_label(address, procedure);
    // PUSH DS (実体)
    program.raw(&[0x1E]);
    program.push_far(name);
    program.push(0);
    program.push_far_at(address);
    program.call("USER", "DIALOGBOX");
    program.expect(Word::Ax, 7);
    program.exit(0);
    assert_eq!(on_machine_fonts(program, FakeHost::new(Behavior::default())), Ok(End::Exited { code: 0, exception: None }));
}
