//! 本物の Linux と比べる代わりに、決まった答えで確かめる試験 (どの機械でも走る)。

use sake_core::host::{StorageError, WallClock};
use sake_core::exec::Reference;
use sake_host_fake::{Behavior, FakeHost};
use sake_linux::disk::{Executable, home};
use sake_process::abort::Abort;
use sake_linux::end::{Case, End, Signal, Unsupported};
use sake_linux::input::{Arrival, Input, Span, Whole};
use sake_linux::machine::I386;
use sake_linux::machine::Machine as _;
use sake_linux::run::{Options, Outcome, Processes, Progress, run, run_between, spaces};
use sake_linux::stack::{Contents, Identity};
use sake_files::{Endpoint, Outbound, SocketName, Unreached};
use sake_testkit::linux;

/// 試験で実行するプロセス。
const IDENTITY: Identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };

/// 既定のホストの上で、引数の無い `exe` を実行した結果と標準出力。
#[cfg(test)]
fn start(exe: &[u8], input: &mut impl Input, options: Options) -> (Outcome, Vec<u8>) {
    let mut host = FakeHost::new(Behavior::default());
    let identity = IDENTITY;
    let contents = Contents { path: c"guest", arguments: &[c"guest"], environment: &[], identity };
    let outcome = run(&mut host, input, &mut home(identity, WallClock::FIXED, Executable { name: c"guest", contents: exe }).unwrap(), I386::new(&mut Reference), contents, options);
    (outcome, host.stdout().to_vec())
}

/// 小分けに届き、`fails` なら最後に失敗する入力。
struct Pieces {
    left: Vec<Vec<u8>>,
    fails: bool,
}

impl Input for Pieces {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        match self.left.first() {
            None if self.fails => Err(StorageError::AccessDenied),
            None => Ok(&[]),
            Some(piece) => Ok(piece),
        }
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        // 空の塊は、まだ届いていないこと。
        Ok(match self.left.first() {
            None => Arrival::Ended,
            Some(piece) if !piece.is_empty() => Arrival::Bytes,
            Some(_) => {
                self.left.remove(0);
                if limit.is_some() { Arrival::Nothing } else { self.wait(limit)? }
            }
        })
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        Ok(self.left.len() <= 1)
    }

    fn consume(&mut self, count: usize) {
        if let Some(piece) = self.left.first_mut() {
            piece.drain(..count);
            if piece.is_empty() {
                self.left.remove(0);
            }
        }
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        out.fill(1);
        Ok(())
    }
}

#[test]
fn reading_consumes_the_input_in_order() {
    let left: Vec<Vec<u8>> = [1usize, 5000, 20_000, 3].iter().map(|len| (0..*len).map(|at| u8::try_from((at * 7 + len) % 256).unwrap()).collect()).collect();
    let wanted = left.concat();
    let (outcome, out) = start(linux::CAT, &mut Pieces { left, fails: false }, Options::default());
    assert_eq!((outcome.end, out), (End::Exited(0), wanted));
}

/// poll(先頭の一つ, `timeout`) の答えと起きたことを、終了コードにして返す: 答え × 16 と、起きたことの下位 4 ビットか、終わりなら 8。
#[test]
fn polling_waits_for_the_input() {
    // mov eax, 168; mov ebx, esp; mov ecx, 1; mov edx, timeout; push events; push 0; mov ebx, esp; int 0x80
    // shl eax, 4; mov ebx, [esp + 6]; test bl, 0x10; je +3; or ebx, 8; and ebx, 0xF; or ebx, eax; mov eax, 1; int 0x80
    let polled = |events: u8, timeout: u32, left: &[&[u8]]| {
        let mut code = vec![0x6A, events, 0x6A, 0, 0xB8, 168, 0, 0, 0, 0x89, 0xE3, 0xB9, 1, 0, 0, 0, 0xBA];
        code.extend(timeout.to_le_bytes());
        code.extend([0xCD, 0x80, 0xC1, 0xE0, 4, 0x0F, 0xB7, 0x5C, 0x24, 6, 0xF6, 0xC3, 0x10, 0x74, 3, 0x83, 0xCB, 8, 0x83, 0xE3, 0xF, 0x09, 0xC3, 0xB8, 1, 0, 0, 0, 0xCD, 0x80]);
        let mut input = Pieces { left: left.iter().map(|piece| piece.to_vec()).collect(), fails: false };
        start(&image(&code), &mut input, Options::default()).0.end
    };
    // 届くまで待つ、時間が過ぎる、終わっている、待たない。
    assert_eq!(polled(1, u32::MAX, &[b"", b"abc"]), End::Exited(0x11));
    assert_eq!(polled(1, 5, &[b"", b"abc"]), End::Exited(0));
    assert_eq!(polled(1, 5, &[]), End::Exited(0x18));
    assert_eq!(polled(0, 0, &[b"abc"]), End::Exited(0));
    // 届いたバイトを読まずに終わりを待つ。
    assert_eq!(polled(0, u32::MAX, &[b"abc"]), End::Unsupported(Unsupported::Use { call: 168, case: Case::EndlessPoll }));
}

