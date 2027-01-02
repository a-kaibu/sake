//! 16 ビットのプログラム: 試験の中で組んだ小さな NE ([`sake_testkit::ne`]) を最初から最後まで走らせ、プログラムの側から見える
//! レジスタ・メモリ・文字列・終わり方を確かめる。ウィンドウと描画は win16gui.rs。

use proptest::prelude::*;
use sake::end::{End, Unsupported};
use sake::run::{Arguments, Options};
use sake::win::cases::Win16Case;
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::ne::{HEAP, Program, STACK, Word};
use sake::host::WallClock;
use sake_windows::Run;

use self::common::{hosted, kept, passes};

#[path = "common/win16.rs"]
mod common;

fn run(program: Program) -> End {
    hosted(program).0
}

/// `call` を行い、止まる理由が `case` である。
fn stops(mut program: Program, api: &'static str, case: Win16Case) {
    program.exit(0);
    assert_eq!(run(program), End::Unsupported(Unsupported::Api { api, case: case.into() }));
}

#[test]
fn a_task_starts_with_its_registers() {
    let mut program = Program::new();
    // 起動時: BX がスタック、CX が局所ヒープの大きさ、SI が前の実体 (0)、DI が自動データ、ES が前置き (PSP)。
    program.expect(Word::Bx, STACK);
    program.expect(Word::Cx, HEAP);
    // MOV AX, SI / MOV AX, DS; CMP AX, DI / MOV AX, SS; CMP AX, DI
    program.raw(&[0x8B, 0xC6]);
    program.expect(Word::Ax, 0);
    program.raw(&[0x8C, 0xD8, 0x3B, 0xC7]);
    program.expect_equal();
    program.raw(&[0x8C, 0xD0, 0x3B, 0xC7]);
    program.expect_equal();
    let psp = program.room(2);
    // MOV [psp], ES
    program.raw(&[0x8C, 0x06]);
    program.raw(&psp.to_le_bytes());
    program.call("KERNEL", "INITTASK");
    program.expect_same(Word::Ax, psp);
    program.expect(Word::Bx, 0x81);
    program.expect(Word::Dx, 1);
    // 前置きの 0x80 に、空白を含む引数の長さと中身、CR。
    let tail = b"\x08 one two\x0D";
    for (at, byte) in (0x80_u16..).zip(tail) {
        // CMP BYTE ES:[at], byte
        program.raw(&[0x26, 0x80, 0x3E]);
        program.raw(&at.to_le_bytes());
        program.raw(&[*byte]);
        program.expect_equal();
    }
    program.push(0);
    program.call("KERNEL", "WAITEVENT");
    program.expect(Word::Ax, 1);
    program.call_on("USER", "INITAPP", psp);
    program.expect(Word::Ax, 1);
    // DOS の版は INT 21h でも DOS3Call でも同じ。
    program.raw(&[0xB4, 0x30, 0xCD, 0x21]);
    program.expect(Word::Ax, 5);
    program.raw(&[0xB4, 0x30]);
    program.call("KERNEL", "DOS3CALL");
    program.expect(Word::Ax, 5);
    // 割り込み 0 の番地を DS:1234h に置き、同じ番地を ES:BX に読む。
    program.raw(&[0xBA, 0x34, 0x12, 0xB8, 0x00, 0x25, 0xCD, 0x21]);
    program.raw(&[0xB8, 0x00, 0x35, 0xCD, 0x21]);
    program.expect(Word::Bx, 0x1234);
    program.raw(&[0x8C, 0xC0, 0x3B, 0xC7]);
    program.expect_equal();
    program.exit(0);
    let arguments = Arguments::new("one two").expect("引数");
    let exe = program.build().expect("組めるプログラム");
    let end = FakeHost::new(Behavior::default()).run(sake::run::Program { arguments, ..sake::run::Program::exe(&exe) }, Options::default()).end;
    assert_eq!(end, End::Exited { code: 0, exception: None });

    let mut program = Program::task();
    program.push(7);
    program.call("KERNEL", "FATALEXIT");
    assert_eq!(run(program), End::Exited { code: 7, exception: None });
}

