//! 16 ビットのプログラムのタイマーの手続き。

use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::ne::{Program, Word};

use sake::end::End;
use sake::run::{CodePage, Options};
use sake_windows::Run;

/// WM_TIMER。
const TIMER: u16 = 0x0113;

/// `count` の語を 1 増やす。
fn count_up(program: &mut Program, count: u16) {
    // INC WORD [count]
    program.raw(&[0xFF, 0x06]);
    program.raw(&count.to_le_bytes());
}

#[test]
fn a_timer_procedure_is_called_by_dispatch() {
    let mut program = Program::new();
    let [address] = program.rooms([4]);
    let [id, message, count] = program.rooms([2, 18, 2]);
    let (procedure, start) = (program.label(), program.label());
    program.jump(start);
    // 手続き: HWND、WM_TIMER、番号、時刻。
    program.place(procedure);
    program.enter_procedure();
    let other = program.label();
    program.unless_message(TIMER, other);
    count_up(&mut program, count);
    program.place(other);
    program.leave_procedure();
    program.place(start);
    program.put_label(address, procedure);
    // SetTimer(NULL, 0, 10, procedure)
    program.push(0);
    program.push(0);
    program.push(10);
    program.push_far_at(address);
    program.call("USER", "SETTIMER");
    program.store(Word::Ax, id);
    for _ in 0..2 {
        program.push_far(message);
        for _ in 0..3 {
            program.push(0);
        }
        program.call("USER", "GETMESSAGE");
        program.expect(Word::Ax, 1);
        // MSG の lParam は渡した手続きの far の番地。
        program.raw(&[0xA1]);
        program.raw(&(message + 6).to_le_bytes());
        program.expect_same(Word::Ax, address);
        program.raw(&[0xA1]);
        program.raw(&(message + 8).to_le_bytes());
        program.expect_same(Word::Ax, address + 2);
        program.push_far(message);
        program.call("USER", "DISPATCHMESSAGE");
    }
    program.expect_data(count, &[2, 0]);
    program.push(0);
    program.push_at(id);
    program.call("USER", "KILLTIMER");
    program.expect(Word::Ax, 1);
    program.exit(0);
    let exe = program.build().expect("組めるプログラム");
    let options = Options { code_page: CodePage::Western, step_limit: 20_000_000, ..Options::default() };
    let end = FakeHost::new(Behavior::default()).run(sake::run::Program::exe(&exe), options).end;
    assert_eq!(end, End::Exited { code: 0, exception: None });
}