/// 子が標準入力を読むあいだ親が待つと、届くまで全体が待ち、届いた分から子が進む。
#[test]
fn a_process_waits_for_input_that_arrives_late() {
    let mut host = FakeHost::new(Behavior::default());
    let identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };
    let contents = Contents { path: c"guest", arguments: &[c"guest", c"fed"], environment: &[], identity };
    let mut disk = home(identity, WallClock::FIXED, Executable { name: c"guest", contents: linux::PROCESS }).unwrap();
    let mut input = Pieces { left: [&b""[..], b"abc", b"", b"de"].iter().map(|piece| piece.to_vec()).collect(), fails: false };
    let outcome = run(&mut host, &mut input, &mut disk, I386::new(&mut Reference), contents, Options::default());
    assert_eq!(outcome.end, End::Exited(0));
    assert_eq!(String::from_utf8_lossy(host.stdout()), "arrived 1\ntotal 5\nsum 495\nend 0\nwaited 1\nstatus 0\n");
}

/// `yields` なら、届いていない入力はホストで待たずに呼ぶ側へ戻り、届いた後で続きから読む。
#[test]
fn a_yielding_run_returns_to_the_caller_until_input_arrives() {
    let mut host = FakeHost::new(Behavior::default());
    let identity = IDENTITY;
    let contents = Contents { path: c"guest", arguments: &[c"guest"], environment: &[], identity };
    let mut disk = home(identity, WallClock::FIXED, Executable { name: c"guest", contents: linux::CAT }).unwrap();
    let options = Options { yields: true, ..Options::default() };
    let mut input = Pieces { left: [&b""[..], b"", b"", b"", b"abc", b"", b"", b"", b"de"].iter().map(|piece| piece.to_vec()).collect(), fails: false };
    let mut reference = Reference;
    let mut machine = I386::new(&mut reference);
    let mut spaces = spaces(&mut host, machine.begin(), options.limits).unwrap();
    let mut processes = Processes::load(&mut spaces, &mut host, &mut input, &mut disk, machine, contents, options).unwrap();
    let mut waited = 0;
    let end = loop {
        match processes.advance(&mut spaces, &mut host, &mut input, &mut disk, options).unwrap() {
            Progress::Ran => {}
            Progress::Waiting => waited += 1,
            Progress::Over(end) => break end,
        }
    };
    assert_eq!((end, host.stdout(), waited > 0), (End::Exited(0), &b"abcde"[..], true));
}

#[test]
fn a_failing_input_stops_the_run() {
    let (outcome, out) = start(linux::CAT, &mut Pieces { left: vec![b"abc".to_vec()], fails: true }, Options::default());
    assert_eq!((outcome.end, out), (End::Host(StorageError::AccessDenied), b"abc".to_vec()));
}

#[test]
fn empty_selectors_come_back_from_a_system_call_as_zero() {
    // FS と GS に、特権の付いた空のセレクタを書いてからシステムコールを呼ぶ (guest/linux/segment.c)。
    let operations = [[2u32, 1, 0, 0, 0, 0], [3, 2, 0, 0, 0, 0], [1, 12, 0, 0, 0, 0]];
    let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
    let (outcome, out) = start(linux::SEGMENT, &mut Whole(&input), Options::default());
    let out = String::from_utf8(out).unwrap();
    assert_eq!((outcome.end, out.ends_with("es-cs 002b0023\nss-ds 002b002b\nfs-gs 00000000\n")), (End::Exited(0), true), "{out}");
}

#[test]
fn pipe_controls_without_an_answer_stop_with_their_name() {
    // mov eax, 54; mov ebx, 1; mov ecx, 命令; int 0x80
    for command in [0x541Bu32, 0x5421, 0x5452, 0x5460, 0x5400, 0, u32::MAX] {
        let mut code = vec![0xB8, 54, 0, 0, 0, 0xBB, 1, 0, 0, 0, 0xB9];
        code.extend(command.to_le_bytes());
        code.extend([0xCD, 0x80]);
        let (outcome, _) = start(&image(&code), &mut Whole(&[]), Options::default());
        assert_eq!(outcome.end, End::Unsupported(Unsupported::Use { call: 54, case: Case::PipeControl }), "{command:#x}");
    }
}