#[test]
fn the_local_heap_keeps_its_bytes() {
    let mut program = Program::task();
    let [fixed, movable, own] = program.rooms([2, 2, 2]);
    // 固定の塊 (LMEM_ZEROINIT): 中身は 0 で、値そのものが番地。
    program.push(0x40);
    program.push(10);
    kept(&mut program, "KERNEL", "LOCALALLOC", fixed);
    // MOV BX, AX; CMP WORD [BX+8], 0; MOV WORD [BX+8], 1234h
    program.raw(&[0x8B, 0xD8, 0x81, 0x7F, 8, 0, 0]);
    program.expect_equal();
    program.raw(&[0xC7, 0x47, 8, 0x34, 0x12]);
    // 動かせる塊: ハンドルは番地でなく、鍵を掛けると番地になる。
    program.push(0x42);
    program.push(20);
    kept(&mut program, "KERNEL", "LOCALALLOC", movable);
    program.call_on("KERNEL", "LOCALLOCK", movable);
    // MOV BX, AX; MOV WORD [BX+18], 5678h; ハンドルの指す欄も同じ番地。
    program.raw(&[0x8B, 0xD8, 0xC7, 0x47, 18, 0x78, 0x56]);
    program.raw(&[0x8B, 0x36]);
    program.raw(&movable.to_le_bytes());
    program.raw(&[0x3B, 0x1C]);
    program.expect_equal();
    program.call_on("KERNEL", "LOCALUNLOCK", movable);
    program.expect(Word::Ax, 0);
    // 広げても中身は残り、増えた所は 0。
    program.push_at(movable);
    program.push(200);
    program.push(0x42);
    program.call("KERNEL", "LOCALREALLOC");
    program.expect_same(Word::Ax, movable);
    program.call_on("KERNEL", "LOCALSIZE", movable);
    program.expect(Word::Ax, 200);
    program.call_on("KERNEL", "LOCALLOCK", movable);
    program.raw(&[0x8B, 0xD8, 0x81, 0x7F, 18, 0x78, 0x56]);
    program.expect_equal();
    program.raw(&[0x81, 0xBF, 198, 0, 0, 0]);
    program.expect_equal();
    // 旗だけを変える (LMEM_MODIFY)。
    program.push_at(fixed);
    program.push(0);
    program.push(0x80);
    program.call("KERNEL", "LOCALREALLOC");
    program.expect_same(Word::Ax, fixed);
    program.raw(&[0x8B, 0xD8, 0x81, 0x7F, 8, 0x34, 0x12]);
    program.expect_equal();
    // 取れない大きさは 0。
    program.push(0);
    program.push(0xFFF0);
    program.call("KERNEL", "LOCALALLOC");
    program.expect(Word::Ax, 0);
    // 放すと 0、もう無い塊なら渡したハンドル。
    for handle in [fixed, movable] {
        program.call_on("KERNEL", "LOCALFREE", handle);
        program.expect(Word::Ax, 0);
        program.call_on("KERNEL", "LOCALFREE", handle);
        program.expect_same(Word::Ax, handle);
    }
    // -1 は自動データ。
    program.raw(&[0x8C, 0x1E]);
    program.raw(&own.to_le_bytes());
    for name in ["LOCKSEGMENT", "UNLOCKSEGMENT"] {
        program.push(0xFFFF);
        program.call("KERNEL", name);
        program.expect_same(Word::Ax, own);
    }
    passes(program);
}

