//! クリップボードの形式の選び方と終わりの 0 の性質。変換の中身と順は guest/clipboard.c・clipboard2.c の縦断試験。

use super::board::{PlacedBlock, Board, Data, Format, may_open, missing_texts};
use super::text::{TextFormat, source, terminate};
use crate::win::user32::Hwnd;

/// 任意の文字の形式。
fn any_text() -> TextFormat {
    match kani::any::<u8>() % 3 {
        0 => TextFormat::Ansi,
        1 => TextFormat::Oem,
        _ => TextFormat::Wide,
    }
}

/// 任意のプロセスの任意の手。
fn any_block() -> PlacedBlock {
    PlacedBlock::new(kani::any(), kani::any())
}

/// 手は置いたプロセスの中でだけ取り出せる。任意のプロセスと手。
#[kani::proof]
#[kani::unwind(1)]
fn clipboard_handles_stay_in_their_process() {
    let (pid, handle, other): (u32, u32, u32) = kani::any();
    assert!(PlacedBlock::new(pid, handle).within(other) == if other == pid { Some(handle) } else { None });
}

/// 形式の番号と文字の形式は互いに逆。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn clipboard_text_formats_round_trip() {
    let text = any_text();
    assert!(TextFormat::of(text.format()) == Some(text));
    let format = Format(kani::any());
    if let Some(text) = TextFormat::of(format) {
        assert!(text.format() == format);
    }
}

/// 閉じるときに足す形式は、在る形式と重ならず、在る形式と合わせて三つ全てになる。一つも無ければ足さない。
#[kani::proof]
#[kani::unwind(4)]
fn clipboard_adds_the_missing_text_formats() {
    let present: [bool; 3] = kani::any();
    let [ansi, oem, wide] = present;
    let added = missing_texts(ansi, oem, wide);
    let order = [TextFormat::Ansi, TextFormat::Oem, TextFormat::Wide];
    for at in 0..3 {
        let wanted = (ansi || oem || wide) && !present[at];
        assert!(added[at] == if wanted { Some(order[at]) } else { None });
    }
}

/// 作る元は置いた別の形式で、置いた別の形式が在れば必ず選ぶ。
#[kani::proof]
#[kani::unwind(1)]
fn clipboard_sources_are_placed() {
    let wanted = any_text();
    let (ansi, oem, wide): (bool, bool, bool) = kani::any();
    let placed = |format| match format {
        TextFormat::Ansi => ansi,
        TextFormat::Oem => oem,
        TextFormat::Wide => wide,
    };
    match source(wanted, ansi, oem, wide) {
        Some(found) => assert!(found.to == wanted && found.from != wanted && placed(found.from)),
        None => {
            let other = any_text();
            assert!(other == wanted || !placed(other));
        }
    }
}

/// 終わりの字は 0 になり、前のバイトは変わらない。5 バイトまでの任意の中身。
#[kani::proof]
#[kani::unwind(7)]
fn clipboard_text_is_terminated() {
    let before: [u8; 5] = kani::any();
    let len: usize = kani::any_where(|len| *len <= 5);
    let format = any_text();
    let mut bytes = before;
    terminate(&mut bytes[..len], format);
    let at: usize = kani::any_where(|at| *at < 5);
    if at < len && at + format.unit() >= len {
        assert!(bytes[at] == 0);
    } else {
        assert!(bytes[at] == before[at]);
    }
}

/// 開けるのは、誰も開いていないときと、同じスレッドが同じ窓で開いているときだけ。任意の二つの窓 (NULL を含む)。
#[kani::proof]
#[kani::unwind(1)]
fn clipboard_opens_for_one_window() {
    let (first, second): (Option<u32>, Option<u32>) = kani::any();
    let same_thread: bool = kani::any();
    assert!(may_open(None, second.map(Hwnd)));
    assert!(may_open(Some((same_thread, first.map(Hwnd))), second.map(Hwnd)) == (same_thread && first == second));
}