/// 書けない所 (命令のページ) に区間の並びを届けると、名乗る版の Linux と同じく SIGSEGV で終わる。
#[test]
fn an_unwritable_section_ends_the_program() {
    // mov eax, 386; mov ebx, 0x08048000; mov ecx, 32; xor edx, edx; mov esi, 5; int 0x80
    let code = [0xB8, 0x82, 1, 0, 0, 0xBB, 0, 0x80, 4, 8, 0xB9, 32, 0, 0, 0, 0x31, 0xD2, 0xBE, 5, 0, 0, 0, 0xCD, 0x80];
    let (outcome, _) = start(&image(&code), &mut Whole(&[]), Options::default());
    assert_eq!(outcome.end, End::Signaled(Signal::SEGMENTATION));
}

#[test]
fn the_step_limit_stops_an_endless_program() {
    // jmp $
    let (outcome, _) = start(&image(&[0xEB, 0xFE]), &mut Whole(&[]), Options { step_limit: 1234, ..Options::default() });
    assert_eq!((outcome.end, outcome.steps), (End::Aborted(Abort::StepLimit), 1234));
}

#[test]
fn uses_without_an_answer_stop_with_their_name() {
    let mapping = |flags: u32, file: u32| [0u32, 0, 0x1000, 5, flags, file];
    let cases = [
        (mapping(0x4_0022, 0), 192, Case::HugePages),
        (mapping(0x2022, 0), 192, Case::Locked),
        (mapping(0x122, 0), 192, Case::GrowsDown),
        (mapping(0x2, 0), 192, Case::PipeMapping),
        ([2, 0x40_0000, 0x1000, 0x0100_0001, 0, 0], 125, Case::GrowingProtection),
    ];
    for (operation, call, case) in cases {
        let input: Vec<u8> = operation.iter().flat_map(|word| word.to_le_bytes()).collect();
        let (outcome, _) = start(linux::MEMORY, &mut Whole(&input), Options::default());
        assert_eq!(outcome.end, End::Unsupported(Unsupported::Use { call, case }));
    }
}

/// 触れたページだけが内容を持つ: 大きく取っても、置く内容は触れた所の周りだけ。
#[test]
fn only_touched_pages_take_room() {
    let input: Vec<u8> = [[0u32, 0, 0x7000_0000, 3, 0x22, u32::MAX], [4, 0xF7FF_D000, 0, 0, 0, 0]].iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
    let (outcome, out) = start(linux::MEMORY, &mut Whole(&input), Options::default());
    assert_eq!(outcome.end, End::Exited(0));
    assert!(out.ends_with(b"answer 87ffe000\nanswer 00000001\n"), "{}", String::from_utf8_lossy(&out));
    assert!(outcome.peak_guest_bytes < 0x10_0000, "{}", outcome.peak_guest_bytes);
}

#[test]
fn unknown_calls_stop_with_their_number() {
    // mov eax, 26; int 0x80 (ptrace)
    let code = [0xB8, 26, 0, 0, 0, 0xCD, 0x80];
    let exe = image(&code);
    let (outcome, _) = start(&exe, &mut Whole(&[]), Options::default());
    assert_eq!(outcome.end, End::Unsupported(Unsupported::Call(26)));
    assert_eq!(outcome.steps, 2);
}

/// 命令 `code` だけの実行ファイル (ヘッダの後ろが、ちょうど一ページの終わりまで命令の並びに見える)。
fn image(code: &[u8]) -> Vec<u8> {
    const PAGE: u32 = sake_mem::guest::PAGE;
    let mut exe = b"\x7fELF\x01\x01\x01".to_vec();
    exe.resize(16, 0);
    exe.extend([2u16, 3].iter().flat_map(|half| half.to_le_bytes()));
    exe.extend([1u32, 0x0804_8054, 52, 0, 0].iter().flat_map(|word| word.to_le_bytes()));
    exe.extend([52u16, 32, 1, 0, 0, 0].iter().flat_map(|half| half.to_le_bytes()));
    exe.extend([1u32, 0, 0x0804_8000, 0x0804_8000, PAGE, PAGE, 5, PAGE].iter().flat_map(|word| word.to_le_bytes()));
    exe.extend(code);
    exe.resize(sake_mem::guest::host_len(PAGE), 0);
    exe
}

