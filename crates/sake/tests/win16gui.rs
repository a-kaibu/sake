//! 16 ビットのプログラムのウィンドウ・メッセージ・描画・資源: 試験の中で組んだ小さな NE ([`sake_testkit::ne`]) を走らせ、
//! ウィンドウの手続きに届くメッセージとホストの見せる画面を確かめる。

use self::common::{hosted, kept, passes};
use kome::Instant;
use sake::end::{End, Unsupported};
use sake::host::{InputEvent, Scan, Vk};
use sake::run::{CodePage, Options};
use sake_host_fake::{Behavior, FakeHost};
use sake_gdi32::cases::Gdi32Case;
use sake_testkit::ne::{Program, Word};
use sake_windows::Run;

#[path = "common/win16.rs"]
mod common;
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

/// ウィンドウの手続きの引数 lParam・wParam・ウィンドウの、BP からの位置。
const LONG: u8 = 6;
const WORD: u8 = 10;
const HWND: u8 = 14;

/// 語の並びのバイト。
fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// 枠の無いウィンドウの形 (WS_POPUP)。
const POPUP: u32 = 0x8000_0000;
/// 題名の欄のあるウィンドウの形 (WS_CAPTION)。
const CAPTION: u32 = 0x00C0_0000;

/// 作ったウィンドウ: クラスと題名の文字列と、ハンドルを残した語の、自動データの位置。
struct Window {
    class: u16,
    title: u16,
    window: u16,
}

/// `program` の続きに、手続き `handlers` のウィンドウを、題名 `title`・形 `style`・大きさ `size` で作った所までのプログラム。`handlers` は、処理しない
/// メッセージで終わりまで落ちて、既定の手続きに渡る。`handlers` の返した値も返す。
fn windowed(program: Program, title: &[u8], style: u32, size: [u16; 2], handlers: impl FnOnce(&mut Program)) -> (Program, Window) {
    windowed_in(program, 0, title, style, size, handlers)
}

/// クラスの形が `class_style` の [`windowed`]。
fn windowed_in(mut program: Program, class_style: u16, title: &[u8], style: u32, [width, height]: [u16; 2], handlers: impl FnOnce(&mut Program)) -> (Program, Window) {
    let (procedure, start) = (program.label(), program.label());
    program.jump(start);
    program.place(procedure);
    program.enter_procedure();
    handlers(&mut program);
    program.default_procedure();
    program.leave_procedure();
    program.place(start);
    let class = program.data(b"Small\0");
    let title = program.data(title);
    let window = program.room(2);
    // WNDCLASS: 形、手続き、追加の大きさ二つ、実体、アイコン、カーソル、背景、メニュー、名前。
    let [record, address, _, instance, _, _, background, _, name, segment] = program.rooms([2, 4, 4, 2, 2, 2, 2, 4, 2, 2]);
    program.put_label(address, procedure);
    program.put(record, class_style);
    // MOV [record+10], DS
    program.raw(&[0x8C, 0x1E]);
    program.raw(&instance.to_le_bytes());
    // 背景は COLOR_WINDOW + 1。
    program.put(background, 6);
    program.put(name, class);
    program.raw(&[0x8C, 0x1E]);
    program.raw(&segment.to_le_bytes());
    program.push_far(record);
    program.call("USER", "REGISTERCLASS");
    expect_some(&mut program);
    program.push_far(class);
    program.push_far(title);
    program.push_long(style);
    for side in [10, 20, width, height, 0, 0] {
        program.push(side);
    }
    // PUSH DS (実体)
    program.raw(&[0x1E]);
    program.push_long(0x1234_5678);
    kept(&mut program, "USER", "CREATEWINDOW", window);
    expect_some(&mut program);
    (program, Window { class, title, window })
}

/// メッセージ `message` の処理 `body`。落ちて次へ進む。
fn on(program: &mut Program, message: u16, body: impl FnOnce(&mut Program)) {
    let next = program.label();
    program.unless_message(message, next);
    body(program);
    program.place(next);
}

/// 手続きを 0 で終える。
fn answer_zero(program: &mut Program) {
    // XOR AX, AX; XOR DX, DX
    program.raw(&[0x33, 0xC0, 0x33, 0xD2]);
    program.leave_procedure();
}

/// ウィンドウを見せる (SW_SHOW)。
fn show(program: &mut Program, window: u16) {
    program.push_at(window);
    program.push(5);
    program.call("USER", "SHOWWINDOW");
}

/// AX が 0 でないことを確かめる (CMP AX, 1; SBB AX, AX は 0 だけを -1 にする)。
fn expect_some(program: &mut Program) {
    program.raw(&[0x3D, 1, 0, 0x1B, 0xC0]);
    program.expect(Word::Ax, 0);
}

/// ウィンドウのクライアント領域を位置 `rect` に読む。
fn client(program: &mut Program, window: u16, rect: u16) {
    program.push_at(window);
    program.push_far(rect);
    program.call("USER", "GETCLIENTRECT");
}

/// クラスと題名 `title` で探したウィンドウの番号を AX に得る。
fn find(program: &mut Program, class: u16, title: u16) {
    program.push_far(class);
    program.push_far(title);
    program.call("USER", "FINDWINDOW");
}

/// ES:BX に lParam の far ポインターを入れる (LES BX, [BP+6])。
fn load_long(program: &mut Program) {
    program.raw(&[0xC4, 0x5E, LONG]);
}

/// ES:\[BX+at\] の語が `value` である。
fn expect_far(program: &mut Program, at: u8, value: u16) {
    program.raw(&[0x26, 0x8B, 0x47, at]);
    program.expect(Word::Ax, value);
}

/// ES:\[BX+at\] の far ポインターが `text` を指す。
fn expect_text(program: &mut Program, at: u8, text: &[u8]) {
    // PUSH ES; PUSH BX; LES BX, ES:[BX+at]
    program.raw(&[0x06, 0x53, 0x26, 0xC4, 0x5F, at]);
    for (at, byte) in (0_u8..).zip(text) {
        program.raw(&[0x26, 0x80, 0x7F, at, *byte]);
        program.expect_equal();
    }
    // POP BX; POP ES
    program.raw(&[0x5B, 0x07]);
}

/// 届いたことの印 (位置 `at` の語を一つ増やす)。
fn seen(program: &mut Program, at: u16) {
    program.raw(&[0xFF, 0x06]);
    program.raw(&at.to_le_bytes());
}

/// `LRESULT` を返して手続きを終える (DX は 0)。
fn answer(program: &mut Program, value: u8) {
    // MOV AX, value; XOR DX, DX
    program.raw(&[0xB8, value, 0, 0x33, 0xD2]);
    program.leave_procedure();
}