#[test]
fn the_global_heap_hands_out_selectors() {
    let mut program = Program::task();
    let [handle, far] = program.rooms([2, 4]);
    program.constant("KERNEL", "__AHINCR");
    program.expect(Word::Ax, 8);
    program.constant("KERNEL", "__AHSHIFT");
    program.expect(Word::Ax, 3);
    program.constant("KERNEL", "__WINFLAGS");
    // 保護モードの旗。
    program.raw(&[0x25, 0x01, 0x00]);
    program.expect(Word::Ax, 1);
    // 64 KiB を超える塊は、セレクターを刻みだけ進めた所に続く。
    program.push(0x42);
    program.push_long(0x1_8000);
    kept(&mut program, "KERNEL", "GLOBALALLOC", handle);
    program.call_on("KERNEL", "GLOBALLOCK", handle);
    program.store(Word::Ax, far);
    program.store(Word::Dx, far + 2);
    program.expect(Word::Ax, 0);
    // DX は AX | 1: MOV AX, [handle]; OR AX, 1; CMP AX, DX
    program.raw(&[0xA1]);
    program.raw(&handle.to_le_bytes());
    program.raw(&[0x0D, 1, 0, 0x3B, 0xC2]);
    program.expect_equal();
    let next = |program: &mut Program| {
        // MOV AX, [far+2]; ADD AX, 8; MOV ES, AX
        program.raw(&[0xA1]);
        program.raw(&(far + 2).to_le_bytes());
        program.raw(&[0x05, 8, 0, 0x8E, 0xC0]);
    };
    next(&mut program);
    // CMP WORD ES:[7FFEh], 0; MOV WORD ES:[7FFEh], 4321h
    program.raw(&[0x26, 0x81, 0x3E, 0xFE, 0x7F, 0, 0]);
    program.expect_equal();
    program.raw(&[0x26, 0xC7, 0x06, 0xFE, 0x7F, 0x21, 0x43]);
    program.call_on("KERNEL", "GLOBALUNLOCK", handle);
    program.expect(Word::Ax, 0);
    program.call_on("KERNEL", "GLOBALSIZE", handle);
    program.expect(Word::Ax, 0x8000);
    program.expect(Word::Dx, 1);
    // 広げてもハンドルと中身は同じ。
    program.push_at(handle);
    program.push_long(0x3_0000);
    program.push(0x42);
    program.call("KERNEL", "GLOBALREALLOC");
    program.expect_same(Word::Ax, handle);
    next(&mut program);
    program.raw(&[0x26, 0x81, 0x3E, 0xFE, 0x7F, 0x21, 0x43]);
    program.expect_equal();
    program.push_at(handle);
    program.push_long(0);
    program.push(0x82);
    program.call("KERNEL", "GLOBALREALLOC");
    program.expect_same(Word::Ax, handle);
    // 放すと 0、もう無い塊なら渡したハンドルで、鍵を掛けると 0。
    program.call_on("KERNEL", "GLOBALFREE", handle);
    program.expect(Word::Ax, 0);
    program.call_on("KERNEL", "GLOBALFREE", handle);
    program.expect_same(Word::Ax, handle);
    program.call_on("KERNEL", "GLOBALLOCK", handle);
    program.expect(Word::Dx, 0);
    // 固定の塊のハンドルはセレクターそのもの: MOV ES, AX; MOV BYTE ES:[15], 1
    program.push(0);
    program.push_long(16);
    program.call("KERNEL", "GLOBALALLOC");
    program.raw(&[0x8E, 0xC0, 0x26, 0xC6, 0x06, 15, 0, 1]);
    passes(program);
}

/// `USER.wsprintf` を C の呼び方で呼ぶ。引数は最後のものから積んでおき、書式と書く先も入れて `bytes` バイトを降ろす。
fn print(program: &mut Program, to: u16, format: u16, bytes: u8) {
    program.push_far(format);
    program.push_far(to);
    program.call("USER", "_WSPRINTF");
    // ADD SP, bytes
    program.raw(&[0x83, 0xC4, bytes]);
}

#[test]
fn strings_are_copied_and_formatted() {
    let mut program = Program::task();
    let from = program.data(b"copied\0");
    let to = program.room(64);
    program.push_far(to);
    program.push_far(from);
    program.call("KERNEL", "LSTRCPY");
    program.expect(Word::Ax, to);
    program.expect_data(to, b"copied\0");
    program.push_far(to);
    program.call("KERNEL", "LSTRLEN");
    program.expect(Word::Ax, 6);
    let format = program.data(b"%d|%u|%ld|%s|%c|%04x|%%\0");
    program.push(0xAB);
    program.push(u16::from(b'!'));
    program.push_far(from);
    program.push_long(100_000);
    program.push(65_535);
    program.push(65_535);
    print(&mut program, to, format, 24);
    let expected = b"-1|65535|100000|copied|!|00ab|%\0";
    program.expect(Word::Ax, u16::try_from(expected.len()).expect("長さ") - 1);
    program.expect_data(to, expected);
    // 無い初期化ファイルは既定の値。
    let (section, key, default, file, out) = (program.data(b"Game\0"), program.data(b"Best\0"), program.data(b"none\0"), program.data(b"small.ini\0"), program.room(16));
    for text in [section, key, default, out] {
        program.push_far(text);
    }
    program.push(16);
    program.push_far(file);
    program.call("KERNEL", "GETPRIVATEPROFILESTRING");
    program.expect(Word::Ax, 4);
    program.expect_data(out, b"none\0");
    passes(program);
}