/// 違う二つの形式を置くと、置いた順に数え上げられ、置くたびに通し番号が一つ進む。任意の違う二つの形式と任意の問い。
#[kani::proof]
#[kani::unwind(4)]
fn clipboard_places_in_order() {
    let (first, second, other): (u32, u32, u32) = kani::any();
    let (left, right) = (any_block(), any_block());
    kani::assume(first != 0 && second != 0 && first != second);
    let mut board = Board::default();
    assert!(board.place(Format(first), Data::Placed(left)).is_none());
    assert!(board.place(Format(second), Data::Placed(right)).is_none());
    assert!(board.sequence() == 2 && board.count() == 2);
    assert!(board.data(Format(other)).is_some() == (other == first || other == second));
    assert!(board.following(Format(0)) == Some(Format(first)));
    assert!(board.following(Format(first)) == Some(Format(second)));
    assert!(board.following(Format(second)).is_none());
}

/// 同じ形式を置き直すと数は増えず、前の手が (同じ手でなければ) 返る。任意の形式と二つの手。
#[kani::proof]
#[kani::unwind(3)]
fn clipboard_replaces_the_same_format() {
    let format: u32 = kani::any();
    let (left, right) = (any_block(), any_block());
    let mut board = Board::default();
    assert!(board.place(Format(format), Data::Placed(left)).is_none());
    assert!(board.place(Format(format), Data::Placed(right)) == if left == right { None } else { Some(left) });
    assert!(board.sequence() == 2 && board.count() == 1);
    assert!(board.data(Format(format)) == Some(Data::Placed(right)));
}

/// 空にすると置いた手を返し、形式も持ち主 (開いていないとき) も残らず、通し番号が一つ進む。任意の形式と手。
#[kani::proof]
#[kani::unwind(3)]
fn clipboard_empties() {
    let format: u32 = kani::any();
    let handle = any_block();
    let mut board = Board::default();
    assert!(board.place(Format(format), Data::Placed(handle)).is_none());
    let freed = board.empty();
    assert!(freed.len() == 1 && freed[0] == handle);
    assert!(board.count() == 0 && board.sequence() == 2 && board.owner().is_none() && board.open_window().is_none());
}

/// 知らせる窓は一度だけ足せ、足した窓だけを外せる。任意の二つの窓。
#[kani::proof]
#[kani::unwind(4)]
fn clipboard_listeners_are_a_set() {
    let (first, second): (u32, u32) = kani::any();
    let mut board = Board::default();
    assert!(!board.ignore(Hwnd(first)));
    assert!(board.listen(Hwnd(first)));
    assert!(board.listen(Hwnd(second)) == (first != second));
    assert!(!board.listen(Hwnd(first)));
    assert!(board.ignore(Hwnd(first)));
    assert!(board.ignore(Hwnd(second)) == (first != second));
}

/// 見る窓の頭は最後に替えた窓で、替えると前の頭を返し、その窓が無くなれば無い。任意の窓。
#[kani::proof]
#[kani::unwind(1)]
fn clipboard_viewer_is_the_last_set() {
    let (first, second): (Option<u32>, Option<u32>) = kani::any();
    let gone: u32 = kani::any();
    let mut board = Board::default();
    assert!(board.set_viewer(first.map(Hwnd)).is_none());
    assert!(board.set_viewer(second.map(Hwnd)) == first.map(Hwnd));
    assert!(board.viewer() == second.map(Hwnd));
    board.forget(Hwnd(gone));
    assert!(board.viewer() == if second == Some(gone) { None } else { second.map(Hwnd) });
}

/// 形式の名前は終わりの 0 と合わせて大きさに収まり、名前の先頭から取る。4 バイトまでの任意の名前と任意の大きさ。
#[kani::proof]
#[kani::unwind(6)]
fn clipboard_names_fit_the_buffer() {
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any_where(|len| *len <= 4);
    let room: usize = kani::any();
    match super::fitted_name(&name[..len], room) {
        Some(fitted) => {
            assert!(fitted.len() < room && (fitted.len() == len || fitted.len() == room - 1));
            assert!(name[..len].starts_with(&fitted));
        }
        None => assert!(room < 2),
    }
}

/// W 版の名前は全ての字が ASCII のときだけ、同じ字のバイトの名前になる。任意の 2 語。
#[kani::proof]
#[kani::unwind(4)]
fn clipboard_wide_names_are_ascii() {
    let units: [u16; 2] = kani::any();
    let name = crate::text::Wide::new(units.to_vec()).ascii();
    let ascii = units[0] < 0x80 && units[1] < 0x80;
    assert!(name.is_some() == ascii);
    if let Some(name) = name {
        assert!(name.len() == 2 && u16::from(name[0]) == units[0] && u16::from(name[1]) == units[1]);
    }
}