/// GetWindowLong (GWL_WNDPROC) の答えを `to` の 4 バイトに書く。
fn procedure_of(program: &mut Program, window: u16, to: u16) {
    program.push_at(window);
    program.push(0xFFFC);
    program.call("USER", "GETWINDOWLONG");
    program.store(Word::Ax, to);
    program.store(Word::Dx, to.wrapping_add(2));
}

/// 手続き `procedure` を CallWindowProc で呼ぶ。
fn forward(program: &mut Program, procedure: u16, window: u16, message: u16) {
    program.push_far_at(procedure);
    program.push_at(window);
    program.push(message);
    program.push(0);
    program.push_long(0);
    program.call("USER", "CALLWINDOWPROC");
}

#[test]
fn a_subclassed_window_keeps_its_procedure() {
    let mut program = Program::task();
    let [first, second] = program.rooms([2, 2]);
    let [old, replaced, button_proc] = program.rooms([4, 4, 4]);
    let (mut program, Window { window, .. }) = windowed(program, b"Title\0", CAPTION, [200, 100], |program| {
        on(program, 0x0400, |program| {
            seen(program, first);
            answer(program, 7);
        });
    });
    // 差し替える手続き: 数えてから、前の手続きへそのまま渡す。
    let (over, sub) = (program.label(), program.label());
    program.jump(over);
    program.place(sub);
    program.enter_procedure();
    on(&mut program, 0x0400, |program| {
        seen(program, second);
    });
    program.push_far_at(old);
    for at in [14, 12, 10, 8, 6] {
        program.push_argument(at);
    }
    program.call("USER", "CALLWINDOWPROC");
    program.leave_procedure();
    program.place(over);
    program.put_label(replaced, sub);
    procedure_of(&mut program, window, old);
    program.push_at(window);
    program.push(0xFFFC);
    program.push_far_at(replaced);
    program.call("USER", "SETWINDOWLONG");
    program.expect_same(Word::Ax, old);
    program.expect_same(Word::Dx, old.wrapping_add(2));
    procedure_of(&mut program, window, button_proc);
    program.raw(&[0xA1]);
    program.raw(&button_proc.to_le_bytes());
    program.expect_same(Word::Ax, replaced);
    program.push_at(window);
    program.push(0x0400);
    program.push(0);
    program.push_long(0);
    program.call("USER", "SENDMESSAGE");
    program.expect(Word::Ax, 7);
    program.expect_data(first, &words(&[1]));
    program.expect_data(second, &words(&[1]));
    // 実体はプログラムの自動データ。
    program.push_at(window);
    program.push(0xFFFA);
    program.call("USER", "GETWINDOWWORD");
    // MOV BX, DS; CMP AX, BX
    program.raw(&[0x8C, 0xDB, 0x3B, 0xC3]);
    program.expect_equal();
    // システムのコントロールの手続きは、CallWindowProc でも直にも呼べる。
    let [class, title, button] = [program.data(b"BUTTON\0"), program.data(b"abc\0"), program.room(2)];
    program.push_far(class);
    program.push_far(title);
    program.push_long(0x5000_0000);
    for side in [0, 0, 50, 20] {
        program.push(side);
    }
    program.push_at(window);
    program.push(5);
    // 実体 (DS) と引数。
    program.raw(&[0x1E]);
    program.push_long(0);
    program.call("USER", "CREATEWINDOW");
    program.store(Word::Ax, button);
    expect_some(&mut program);
    procedure_of(&mut program, button, button_proc);
    // WM_GETTEXTLENGTH
    forward(&mut program, button_proc, button, 0x000E);
    program.expect(Word::Ax, 3);
    program.push_at(button);
    program.push(0x000E);
    program.push(0);
    program.push_long(0);
    // CALL FAR [button_proc]
    program.raw(&[0xFF, 0x1E]);
    program.raw(&button_proc.to_le_bytes());
    program.expect(Word::Ax, 3);
    program.push_at(window);
    program.push(5);
    program.push(0x000E);
    program.push(0);
    program.push_long(0);
    program.call("USER", "SENDDLGITEMMESSAGE");
    program.expect(Word::Ax, 3);
    program.push_at(window);
    program.push(0x0400);
    program.push(0);
    program.push_long(0);
    program.call("USER", "POSTMESSAGE");
    expect_some(&mut program);
    program.exit(0);
    passes(program);
}