#[test]
fn later_formats_stop() {
    for format in ["%S", "%ls", "%lc", "%I64d", "%wd", "%tc", "%p"] {
        let mut program = Program::task();
        let to = program.room(64);
        let format = program.data(format!("{format}\0").as_bytes());
        program.push_long(0);
        print(&mut program, to, format, 12);
        stops(program, "wsprintf", Win16Case::LaterFormat);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// 書いた数は、16 ビットの幅で読んだ Rust の書き方と同じ。
    #[test]
    fn numbers_are_printed_at_their_width(int: i16, word: u16, long: i32) {
        let mut program = Program::task();
        let to = program.room(64);
        let format = program.data(b"%d,%u,%ld\0");
        program.push_long(long.cast_unsigned());
        program.push(word);
        program.push(int.cast_unsigned());
        print(&mut program, to, format, 16);
        program.expect_data(to, format!("{int},{word},{long}\0").as_bytes());
        program.exit(0);
        prop_assert_eq!(run(program), End::Exited { code: 0, exception: None });
    }

    /// 局所ヒープの塊は、取る順と大きさがどうでも重ならず、書いた値を保つ。
    #[test]
    fn local_blocks_do_not_overlap(sizes in prop::collection::vec(((1_u16..100).prop_map(|half| half.wrapping_mul(2)), any::<bool>()), 1..12)) {
        let mut program = Program::task();
        let handles: Vec<u16> = sizes.iter().map(|_| program.room(2)).collect();
        let lock = |program: &mut Program, handle: u16| {
            program.call_on("KERNEL", "LOCALLOCK", handle);
            // MOV BX, AX
            program.raw(&[0x8B, 0xD8]);
        };
        for ((size, movable), handle) in sizes.iter().zip(&handles) {
            program.push(if *movable { 2 } else { 0 });
            program.push(*size);
            kept(&mut program, "KERNEL", "LOCALALLOC", *handle);
            lock(&mut program, *handle);
            // 頭と終わりに自分の番号を書く。
            for at in [0, size.wrapping_sub(2)] {
                program.raw(&[0xC7, 0x87]);
                program.raw(&at.to_le_bytes());
                program.raw(&handle.to_le_bytes());
            }
        }
        for ((size, _), handle) in sizes.iter().zip(&handles) {
            lock(&mut program, *handle);
            for at in [0, size.wrapping_sub(2)] {
                program.raw(&[0x81, 0xBF]);
                program.raw(&at.to_le_bytes());
                program.raw(&handle.to_le_bytes());
                program.expect_equal();
            }
        }
        program.exit(0);
        prop_assert_eq!(run(program), End::Exited { code: 0, exception: None });
    }
}

/// DOS の日付 (AH=2Ah) と時刻 (AH=2Ch) は地方時を返す。
#[test]
fn the_dos_clock_is_the_local_time() {
    let mut program = Program::task();
    // 2026-12-26 (土) 09:30:45.67 UTC は、日本の標準時で 18:30:45.67。
    program.raw(&[0xB4, 0x2A, 0xCD, 0x21]);
    program.expect(Word::Ax, 0x2A06);
    program.expect(Word::Cx, 2026);
    program.expect(Word::Dx, 0x0C1A);
    program.raw(&[0xB4, 0x2C, 0xCD, 0x21]);
    program.expect(Word::Cx, 0x121E);
    program.expect(Word::Dx, 0x2D43);
    program.exit(0);
    let behavior = Behavior { wall: WallClock { utc: 134_427_510_456_700_000, bias: -540 }, ..Behavior::default() };
    let exe = program.build().expect("組めるプログラム");
    let end = FakeHost::new(behavior).run(sake::run::Program::exe(&exe), Options::default()).end;
    assert_eq!(end, End::Exited { code: 0, exception: None });
}

#[test]
fn what_is_not_listed_is_named() {
    // 表に無い関数は、呼んだときに名前で止まる。
    let mut program = Program::task();
    program.call("KERNEL", "YIELD");
    assert_eq!(run(program), End::Unsupported(Unsupported::Import { module: "KERNEL".to_owned(), symbol: "YIELD".to_owned() }));
    let mut program = Program::task();
    program.raw(&[0xCD, 0x10]);
    assert_eq!(run(program), End::Unsupported(Unsupported::Interrupt(0x10)));
    let mut program = Program::task();
    program.raw(&[0xB4, 0x0E, 0xCD, 0x21]);
    assert_eq!(run(program), End::Unsupported(Unsupported::Interrupt(0x21)));
    // セグメントの無い far ポインター。
    for (name, first) in [("LSTRLEN", None), ("LSTRCPY", Some(()))] {
        let mut program = Program::task();
        if first.is_some() {
            program.push_long(0x7777_0000);
        }
        program.push_long(0x7777_0000);
        program.call("KERNEL", name);
        stops(program, "LPSTR", Win16Case::PointerOutside);
    }
    let mut program = Program::task();
    program.push(0);
    program.push_long(0x7777_0000);
    program.call("USER", "SETWINDOWTEXT");
    stops(program, "LPSTR", Win16Case::PointerOutside);
    let mut program = Program::task();
    program.push(0);
    program.push_long(0x7777_0000);
    program.call("USER", "GETCLIENTRECT");
    stops(program, "LPSTR", Win16Case::PointerOutside);
    // 形の対応が表に無いメッセージ (WM_COPYDATA: lParam の先の番地はプロセスをまたぐ)。
    let mut program = Program::task();
    program.push(0);
    program.push(0x004A);
    program.push(0);
    program.push_long(0);
    program.call("USER", "DEFWINDOWPROC");
    stops(program, "WindowProc", Win16Case::MessageShape);
}

#[test]
fn a_fault_ends_the_task() {
    let cases: [(&[u8], u32); 4] = [
        // MOV AX, 7777h; MOV ES, AX (配っていないセレクター)
        (&[0xB8, 0x77, 0x77, 0x8E, 0xC0], 0xC000_0005),
        // XOR CX, CX; DIV CX
        (&[0x33, 0xC9, 0xF7, 0xF1], 0xC000_0094),
        // UD2
        (&[0x0F, 0x0B], 0xC000_001D),
        // API の入口の、関数の無い所への far 呼び出し。
        (&[0x9A, 0x01, 0x40, 0x27, 0x00], 0xC000_0005),
    ];
    for (bytes, status) in cases {
        let mut program = Program::task();
        program.raw(bytes);
        program.exit(0);
        let end = run(program);
        assert!(matches!(&end, End::Exited { code, exception: Some(exception) } if (*code, exception.code) == (status, status)), "{bytes:x?}: {end:?}");
    }
}

#[test]
fn the_floating_point_library_starts_and_answers() {
    let mut program = Program::task();
    // MOV BX, 0: 始める。AX は 0、キャリーは下りる。
    program.raw(&[0xBB, 0x00, 0x00, 0xF9]);
    program.call("WIN87EM", "__FPMATH");
    program.expect(Word::Ax, 0);
    // MOV BX, 11: コプロセッサはある。
    program.raw(&[0xBB, 0x0B, 0x00]);
    program.call("WIN87EM", "__FPMATH");
    program.expect(Word::Ax, 1);
    // MOV BX, 2: 終える。
    program.raw(&[0xBB, 0x02, 0x00]);
    program.call("WIN87EM", "__FPMATH");
    program.exit(0);
    assert_eq!(run(program), End::Exited { code: 0, exception: None });
}
