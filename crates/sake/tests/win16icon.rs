//! 16 ビットのプログラムのアイコンの Static (SS_ICON): 資源の番号を書いた項目と、STM_SETICON・STM_GETICON の番号。ハンドルを答えるメッセージ。

use self::dialog16::returns_seven;
use sake_testkit::ne::{Program, Word};

#[path = "common/dialog16.rs"]
mod dialog16;
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

/// ダイアログの手続きのウィンドウの引数の、BP からの位置。
const HWND: u8 = 14;
/// 項目の番号。
const PICTURE: u16 = 100;
/// 16 ビットの STM_SETICON。
const SET_ICON: u16 = 0x0400;
/// 16 ビットの STM_GETICON。
const GET_ICON: u16 = 0x0401;

/// 32x32 の 16 色のアイコンの像 (BITMAPINFOHEADER、色の表、色、透明の印)。
fn image() -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [40_u32, 32, 64] {
        bytes.extend(value.to_le_bytes());
    }
    for value in [1_u16, 4] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.resize(40 + 16 * 4 + 32 * 16 + 32 * 4, 0);
    bytes
}

/// 像 `id` 一つのアイコンの組。
fn group(id: u16, length: u32) -> Vec<u8> {
    let mut bytes = vec![0, 0, 1, 0, 1, 0, 32, 32, 16, 0, 1, 0, 4, 0];
    bytes.extend(length.to_le_bytes());
    bytes.extend(id.to_le_bytes());
    bytes
}

/// "#3" のアイコンの項目と、WS_TABSTOP のボタンのあるダイアログの雛形。
fn template() -> Vec<u8> {
    let mut bytes = 0x80C8_00C0_u32.to_le_bytes().to_vec();
    bytes.push(2);
    for value in [0_u16, 0, 100, 50] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(b"\0\0D\0\x08\0Microsoft Sans Serif\0");
    for value in [10_u16, 10, 20, 20, PICTURE] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(0x5000_0003_u32.to_le_bytes());
    bytes.extend(b"\x82#3\0\0");
    for value in [30_u16, 30, 40, 14, 1] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(0x5001_0001_u32.to_le_bytes());
    bytes.extend(b"\x80OK\0\0");
    bytes
}

/// 項目にメッセージ `message` を wParam が位置 `word` の語 (無ければ 0) で送る。
fn send(program: &mut Program, message: u16, word: Option<u16>) {
    program.push_argument(HWND);
    program.push(PICTURE);
    program.push(message);
    match word {
        Some(at) => program.push_at(at),
        None => program.push(0),
    }
    program.push_long(0);
    program.call("USER", "SENDDLGITEMMESSAGE");
}

/// ハンドルを答えるメッセージ (WM_GETFONT、WM_SETICON、WM_GETICON) の答えが、渡した 16 ビットの番号のまま返ることを確かめる。
fn handles_come_back_narrow(program: &mut Program, icon: u16) {
    let font = program.room(2);
    // SYSTEM_FONT
    program.push(13);
    program.call("GDI", "GETSTOCKOBJECT");
    program.store(Word::Ax, font);
    // WM_SETFONT、WM_GETFONT を OK のボタンへ。
    for (message, word) in [(0x0030, Some(font)), (0x0031, None)] {
        program.push_argument(HWND);
        program.push(1);
        program.push(message);
        match word {
            Some(at) => program.push_at(at),
            None => program.push(0),
        }
        program.push_long(0);
        program.call("USER", "SENDDLGITEMMESSAGE");
    }
    program.expect_same(Word::Ax, font);
    program.expect(Word::Dx, 0);
    // WM_SETICON (ICON_BIG) の後の WM_GETICON。
    program.push_argument(HWND);
    program.push(0x0080);
    program.push(1);
    program.push(0);
    program.push_at(icon);
    program.call("USER", "SENDMESSAGE");
    program.push_argument(HWND);
    program.push(0x007F);
    program.push(1);
    program.push_long(0);
    program.call("USER", "SENDMESSAGE");
    program.expect_same(Word::Ax, icon);
    program.expect(Word::Dx, 0);
}

#[test]
fn a_sixteen_bit_program_swaps_a_static_icon() {
    let mut program = Program::task();
    let picture = image();
    program.resource(3, Ok(1), &picture);
    program.resource(14, Ok(3), &group(1, u32::try_from(picture.len()).expect("像の大きさ")));
    program.resource(5, Err("DLG"), &template());
    let (procedure, start) = (program.label(), program.label());
    let icon = program.room(2);
    program.jump(start);
    program.place(procedure);
    program.enter_procedure();
    let other = program.label();
    program.unless_message(0x0110, other);
    // PUSH DS (実体)
    program.raw(&[0x1E]);
    program.push_long(3);
    program.call("USER", "LOADICON");
    program.store(Word::Ax, icon);
    // 雛形の "#3" は資源の番号 3 のアイコンで、読み込んだものと同じ番号。
    send(&mut program, GET_ICON, None);
    program.expect_same(Word::Ax, icon);
    send(&mut program, SET_ICON, Some(icon));
    program.expect_same(Word::Ax, icon);
    send(&mut program, GET_ICON, None);
    program.expect_same(Word::Ax, icon);
    handles_come_back_narrow(&mut program, icon);
    program.push_argument(HWND);
    program.push(7);
    program.call("USER", "ENDDIALOG");
    program.raw(&[0xB8, 1, 0]);
    program.leave_procedure();
    program.place(other);
    // XOR AX, AX
    program.raw(&[0x33, 0xC0]);
    program.leave_procedure();
    program.place(start);
    let name = program.data(b"Dlg\0");
    returns_seven(program, procedure, name);
}