#[test]
fn a_window_procedure_sees_narrow_messages() {
    let mut program = Program::task();
    let [create, sizes, minmax, size, text, destroy] = program.rooms([2, 2, 2, 2, 2, 2]);
    let rect = program.room(8);
    let (mut program, Window { class, window, .. }) = windowed(program, b"Title\0", CAPTION, [200, 100], |program| {
        // WM_CREATE
        on(program, 0x0001, |program| {
            load_long(program);
            // CREATESTRUCT: 引数、実体、メニュー、親、高さ、幅、y、x、形、表題、クラス。
            expect_far(program, 0, 0x5678);
            expect_far(program, 2, 0x1234);
            program.raw(&[0x26, 0x8B, 0x47, 4, 0x8C, 0xDA, 0x3B, 0xC2]);
            program.expect_equal();
            for (at, value) in [(8, 0), (10, 100), (12, 200), (14, 20), (16, 10), (20, 0x00C0)] {
                expect_far(program, at, value);
            }
            expect_text(program, 22, b"Title\0");
            expect_text(program, 26, b"Small\0");
            seen(program, create);
            answer_zero(program);
        });
        // WM_GETMINMAXINFO: ptMaxTrackSize を狭める
        on(program, 0x0024, |program| {
            load_long(program);
            program.raw(&[0x26, 0xC7, 0x47, 16, 150, 0, 0x26, 0xC7, 0x47, 18, 90, 0]);
            seen(program, minmax);
            answer_zero(program);
        });
        // WM_NCCALCSIZE: 左の 4 点を枠にする
        on(program, 0x0083, |program| {
            let whole = program.label();
            program.argument(WORD);
            program.raw(&[0x3D, 1, 0]);
            program.jump_unless_equal(whole);
            // 三つの長方形の後ろの far ポインターは WINDOWPOS を指し、その頭はウィンドウ。
            load_long(program);
            program.raw(&[0x26, 0xC4, 0x5F, 24, 0x26, 0x8B, 0x07, 0x3B, 0x46, HWND]);
            program.expect_equal();
            seen(program, sizes);
            program.place(whole);
            load_long(program);
            // ADD WORD ES:[BX], 4
            program.raw(&[0x26, 0x83, 0x07, 4]);
            answer_zero(program);
        });
        // WM_SIZE: 幅と高さは lParam の半分ずつ
        on(program, 0x0005, |program| {
            program.raw(&[0x8B, 0x46, LONG]);
            program.store(Word::Ax, size);
        });
        // WM_SETTEXT
        on(program, 0x000C, |program| {
            // LES BX, [BP+6]; CMP BYTE ES:[BX], 'N'
            program.raw(&[0xC4, 0x5E, LONG, 0x26, 0x80, 0x3F, b'N']);
            program.expect_equal();
            seen(program, text);
        });
        // WM_DESTROY
        on(program, 0x0002, |program| {
            seen(program, destroy);
        });
    });
    program.expect_data(create, &words(&[1]));
    // 大きさは手続きが決めた上限 (150 x 90) で、クライアント領域は手続きが返した枠の分だけ狭い。
    client(&mut program, window, rect);
    program.expect_data(rect, &words(&[0, 0, 146, 90]));
    // 動かすときも、既定の手続きが尋ねる上限に収まる。収めた大きさが今と同じなら、枠は尋ねない。大きさが変われば尋ねる。
    for ([width, height], asked, limited, inner) in [([160, 100], 0, 2, [146, 90]), ([145, 80], 1, 3, [141, 80])] {
        program.push_at(window);
        for value in [30, 40, width, height, 1] {
            program.push(value);
        }
        program.call("USER", "MOVEWINDOW");
        program.expect_data(sizes, &words(&[asked]));
        program.expect_data(minmax, &words(&[limited]));
        client(&mut program, window, rect);
        program.expect_data(rect, &words(&[0, 0, inner[0], inner[1]]));
    }
    // MOV AX, [size]; CMP AX, [rect+4]
    program.raw(&[0xA1]);
    program.raw(&size.to_le_bytes());
    program.expect_same(Word::Ax, rect + 4);
    let name = program.data(b"New\0");
    program.push_at(window);
    program.push_far(name);
    program.call("USER", "SETWINDOWTEXT");
    program.expect_data(text, &words(&[1]));
    // 新しい表題とクラスで見つかり、ハンドルは同じ番号。
    find(&mut program, class, name);
    program.expect_same(Word::Ax, window);
    program.call_on("USER", "DESTROYWINDOW", window);
    program.expect_data(destroy, &words(&[1]));
    find(&mut program, class, name);
    program.expect(Word::Ax, 0);
    passes(program);
}

/// 手続きが全て既定の処理に任せるウィンドウでも、作る間に届く構造体は往復して壊れない。
#[test]
fn a_default_procedure_leaves_the_structures_whole() {
    let mut program = Program::task();
    let rect = program.room(8);
    let (mut program, Window { window, title, class }) = windowed(program, b"Plain\0", CAPTION, [200, 100], |_| {});
    client(&mut program, window, rect);
    program.push_at(window);
    for value in [30, 40, 230, 140, 1] {
        program.push(value);
    }
    program.call("USER", "MOVEWINDOW");
    let moved = program.room(8);
    client(&mut program, window, moved);
    // 枠の大きさは同じなので、クライアント領域も 30 x 40 だけ増える: MOV AX, [rect+at]; ADD AX, grown
    program.expect_data(moved, &words(&[0, 0]));
    for (at, grown) in [(4, 30), (6, 40)] {
        program.raw(&[0xA1]);
        program.raw(&(rect + at).to_le_bytes());
        program.raw(&[0x05, grown, 0]);
        program.expect_same(Word::Ax, moved + at);
    }
    find(&mut program, class, title);
    program.expect_same(Word::Ax, window);
    passes(program);
}

#[test]
fn messages_travel_through_the_queue() {
    let mut program = Program::task();
    let [message, paint, painted] = program.rooms([18, 32, 2]);
    let (mut program, Window { window, .. }) = windowed(program, b"\0", POPUP, [120, 80], |program| {
        // WM_PAINT
        on(program, 0x000F, |program| {
            program.push_argument(HWND);
            program.push_far(paint);
            program.call("USER", "BEGINPAINT");
            // PAINTSTRUCT の頭は、返った DC と同じ番号。塗り直す範囲は全体。
            program.expect_same(Word::Ax, paint);
            program.expect_data(paint + 4, &words(&[0, 0, 120, 80]));
            program.push_argument(HWND);
            program.push_far(paint);
            program.call("USER", "ENDPAINT");
            seen(program, painted);
            program.push(9);
            program.call("USER", "POSTQUITMESSAGE");
            answer_zero(program);
        });
    });
    show(&mut program, window);
    program.push_at(window);
    program.push(0);
    program.push(0);
    program.push(1);
    program.call("USER", "INVALIDATERECT");
    // 取り除かずに覗くと WM_PAINT。MSG はウィンドウ、メッセージ、wParam、lParam、時刻、位置。
    let filter = |program: &mut Program| {
        program.push_far(message);
        program.push(0);
        program.push(0x000F);
        program.push(0x000F);
    };
    filter(&mut program);
    program.push(0);
    program.call("USER", "PEEKMESSAGE");
    program.expect(Word::Ax, 1);
    program.expect_data(message + 2, &words(&[0x000F, 0, 0, 0]));
    program.raw(&[0xA1]);
    program.raw(&message.to_le_bytes());
    program.expect_same(Word::Ax, window);
    filter(&mut program);
    program.call("USER", "GETMESSAGE");
    program.expect(Word::Ax, 1);
    program.push_far(message);
    program.call("USER", "TRANSLATEMESSAGE");
    program.push_far(message);
    program.call("USER", "DISPATCHMESSAGE");
    program.expect_data(painted, &words(&[1]));
    // 終わりの知らせは 0 を返し、wParam は終了コード。
    program.push_far(message);
    program.push(0);
    program.push_long(0);
    program.call("USER", "GETMESSAGE");
    program.expect(Word::Ax, 0);
    program.expect_data(message + 2, &words(&[0x0012, 9]));
    program.call_on("USER", "DESTROYWINDOW", window);
    passes(program);
}