#[test]
fn a_datagram_queue_holds_eleven_by_default() {
    let mut host = FakeHost::new(Behavior::default());
    let contents = Contents { path: c"guest", arguments: &[c"guest", c"queues"], environment: &[], identity: IDENTITY };
    let mut disk = home(IDENTITY, WallClock::FIXED, Executable { name: c"guest", contents: linux::PROCESS }).unwrap();
    let outcome = run(&mut host, &mut Whole(b""), &mut disk, I386::new(&mut Reference), contents, Options::default());
    assert_eq!(outcome.end, End::Exited(0));
    let wanted = "bind 0\nconnect 0\nqueue 11\nfull -11\nconnected while full -11\npolled full 0\nafter the read 1\nwaited 1\nstatus 0\ndone 0\n";
    assert_eq!(String::from_utf8_lossy(host.stdout()), wanted);
}

#[test]
fn a_host_peer_is_served_between_the_turns() {
    let mut host = FakeHost::new(Behavior::default());
    let identity = IDENTITY;
    let contents = Contents { path: c"guest", arguments: &[c"guest", c"hosted"], environment: &[], identity };
    let mut disk = home(identity, WallClock::FIXED, Executable { name: c"guest", contents: linux::PROCESS }).unwrap();
    let listener = disk.host_listen(SocketName::Abstract(b"host")).unwrap();
    let options = Options { yields: true, ..Options::default() };
    let mut executor = Reference;
    let mut machine = I386::new(&mut executor);
    let mut kernel = spaces(&mut host, machine.begin(), options.limits).unwrap();
    let mut input = Whole(b"");
    let mut processes = Processes::load(&mut kernel, &mut host, &mut input, &mut disk, machine, contents, options).unwrap();
    let mut accepted = None;
    let mut received = Vec::new();
    let end = loop {
        match processes.advance(&mut kernel, &mut host, &mut input, &mut disk, options).unwrap() {
            Progress::Ran => {}
            Progress::Waiting => {
                if accepted.is_none() {
                    accepted = disk.host_accept(&listener).unwrap();
                }
                let socket = accepted.take().expect("接続を待たずに待った");
                let mut piece = [0; 16];
                let count = disk.host_receive(&socket, &mut piece).unwrap();
                received.extend_from_slice(&piece[..count]);
                disk.host_send(&socket, b"pong").unwrap();
                disk.host_close(socket).unwrap();
            }
            Progress::Over(end) => break end,
        }
    };
    assert_eq!(end, End::Exited(0));
    assert_eq!(received, b"ping");
    assert_eq!(String::from_utf8_lossy(host.stdout()), "connect 0\nsend 4\nanswer 4\npong\nend 0\n");
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(16))]

    // 呼ぶ側の返事がどれだけ遅くても、ゲストが見るものは同じ。
    #[test]
    fn a_connection_leaves_the_machine_through_the_caller(late in 0u32..20) {
        let mut host = FakeHost::new(Behavior::default());
        let contents = Contents { path: c"guest", arguments: &[c"guest", c"outbound"], environment: &[], identity: IDENTITY };
        let mut disk = home(IDENTITY, WallClock::FIXED, Executable { name: c"guest", contents: linux::PROCESS }).unwrap();
        disk.wire().open([192, 0, 2, 2]);
        let here = Endpoint { address: [198, 51, 100, 2], port: 40000 };
        let mut remote = None;
        let mut received = Vec::new();
        let mut turns = 0u32;
        let options = Options { yields: true, ..Options::default() };
        let outcome = run_between(&mut host, &mut Whole(b""), &mut disk, I386::new(&mut Reference), contents, options, |_, _, disk, _| {
            turns = turns.saturating_add(1);
            if turns <= late {
                return Ok(());
            }
            for (dialer, to) in disk.wire().dials() {
                if to.port == 7 {
                    remote = disk.wire().dialled(dialer, here).unwrap();
                } else {
                    disk.wire().unreached(dialer, Unreached::Refused);
                }
            }
            let mut piece = [0; 16];
            match remote.as_ref().map(|socket| disk.wire().receive(socket, &mut piece)) {
                Some(Ok(0)) => {
                    let socket = remote.take().unwrap();
                    disk.wire().send(&socket, b"pong").unwrap();
                    disk.wire().close(socket);
                }
                Some(Ok(count)) => received.extend_from_slice(&piece[..count]),
                Some(Err(_)) | None => {}
            }
            Ok(())
        });
        proptest::prop_assert_eq!(outcome.end, End::Exited(0));
        proptest::prop_assert_eq!(received, b"ping");
        let out = String::from_utf8_lossy(host.stdout()).into_owned();
        proptest::prop_assert!(out.starts_with("connect 0\n") && out.ends_with("send 4\nshut 0\npong\nend 0\nrefused -111\n"), "{}", out);
    }
}
