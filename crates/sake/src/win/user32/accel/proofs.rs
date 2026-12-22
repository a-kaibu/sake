//! アクセラレータの行の合い方の性質。送るメッセージの順は guest/translateaccel.c の縦断試験。

use super::{FVIRTKEY, Input, MODIFIERS, Row, matching};

/// 任意の行。
fn any_row() -> Row {
    Row { flags: kani::any(), key: kani::any(), cmd: kani::any() }
}

/// 合う行は、修飾の無い、メッセージの種類とキーの等しい最初の行。先に種類だけが違う同じキーの行があれば止まり、どちらも無ければ合わない。
/// 任意の二行と任意の入力。
#[kani::proof]
#[kani::unwind(4)]
fn user_accelerator_first_match() {
    let rows = [any_row(), any_row()];
    let value: u32 = kani::any();
    let typed: bool = kani::any();
    let input = if typed { Input::Char(value) } else { Input::Virtual(value) };
    let same_key = |row: &Row| row.flags & MODIFIERS == 0 && u32::from(row.key) == value;
    let found = if same_key(&rows[0]) { Some(rows[0]) } else if same_key(&rows[1]) { Some(rows[1]) } else { None };
    match (matching(&rows, input), found) {
        (Ok(cmd), Some(row)) => assert!((row.flags & FVIRTKEY != 0) != typed && cmd == Some(row.cmd)),
        (Err(_), Some(row)) => assert!((row.flags & FVIRTKEY != 0) == typed),
        (Ok(cmd), None) => assert!(cmd.is_none()),
        (Err(_), None) => assert!(false),
    }
}