/// 描いた画素は、符号を広げた座標の所に出て、ホストの見せる画面に届く。
#[test]
fn drawing_reaches_the_screen() {
    let mut program = Program::task();
    let [dc, memory, bitmap, mono, brush, paint] = program.rooms([2, 2, 2, 2, 2, 32]);
    let (left, inner, frame) = (program.data(&words(&[0xFFF6, 0xFFF6, 10, 10])), program.data(&words(&[0, 0, 8, 8])), program.data(&words(&[20, 20, 40, 30])));
    let (mut program, Window { window, .. }) = windowed(program, b"\0", POPUP, [120, 80], |program| {
        // WM_PAINT
        on(program, 0x000F, |program| {
            program.push_argument(HWND);
            program.push_far(paint);
            kept(program, "USER", "BEGINPAINT", dc);
            program.push(4); // BLACK_BRUSH
            kept(program, "GDI", "GETSTOCKOBJECT", brush);
            // (-10, -10) から (10, 10) の長方形を塗り、(20, 20) から (40, 30) の枠を描く。
            for (name, rect) in [("FILLRECT", left), ("FRAMERECT", frame)] {
                program.push_at(dc);
                program.push_far(rect);
                program.push_at(brush);
                program.call("USER", name);
            }
            // PATBLT (50, 10) 5 x 5 BLACKNESS
            program.push_at(dc);
            for value in [50, 10, 5, 5] {
                program.push(value);
            }
            program.push_long(0x0000_0042);
            program.call("GDI", "PATBLT");
            program.expect(Word::Ax, 1);
            // 画面と同じ形のビットマップを塗り、(60, 40) へ写す。
            program.push_at(dc);
            kept(program, "GDI", "CREATECOMPATIBLEDC", memory);
            program.push_at(dc);
            program.push(8);
            program.push(8);
            kept(program, "GDI", "CREATECOMPATIBLEBITMAP", bitmap);
            program.push_at(memory);
            program.push_at(bitmap);
            kept(program, "GDI", "SELECTOBJECT", mono);
            program.push_at(memory);
            program.push_far(inner);
            program.call_on("USER", "FILLRECT", brush);
            program.push_at(dc);
            for value in [60, 40, 8, 8] {
                program.push(value);
            }
            program.push_at(memory);
            program.push(0);
            program.push(0);
            program.push_long(0x00CC_0020);
            program.call("GDI", "BITBLT");
            program.expect(Word::Ax, 1);
            program.push_at(memory);
            program.call_on("GDI", "SELECTOBJECT", mono);
            program.call_on("GDI", "DELETEDC", memory);
            program.call_on("GDI", "DELETEOBJECT", bitmap);
            program.push_argument(HWND);
            program.push_far(paint);
            program.call("USER", "ENDPAINT");
            answer_zero(program);
        });
    });
    show(&mut program, window);
    program.call_on("USER", "UPDATEWINDOW", window);
    let host = passes(program);
    let frame = host.frames().last().cloned().expect("見せた画面");
    assert_eq!((frame.left, frame.top, frame.width, frame.height), (10, 20, 120, 80));
    let pixels = frame.shown.pixels();
    let black = |x: usize, y: usize| pixels.as_chunks::<4>().0.get(y * 120 + x) == Some(&[0; 4]);
    let inside = |x: usize, y: usize| {
        let edge = (20..40).contains(&x) && (20..30).contains(&y) && (x == 20 || x == 39 || y == 20 || y == 29);
        x < 10 && y < 10 || edge || (50..55).contains(&x) && (10..15).contains(&y) || (60..68).contains(&x) && (40..48).contains(&y)
    };
    for (x, y) in (0..120).flat_map(|x| (0..80).map(move |y| (x, y))) {
        assert_eq!(black(x, y), inside(x, y), "({x}, {y})");
    }
}

/// GetWindowDC の DC はウィンドウの左上が原点で、枠に描いた画素はホストへ枠の画面として届く。
#[test]
fn a_16_bit_program_draws_on_the_window_frame() {
    let mut program = Program::task();
    let [dc] = program.rooms([2]);
    // WS_OVERLAPPEDWINDOW
    let (mut program, Window { window, .. }) = windowed(program, b"\0", 0x00CF_0000, [160, 80], |_| {});
    show(&mut program, window);
    program.push_at(window);
    kept(&mut program, "USER", "GETWINDOWDC", dc);
    program.push_at(dc);
    for value in [2, 3, 4, 4] {
        program.push(value);
    }
    program.push_long(0x0000_0042);
    program.call("GDI", "PATBLT");
    program.expect(Word::Ax, 1);
    program.push_at(window);
    program.push_at(dc);
    program.call("USER", "RELEASEDC");
    program.expect(Word::Ax, 1);
    let host = passes(program);
    let border = host.borders().last().cloned().expect("見せた枠");
    assert_eq!((border.left, border.top, border.width, border.height), (10, 20, 160, 80));
    let pixels = border.shown.pixels();
    for (x, y) in (0..160).flat_map(|x| (0..80).map(move |y| (x, y))) {
        let drawn = pixels.as_chunks::<4>().0.get(y * 160 + x) == Some(&[0, 0, 0, 255]);
        assert_eq!(drawn, (2..6).contains(&x) && (3..7).contains(&y), "({x}, {y})");
    }
}

/// 最小化したウィンドウは、利用者が戻す求め (ホストの入力) で投函される WM_SYSCOMMAND を既定の手続きに渡すと元に戻る。
#[test]
fn a_minimized_window_is_restored_by_the_user() {
    let mut program = Program::task();
    let message = program.room(18);
    let (mut program, Window { window, .. }) = windowed(program, b"Ski\0", 0x00CF_0000, [200, 120], |_| {});
    show(&mut program, window);
    program.call_on("USER", "UPDATEWINDOW", window);
    program.push_at(window);
    program.push(6); // SW_MINIMIZE
    program.call("USER", "SHOWWINDOW");
    program.call_on("USER", "ISICONIC", window);
    program.expect(Word::Ax, 1);
    program.push_far(message);
    program.push(0);
    program.push(0x0112);
    program.push(0x0112);
    program.call("USER", "GETMESSAGE");
    program.expect_data(message + 2, &words(&[0x0112, 0xF120]));
    program.push_far(message);
    program.call("USER", "DISPATCHMESSAGE");
    program.call_on("USER", "ISICONIC", window);
    program.expect(Word::Ax, 0);
    program.exit(0);
    let mut host = FakeHost::new(Behavior::default());
    host.add_input(Instant::from_nanos(1_000_000_000), InputEvent::Restore);
    let end = host.run(&program.build().unwrap_or_default(), Options::default()).end;
    assert_eq!(end, End::Exited { code: 0, exception: None });
}

/// 字の寸法と、フォーカス・最小化・時計・初期化ファイル・アイコンの答えの幅。
#[test]
fn small_answers_fit_in_words() {
    let program = Program::task();
    let (mut program, Window { window, .. }) = windowed(program, b"\0", POPUP, [120, 80], |_| {});
    // 枠の作り直し: SWP_NOSIZE | NOMOVE | NOZORDER | NOACTIVATE | FRAMECHANGED
    program.push_at(window);
    for value in [0, 0, 0, 0, 0, 0x37] {
        program.push(value);
    }
    program.call("USER", "SETWINDOWPOS");
    program.expect(Word::Ax, 1);
    show(&mut program, window);
    // 見せたウィンドウがフォーカスを持つので、前のフォーカスとして同じ番号が返る。
    program.call_on("USER", "SETFOCUS", window);
    program.expect_same(Word::Ax, window);
    program.call_on("USER", "ISICONIC", window);
    program.expect(Word::Ax, 0);
    // 最小化していないウィンドウには何もせず TRUE。
    program.call_on("USER", "OPENICON", window);
    program.expect(Word::Ax, 1);
    program.call("USER", "GETTICKCOUNT");
    program.expect(Word::Dx, 0);
    // 実体 0 と番号は、システムのアイコン (IDI_APPLICATION)。
    program.push(0);
    program.push_long(32_512);
    program.call("USER", "LOADICON");
    expect_some(&mut program);
    let (dc, metrics, text) = (program.room(2), program.room(31), program.data(b"Ski"));
    program.push_at(window);
    kept(&mut program, "USER", "GETDC", dc);
    program.push_at(dc);
    program.push_far(metrics);
    program.call("GDI", "GETTEXTMETRICS");
    program.expect(Word::Ax, 1);
    // 既定の字 (System) は高さ 18、上 16、下 2 (guest の実機の値と同じ、日本語の Windows)。
    program.expect_data(metrics, &words(&[18, 16, 2]));
    program.push_at(dc);
    program.push_far(text);
    program.push(3);
    program.call("GDI", "GETTEXTEXTENT");
    program.expect(Word::Dx, 18);
    program.push_at(window);
    program.call_on("USER", "RELEASEDC", dc);
    program.expect(Word::Ax, 1);
    passes(program);
}

#[test]
fn drawing_objects_are_described() {
    let mut program = Program::task();
    let [object, dc, old, out] = program.rooms([2, 2, 2, 60]);
    let described = |program: &mut Program, handle: u16, size: u16, expected: &[u16]| {
        program.push_at(handle);
        program.push(size);
        program.push_far(out);
        program.call("GDI", "GETOBJECT");
        program.expect(Word::Ax, size);
        program.expect_data(out, &words(expected));
    };
    // BLACK_PEN と WHITE_BRUSH。
    program.push(7);
    kept(&mut program, "GDI", "GETSTOCKOBJECT", object);
    described(&mut program, object, 10, &[0, 0, 0, 0, 0]);
    program.push(0);
    kept(&mut program, "GDI", "GETSTOCKOBJECT", object);
    described(&mut program, object, 8, &[0, 0xFFFF, 0x00FF, 0]);
    // 白黒のビットマップ: 種類、幅、高さ、一行のバイト数、面と画素のビット数、番地。
    let bits = program.data(&[0xF0, 0, 0x0F, 0]);
    for value in [16, 2] {
        program.push(value);
    }
    program.push(1);
    program.push(1);
    program.push_far(bits);
    kept(&mut program, "GDI", "CREATEBITMAP", object);
    described(&mut program, object, 14, &[0, 16, 2, 2, 0x0101, 0, 0]);
    program.push(0);
    kept(&mut program, "GDI", "CREATECOMPATIBLEDC", dc);
    program.push_at(dc);
    program.push_at(object);
    kept(&mut program, "GDI", "SELECTOBJECT", old);
    // LOGPIXELSX
    program.push_at(dc);
    program.push(88);
    program.call("GDI", "GETDEVICECAPS");
    program.expect(Word::Ax, 96);
    // 戻すと、選んでいたものが返る。
    program.push_at(dc);
    program.call_on("GDI", "SELECTOBJECT", old);
    program.expect_same(Word::Ax, object);
    program.call_on("GDI", "DELETEDC", dc);
    program.expect(Word::Ax, 1);
    program.call_on("GDI", "DELETEOBJECT", object);
    program.expect(Word::Ax, 1);
    passes(program);
}

#[test]
fn resources_are_found_by_name() {
    let mut program = Program::task();
    // 文字列の表の組 2 (番号 16 から 31): 番号 17 だけが "Hi"。
    let mut strings = vec![0_u8; 16];
    strings.splice(1..2, *b"\x02Hi");
    program.resource(6, Ok(2), &strings);
    // 白黒の 8 x 1 の画像。
    let dib = [words(&[40, 0, 8, 0, 1, 0, 1, 1]), vec![0; 24], vec![0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0], vec![0xAA, 0, 0, 0]].concat();
    program.resource(2, Err("PICTURE"), &dib);
    let [text, object, out] = program.rooms([8, 2, 14]);
    program.raw(&[0x1E]);
    program.push(17);
    program.push_far(text);
    program.push(8);
    program.call("USER", "LOADSTRING");
    program.expect(Word::Ax, 2);
    program.expect_data(text, b"Hi\0");
    program.raw(&[0x1E]);
    program.push(18);
    program.push_far(text);
    program.push(8);
    program.call("USER", "LOADSTRING");
    program.expect(Word::Ax, 0);
    // 名前の大文字と小文字は区別しない。
    let name = program.data(b"Picture\0");
    program.raw(&[0x1E]);
    program.push_far(name);
    kept(&mut program, "USER", "LOADBITMAP", object);
    program.push_at(object);
    program.push(14);
    program.push_far(out);
    program.call("GDI", "GETOBJECT");
    program.expect(Word::Ax, 14);
    program.expect_data(out, &words(&[0, 8, 1]));
    let missing = program.data(b"Missing\0");
    program.raw(&[0x1E]);
    program.push_far(missing);
    program.call("USER", "LOADBITMAP");
    program.expect(Word::Ax, 0);
    // 実体 0 と番号は、システムのカーソル (IDC_ARROW)。
    program.push(0);
    program.push_long(32_512);
    program.call("USER", "LOADCURSOR");
    expect_some(&mut program);
    passes(program);
}

/// ウィンドウの語 `window` (無ければ画面) の DC を取っては返すことを、番号の数 (16256) より多い 17000 回繰り返す。DC は語 `dc` に残り、
/// 回数は語 `count` に数える。
fn churned(program: &mut Program, window: Option<u16>, [dc, count]: [u16; 2]) {
    let again = program.label();
    program.place(again);
    let owner = |program: &mut Program| match window {
        Some(window) => program.push_at(window),
        None => program.push(0),
    };
    owner(program);
    kept(program, "USER", "GETDC", dc);
    owner(program);
    program.call_on("USER", "RELEASEDC", dc);
    program.expect(Word::Ax, 1);
    // INC [count]; CMP [count], 17000
    seen(program, count);
    program.raw(&[0x81, 0x3E]);
    program.raw(&count.to_le_bytes());
    program.raw(&17_000_u16.to_le_bytes());
    program.jump_unless_equal(again);
}

/// DC を取っては返すことを、番号の数 (16256) より多く繰り返せる。返した DC をもう一度返すと 0。
#[test]
fn released_dc_numbers_are_reused() {
    let mut program = Program::task();
    let [dc, count] = program.rooms([2, 2]);
    program.push(0);
    kept(&mut program, "USER", "GETDC", dc);
    program.push(0);
    program.call_on("USER", "RELEASEDC", dc);
    program.expect(Word::Ax, 1);
    let (mut program, Window { window, .. }) = windowed(program, b"Title\0", POPUP, [40, 40], |_| {});
    churned(&mut program, Some(window), [dc, count]);
    program.push_at(window);
    program.call_on("USER", "RELEASEDC", dc);
    program.expect(Word::Ax, 0);
    passes(program);
}

/// CS_OWNDC のクラスのウィンドウの DC は返した後も同じ番号で、番号が足りなくなっても他の DC に使われない。
#[test]
fn an_owned_dc_keeps_its_number() {
    let program = Program::task();
    // CS_OWNDC
    let (mut program, Window { window, .. }) = windowed_in(program, 0x0020, b"Title\0", POPUP, [40, 40], |_| {});
    let [own, dc, count] = program.rooms([2, 2, 2]);
    program.push_at(window);
    kept(&mut program, "USER", "GETDC", own);
    program.push_at(window);
    program.call_on("USER", "RELEASEDC", own);
    program.expect(Word::Ax, 1);
    churned(&mut program, None, [dc, count]);
    program.push_at(window);
    program.call("USER", "GETDC");
    program.expect_same(Word::Ax, own);
    passes(program);
}

/// 長方形と点の構造体、値で積む POINT、Windows の版。
#[test]
fn rectangles_and_points_are_converted() {
    let program = Program::task();
    let (mut program, Window { window, .. }) = windowed(program, b"Title\0", POPUP, [40, 40], |_| {});
    let [rect, other, both, point] = program.rooms([8, 8, 8, 4]);
    program.push_far(rect);
    for side in [1, 2, 11, 12] {
        program.push(side);
    }
    program.call("USER", "SETRECT");
    program.expect_data(rect, &words(&[1, 2, 11, 12]));
    program.push_far(rect);
    program.push(0xFFFF);
    program.push(3);
    program.call("USER", "OFFSETRECT");
    program.expect_data(rect, &words(&[0, 5, 10, 15]));
    program.push_far(other);
    for side in [4, 0, 20, 8] {
        program.push(side);
    }
    program.call("USER", "SETRECT");
    program.push_far(both);
    program.push_far(rect);
    program.push_far(other);
    program.call("USER", "INTERSECTRECT");
    program.expect(Word::Ax, 1);
    program.expect_data(both, &words(&[4, 5, 10, 8]));
    for (at, inside) in [(0x0006_0005, 1), (0x0008_0005, 0)] {
        program.push_far(both);
        program.push_long(at);
        program.call("USER", "PTINRECT");
        program.expect(Word::Ax, inside);
    }
    // ウィンドウは (10, 20) にある。
    program.put(point, 1);
    program.put(point + 2, 2);
    program.push_at(window);
    program.push_far(point);
    program.call("USER", "CLIENTTOSCREEN");
    program.expect_data(point, &words(&[11, 22]));
    program.push_at(window);
    program.push_far(point);
    program.call("USER", "SCREENTOCLIENT");
    program.expect_data(point, &words(&[1, 2]));
    program.call("KERNEL", "GETVERSION");
    program.expect(Word::Ax, 0x0A03);
    program.expect(Word::Dx, 0x0500);
    passes(program);
}

/// GetModuleHandle は、モジュールの名前 (大文字と小文字を分けない) と実体のハンドルで実行ファイルを引く。
#[test]
fn a_module_is_found_by_its_name() {
    let mut program = Program::task();
    let [module] = program.rooms([2]);
    let name = program.data(b"Test\0");
    let other = program.data(b"Status\0");
    program.push_far(name);
    kept(&mut program, "KERNEL", "GETMODULEHANDLE", module);
    expect_some(&mut program);
    // 上位の語が 0 の引数は実体のハンドル (PUSH 0; PUSH DS)。
    program.push(0);
    program.raw(&[0x1E]);
    program.call("KERNEL", "GETMODULEHANDLE");
    program.expect_same(Word::Ax, module);
    program.push_far(other);
    program.call("KERNEL", "GETMODULEHANDLE");
    program.expect(Word::Ax, 0);
    passes(program);
}

/// DialogBox は NE の雛形のダイアログを出し、手続きの BOOL (AX) を読んで EndDialog の値を返す。
#[test]
fn a_dialog_box_runs_its_procedure() {
    let mut program = Program::task();
    // 雛形: WS_POPUP・WS_CAPTION・WS_SYSMENU・DS_MODALFRAME・DS_SETFONT、ボタン一つ、位置と大きさ、メニューとクラスは無し、題名。
    let mut template = 0x80C8_00C0_u32.to_le_bytes().to_vec();
    template.push(1);
    for value in [0_u16, 0, 100, 50] {
        template.extend(value.to_le_bytes());
    }
    template.extend(b"\0\0D\0\x08\0Microsoft Sans Serif\0");
    for value in [30_u16, 30, 40, 14, 1] {
        template.extend(value.to_le_bytes());
    }
    template.extend(0x5001_0001_u32.to_le_bytes());
    template.extend(b"\x80OK\0\0");
    program.resource(5, Err("DLG"), &template);
    let (procedure, start) = (program.label(), program.label());
    program.jump(start);
    program.place(procedure);
    program.enter_procedure();
    // WM_INITDIALOG で EndDialog(7)。上位の語は答えに入らない (MOV DX, 0xFFFF)。
    on(&mut program, 0x0110, |program| {
        program.push_argument(HWND);
        program.push(7);
        program.call("USER", "ENDDIALOG");
        program.raw(&[0xB8, 1, 0, 0xBA, 0xFF, 0xFF]);
        program.leave_procedure();
    });
    // XOR AX, AX
    program.raw(&[0x33, 0xC0]);
    program.leave_procedure();
    program.place(start);
    let name = program.data(b"Dlg\0");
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
    assert_eq!(on_machine_fonts(program, FakeHost::new(Behavior::default())).expect("機械のフォントで走る"), End::Exited { code: 0, exception: None });
}

/// 資源は大域ヒープの塊に読み込む。同じ資源は返すまで同じ塊で、文字列の表もファイルのままの中身になる。
#[test]
fn resources_are_loaded_into_global_blocks() {
    let mut program = Program::task();
    // 利用者の定める種類 (RCDATA) と、文字列の表の組 1。
    program.resource(10, Err("BLOB"), b"sake");
    let mut strings = vec![0_u8; 16];
    strings.splice(0..1, *b"\x02Hi");
    program.resource(6, Ok(1), &strings);
    let [found, block, again, pointer] = program.rooms([2, 2, 2, 4]);
    let name = program.data(b"Blob\0");
    let load = |program: &mut Program, id: Result<u16, u16>, kind: u16, into: u16, bytes: &[u8]| {
        // PUSH DS (実体)
        program.raw(&[0x1E]);
        match id {
            Ok(number) => program.push_long(u32::from(number)),
            Err(name) => program.push_far(name),
        }
        program.push_long(u32::from(kind));
        kept(program, "KERNEL", "FINDRESOURCE", found);
        expect_some(program);
        program.raw(&[0x1E]);
        program.push_at(found);
        kept(program, "KERNEL", "LOADRESOURCE", into);
        expect_some(program);
        program.push_at(into);
        program.call("KERNEL", "LOCKRESOURCE");
        // MOV [pointer], AX; MOV [pointer+2], DX; LES BX, [pointer]
        program.raw(&[0xA3]);
        program.raw(&pointer.to_le_bytes());
        program.raw(&[0x89, 0x16]);
        program.raw(&(pointer + 2).to_le_bytes());
        program.raw(&[0xC4, 0x1E]);
        program.raw(&pointer.to_le_bytes());
        for (at, byte) in (0_u8..).zip(bytes) {
            program.raw(&[0x26, 0x80, 0x7F, at, *byte]);
            program.expect_equal();
        }
    };
    load(&mut program, Err(name), 10, block, b"sake");
    load(&mut program, Err(name), 10, again, b"sake");
    program.push_at(again);
    program.call("KERNEL", "FREERESOURCE");
    program.expect(Word::Ax, 0);
    program.push_at(block);
    program.call("KERNEL", "FREERESOURCE");
    program.expect(Word::Ax, 0);
    // 返し終えた塊は、もう塊でない。
    program.push_at(block);
    program.call("KERNEL", "LOCKRESOURCE");
    program.expect(Word::Dx, 0);
    load(&mut program, Ok(1), 6, block, b"\x02Hi");
    program.call("KERNEL", "GETWINFLAGS");
    program.expect(Word::Ax, 0x0C29);
    program.call("KERNEL", "GETDOSENVIRONMENT");
    program.expect(Word::Ax, 0);
    passes(program);
}

/// 描く字は 32 ビットの関数に届く。作ったばかりの DC の既定のビットマップには画素を残さずに成功する (guest/defdraw.golden)。
/// 作ったビットマップへの、システムの字の画素は実機で測っていないので、32 ビットの側がその名前で止まる。
#[test]
fn text_reaches_the_flat_function() {
    let mut program = Program::task();
    let text = program.data(b"Ski");
    let [screen, dc, bitmap, old] = program.rooms([2, 2, 2, 2]);
    let write = |program: &mut Program| {
        program.push_at(dc);
        program.push(5);
        program.push(5);
        program.push_far(text);
        program.push(3);
        program.call("GDI", "TEXTOUT");
    };
    program.push(0);
    kept(&mut program, "USER", "GETDC", screen);
    program.push_at(screen);
    kept(&mut program, "GDI", "CREATECOMPATIBLEDC", dc);
    write(&mut program);
    program.expect(Word::Ax, 1);
    program.push_at(screen);
    program.push(8);
    program.push(8);
    kept(&mut program, "GDI", "CREATECOMPATIBLEBITMAP", bitmap);
    program.push_at(dc);
    program.push_at(bitmap);
    kept(&mut program, "GDI", "SELECTOBJECT", old);
    write(&mut program);
    program.exit(0);
    assert_eq!(hosted(program).0, End::Unsupported(Unsupported::Api { api: "TextOutA", case: Gdi32Case::DrawNonMemoryFont.into() }));
}

#[test]
fn a_message_box_of_a_16_bit_program_answers_the_button_of_the_key() {
    let mut program = Program::new();
    let text = program.data(b"High Scores\0");
    let caption = program.data(b"SkiFree\0");
    // MessageBox(NULL, text, caption, MB_OKCANCEL): Esc は IDCANCEL (2)。
    program.push(0);
    program.push_far(text);
    program.push_far(caption);
    program.push(1);
    program.call("USER", "MESSAGEBOX");
    program.expect(Word::Ax, 2);
    program.exit(0);
    let mut host = FakeHost::new(Behavior::default());
    let at = Instant::from_nanos(2_000_000_000);
    host.add_input(at, InputEvent::Key { vk: Vk(0x1B), scan: Scan { code: 0x01, extended: false }, down: true });
    host.add_input(at, InputEvent::Key { vk: Vk(0x1B), scan: Scan { code: 0x01, extended: false }, down: false });
    assert_eq!(on_machine_fonts(program, host).expect("機械のフォントで走る"), End::Exited { code: 0, exception: None });
}

/// 機械のフォントを持つホストで `program` を走らせた終わり方。
fn on_machine_fonts(program: Program, mut host: FakeHost) -> Result<End, String> {
    let exe = program.build().ok_or_else(|| "組めないプログラム".to_owned())?;
    machine_fonts::with_machine_fonts(|fonts| Ok(host.run(sake::run::Program::exe(&exe).with_fonts(fonts), Options { code_page: CodePage::Western, step_limit: 20_000_000, ..Options::default() }).end))
}

#[test]
fn lines_and_coordinates_are_those_of_gdi() {
    let mut program = Program::new();
    let display = program.data(b"DISPLAY\0");
    let [ic, dc, bitmap, points, pen] = program.rooms([2, 2, 2, 8, 2]);
    program.push_far(display);
    for _ in 0..3 {
        program.push_long(0);
    }
    program.call("GDI", "CREATEIC");
    program.store(Word::Ax, ic);
    program.push_at(ic);
    program.push(8);
    program.call("GDI", "GETDEVICECAPS");
    program.expect(Word::Ax, 1024);
    program.push(0);
    program.call("GDI", "CREATECOMPATIBLEDC");
    program.store(Word::Ax, dc);
    for side in [16, 16, 1, 1] {
        program.push(side);
    }
    program.push_long(0);
    program.call("GDI", "CREATEBITMAP");
    program.store(Word::Ax, bitmap);
    program.push_at(dc);
    program.push_at(bitmap);
    program.call("GDI", "SELECTOBJECT");
    // MoveTo と座標の設定は前の値を DX:AX で返す。
    for (name, first, second, [low, high]) in [("MOVETO", 1, 2, [0, 0]), ("MOVETO", 3, 4, [1, 2]), ("SETBRUSHORG", 1, 2, [0, 0]), ("SETBRUSHORG", 0, 0, [1, 2])] {
        program.push_at(dc);
        program.push(first);
        program.push(second);
        program.call("GDI", name);
        program.expect(Word::Ax, low);
        program.expect(Word::Dx, high);
    }
    // MulDiv は 0 から遠い方へ丸め、0 で割れば -32768。
    for (number, numerator, denominator, want) in [(100_u16, 3, 2, 150), (0xFFFF, 1, 2, 0xFFFF), (1, 1, 0, 0x8000)] {
        program.push(number);
        program.push(numerator);
        program.push(denominator);
        program.call("GDI", "MULDIV");
        program.expect(Word::Ax, want);
    }
    program.push(0);
    program.push(1);
    program.push_long(0);
    program.call("GDI", "CREATEPEN");
    program.store(Word::Ax, pen);
    program.push_at(dc);
    program.push_at(pen);
    program.call("GDI", "SELECTOBJECT");
    program.push_at(dc);
    program.push(10);
    program.push(4);
    program.call("GDI", "LINETO");
    program.expect(Word::Ax, 1);
    // MOV [points..], 0,0 / 5,5
    for (at, value) in (0..).zip([0_u16, 0, 5, 5]) {
        program.put(points + at * 2, value);
    }
    program.push_at(dc);
    program.push_far(points);
    program.push(2);
    program.call("GDI", "POLYLINE");
    program.expect(Word::Ax, 1);
    // 映し方を変えると、窓とビューポートの大きさと原点が効く。前の値は 1,1 と 0,0。
    program.push_at(dc);
    program.push(8);
    program.call("GDI", "SETMAPMODE");
    program.expect(Word::Ax, 1);
    for (name, x, y, [low, high]) in [("SETWINDOWEXT", 100, 100, [1, 1]), ("SETVIEWPORTEXT", 200, 0xFF9C, [1, 1]), ("SETVIEWPORTORG", 3, 4, [0, 0])] {
        program.push_at(dc);
        program.push(x);
        program.push(y);
        program.call("GDI", name);
        program.expect(Word::Ax, low);
        program.expect(Word::Dx, high);
    }
    program.exit(0);
    passes(program);
}

#[test]
fn a_timer_sends_its_message_until_killed() {
    let mut program = Program::new();
    let [id, message] = program.rooms([2, 18]);
    // SetTimer(NULL, 0, 10, NULL)
    program.push(0);
    program.push(0);
    program.push(10);
    program.push_long(0);
    program.call("USER", "SETTIMER");
    program.store(Word::Ax, id);
    program.push_far(message);
    for _ in 0..3 {
        program.push(0);
    }
    program.call("USER", "GETMESSAGE");
    program.expect(Word::Ax, 1);
    // MSG: ウィンドウ、メッセージ。WM_TIMER。
    program.expect_data(message + 2, &words(&[0x0113]));
    program.push(0);
    program.push_at(id);
    program.call("USER", "KILLTIMER");
    program.expect(Word::Ax, 1);
    // 画面の幅 (SM_CXSCREEN) は他の user32 の関数の後でも読める。
    program.push(0);
    program.call("USER", "GETSYSTEMMETRICS");
    program.expect(Word::Ax, 1024);
    // 時刻は読める。
    program.call("USER", "GETCURRENTTIME");
    program.exit(0);
    passes(program);
}

#[test]
fn the_instance_of_a_procedure_is_the_procedure_and_a_missing_setting_is_the_default() {
    let mut program = Program::new();
    let [section, key, file] = [program.data(b"Hyperoid\0"), program.data(b"Nothing\0"), program.data(b"none.ini\0")];
    program.push_long(0x0012_0034);
    program.push(0);
    program.call("KERNEL", "MAKEPROCINSTANCE");
    program.expect(Word::Ax, 0x34);
    program.expect(Word::Dx, 0x12);
    program.push_long(0x0012_0034);
    program.call("KERNEL", "FREEPROCINSTANCE");
    program.push_far(section);
    program.push_far(key);
    program.push(0x8000);
    program.push_far(file);
    program.call("KERNEL", "GETPRIVATEPROFILEINT");
    program.expect(Word::Ax, 0x8000);
    program.exit(0);
    passes(program);
}

#[test]
fn menus_are_built_with_narrow_values() {
    let mut program = Program::new();
    let name = program.data(b"Play\0");
    let [menu] = program.rooms([2]);
    program.call("USER", "CREATEMENU");
    program.store(Word::Ax, menu);
    // AppendMenu(menu, 0, 1, "Play")
    program.push_at(menu);
    program.push(0);
    program.push(1);
    program.push_far(name);
    program.call("USER", "APPENDMENU");
    program.expect(Word::Ax, 1);
    // MF_APPEND で 2 を末尾へ、MF_BYCOMMAND で 3 を 2 の前へ入れ、位置 0 の 1 を MF_DELETE で消す。
    for (at, item, id, flags) in [(0, Some(name), 2, 0x0100), (2, Some(name), 3, 0), (1, None, 0, 0x0200)] {
        program.push_at(menu);
        program.push(at);
        match item {
            Some(item) => program.push_far(item),
            None => program.push_long(0),
        }
        program.push(id);
        program.push(flags);
        program.call("USER", "CHANGEMENU");
        program.expect(Word::Ax, 1);
    }
    program.push_at(menu);
    program.call("USER", "GETMENUITEMCOUNT");
    program.expect(Word::Ax, 2);
    for (position, id) in [(0, 3), (1, 2)] {
        program.push_at(menu);
        program.push(position);
        program.call("USER", "GETMENUITEMID");
        program.expect(Word::Ax, id);
    }
    program.exit(0);
    passes(program);
}
