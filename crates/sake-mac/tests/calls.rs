//! 本物の macOS 26 の、システムコールの答えとの照合。
//!
//! ファイルの操作の列 14,509 件 (sake-files の tests/macos) は、番号・旗・errno・ゲストのメモリの受け渡しまで通して比べる。
//! メモリの操作の列 2,444 件 (macos/memory.txt) は、確かめていない使い方に当たる所まで比べる。

#[cfg(test)]
mod common;

#[cfg(test)]
mod calls {
    use sake_ordered::BTreeMap;
    use std::collections::VecDeque;

    use proptest::prelude::*;

    use kome::{Access, AddrWidth, Instant, InstanceId, Kernel, Limits, ProcessId, Resource};
    use sake_core::host::{Clock as _, StorageError, WallClock};
    use sake_cpu::Flags;
    use sake_files::Files;
    use sake_files::store::InMemory;
    use sake_guestmem::region::VecRegion;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_mac::calls::{Service, StandardPipe, Libc, Pending};
    use sake_mac::input::{Arrival, Input, Span};
    use sake_mac::end::{Case, End, Unsupported};
    use sake_mac::mman::{Layout, ProcessMemory};
    use sake_process::abort::Abort;
    use sake_process::space::Spaces;
    use sake_x64::{Cpu, Reg};

    use crate::common::{files, hex};

    const SUITES: [&str; 6] = [
        include_str!("../../sake-files/tests/macos/open.txt"),
        include_str!("../../sake-files/tests/macos/names.txt"),
        include_str!("../../sake-files/tests/macos/descriptors.txt"),
        include_str!("../../sake-files/tests/macos/rights.txt"),
        include_str!("../../sake-files/tests/macos/programs.txt"),
        include_str!("macos/terminal.txt"),
    ];

    /// 操作の名前・番号・引数の種類 (i 数、s 名前、b 書くバイト列、o 読む場所)。
    /// 端末の設定を聞く ioctl の命令。
    const TIOCGETA: u64 = 0x4048_7413;
    const CALLS: [(&str, u32, &str); 27] = [
        ("isatty", 54, "ig"),
        ("read", 3, "io"),
        ("write", 4, "ib"),
        ("open", 5, "sii"),
        ("close", 6, "i"),
        ("link", 9, "ss"),
        ("unlink", 10, "s"),
        ("chdir", 12, "s"),
        ("chmod", 15, "si"),
        ("access", 33, "si"),
        ("dup", 41, "i"),
        ("pipe", 42, ""),
        ("symlink", 57, "ss"),
        ("readlink", 58, "so"),
        ("umask", 60, "i"),
        ("dup2", 90, "ii"),
        ("fcntl", 92, "iii"),
        ("fsync", 95, "i"),
        ("rename", 128, "ss"),
        ("mkdir", 136, "si"),
        ("rmdir", 137, "s"),
        ("pread", 153, "ioi"),
        ("pwrite", 154, "ibi"),
        ("lseek", 199, "iii"),
        ("truncate", 200, "si"),
        ("ftruncate", 201, "ii"),
        ("fchdir", 13, "i"),
    ];

    const DATA: u64 = 0x1_0000_0000;
    const SIZE: u64 = 0x1_0000;
    /// 読む場所の始まり。
    const OUT: u64 = DATA + 0x8000;

    /// page zero だけの番地。
    struct Empty {
        spaces: Spaces<VecRegion>,
        process: ProcessId,
        layout: Layout,
    }

    impl Empty {
        fn new(limits: Limits) -> Empty {
            let (spaces, process) = Spaces::alone(Kernel::new(InstanceId::new(1), limits).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
            Empty { spaces, process, layout: Layout::new(1 << 32) }
        }

        fn view(&mut self) -> ProcessMemory<'_, VecRegion> {
            ProcessMemory { space: self.spaces.of(self.process), layout: &mut self.layout }
        }
    }

    /// 分かれて届く標準入力。次の分は、前の分を読み切って読もうとしたときに届く。
    struct Parts {
        now: &'static [u8],
        later: VecDeque<&'static [u8]>,
    }

    impl Parts {
        fn new(parts: &[&'static [u8]]) -> Parts {
            let mut later: VecDeque<_> = parts.iter().copied().collect();
            Parts { now: later.pop_front().unwrap_or_default(), later }
        }

        /// 書く側が `part` を送る。最初の分は、すぐに届いている。
        fn feed(&mut self, part: &'static [u8]) {
            if self.now.is_empty() && self.later.is_empty() {
                self.now = part;
            } else {
                self.later.push_back(part);
            }
        }
    }

    impl Input for Parts {
        fn arrived(&mut self) -> Result<&[u8], StorageError> {
            if self.now.is_empty() {
                self.now = self.later.pop_front().unwrap_or_default();
            }
            Ok(self.now)
        }

        fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
            // (限りなく待てば、次の分が届く)
            if limit.is_none() && self.now.is_empty() {
                self.now = self.later.pop_front().unwrap_or_default();
            }
            Ok(match (self.now.is_empty(), self.later.is_empty()) {
                (false, _) => Arrival::Bytes,
                (true, true) => Arrival::Ended,
                (true, false) => Arrival::Nothing,
            })
        }

        fn closed(&mut self) -> Result<bool, StorageError> {
            Ok(self.later.is_empty())
        }

        fn consume(&mut self, count: usize) {
            self.now = self.now.get(count..).unwrap_or_default();
        }

        fn random(&mut self, _out: &mut [u8]) -> Result<(), StorageError> {
            Err(StorageError::Failed)
        }
    }

    struct Guest {
        memory: Empty,
        files: Files<InMemory>,
        host: FakeHost,
        input: Parts,
        pipe: StandardPipe,
        libc: Libc,
        pending: Pending,
    }

    impl Guest {
        fn new() -> Guest {
            let mut guest = Guest { memory: Empty::new(Limits::DEFAULT), files: files(), host: FakeHost::new(Behavior::default()), input: Parts::new(&[b"abcdef"]), pipe: StandardPipe::default(), libc: Libc::default(), pending: Pending::default() };
            assert_eq!(guest.call(197, &[DATA, SIZE, 3, 0x1012, u64::MAX, 0]), Ok(Ok((DATA, 0))));
            guest
        }

        fn put(&mut self, at: u64, data: &[u8]) {
            assert_eq!(self.memory.view().copy_out(&mut self.files, at, data), Ok(data.len()));
        }

        fn get(&mut self, at: u64, size: usize) -> Vec<u8> {
            let mut out = vec![0; size];
            assert_eq!(self.memory.view().copy_in(&mut self.files, at, &mut out), Ok(size));
            out
        }

        fn once(&mut self, cpu: &mut Cpu) -> Result<sake_mac::calls::Outcome, End> {
            Service { memory: self.memory.view(), files: &mut self.files, host: &mut self.host, input: &mut self.input, pipe: &mut self.pipe, libc: &mut self.libc, pending: &mut self.pending }.call(cpu)
        }

        fn call(&mut self, number: u32, arguments: &[u64]) -> Result<Result<(u64, u64), u64>, End> {
            let mut cpu = Cpu::new(0x1000);
            // (引数の無いレジスタは、RDX が変わらないことを見るための値)
            cpu.set_reg(Reg::Rdx, 0x5555);
            start(&mut cpu, number, arguments);
            // (実行の統括と同じく、待てと言われれば待って同じ呼び出しを行う)
            loop {
                match self.once(&mut cpu)? {
                    sake_mac::calls::Outcome::Wait => {
                        self.input.wait(None).unwrap();
                    }
                    // (スレッドの呼び出しは libSystem からだけで、ここでは呼ばない)
                    outcome @ (sake_mac::calls::Outcome::Continue | sake_mac::calls::Outcome::Exit(_) | sake_mac::calls::Outcome::Signaled(_) | sake_mac::calls::Outcome::Spawn(_) | sake_mac::calls::Outcome::Blocked | sake_mac::calls::Outcome::Over | sake_mac::calls::Outcome::Yield) => {
                        assert_eq!(outcome, sake_mac::calls::Outcome::Continue);
                        break;
                    }
                }
            }
            let (first, second) = (cpu.reg(Reg::Rax), cpu.reg(Reg::Rdx));
            Ok(if cpu.flags.any(Flags::CF) { Err(first) } else { Ok((first, second)) })
        }

        /// ファイル `name` (一文字) を作り、"hello" を書いた客。記述子は 3。"hello" は `DATA + 0x100` にも残る。
        fn with_hello(name: u8, mode: u64) -> Guest {
            let mut guest = Guest::new();
            guest.put(DATA, &[name, 0]);
            guest.put(DATA + 0x100, b"hello");
            assert_eq!(guest.call(5, &[DATA, 0x202, mode]), Ok(Ok((3, 0))));
            assert_eq!(guest.call(4, &[3, DATA + 0x100, 5]), Ok(Ok((5, 0))));
            guest
        }

        /// 組 stdin の一行を行い、macOS の答えの書き方にする。
        fn standard_line(&mut self, words: &[&str]) -> String {
            let numbers: Vec<u64> = words.iter().skip(1).map(|word| if *word == "x" { 0 } else { number_of(word) }).collect();
            // (読む先は、`take` と `mmap` では対応づけの場所、他は `OUT`)
            const REGION: u64 = 1 << 36;
            let answer = match (words[0], numbers.as_slice()) {
                ("pages", []) => {
                    return match self.memory.view().copy_in(&mut self.files, REGION, &mut [0]) {
                        Ok(1) => format!("w{} - - - - - - - - - - - - - - -", self.get(REGION, 1)[0]),
                        other => format!("{other:?}"),
                    };
                }
                ("fstat", &[fd]) => self.call(339, &[fd, OUT]).map(|answer| {
                    answer.map(|_| {
                        let stat = self.get(OUT, 144);
                        let mode = u16::from_le_bytes([stat[4], stat[5]]);
                        format!("0 mode 0{mode:o} links {} size {}", u16::from_le_bytes([stat[6], stat[7]]), long(&stat, 96))
                    })
                }),
                ("read", &[fd, size]) => self.call(3, &[fd, OUT, size]).map(|answer| answer.map(|(count, _)| format!("{count} {}", hex(&self.get(OUT, count.try_into().unwrap()))))),
                ("take", &[fd, at, size]) => self.plain(3, &[fd, REGION.wrapping_add(at), size]),
                ("lseek", &[fd, offset, whence]) => self.plain(199, &[fd, offset, whence]),
                ("pread", &[fd, size, offset]) => self.plain(153, &[fd, OUT, size, offset]),
                ("write", &[fd, _]) => self.plain(4, &[fd, DATA, 1]),
                ("fcntl", &[fd, command, value]) => self.plain(92, &[fd, command, value]),
                ("fsync", &[fd]) => self.plain(95, &[fd]),
                ("isatty", &[fd]) => self.plain(54, &[fd, TIOCGETA]),
                ("mmap", &[at, size, protection, flags, fd, offset]) => self.call(197, &[REGION.wrapping_add(at), size, protection, flags, fd, offset]).map(|answer| answer.map(|(place, _)| place.wrapping_sub(REGION).to_string())),
                ("dup", &[fd]) => self.plain(41, &[fd]),
                ("close", &[fd]) => self.plain(6, &[fd]),
                _ => panic!("知らない行 {words:?}"),
            };
            match answer {
                Err(end) => format!("{end:?}"),
                Ok(Err(errno)) => format!("errno {errno}"),
                Ok(Ok(answer)) => answer,
            }
        }

        /// 数を一つ答える呼び出し。
        fn plain(&mut self, number: u32, arguments: &[u64]) -> Result<Result<String, u64>, End> {
            self.call(number, arguments).map(|answer| answer.map(|(first, _)| first.to_string()))
        }

        /// 列の一行を行い、macOS の答えの書き方にする。
        fn line(&mut self, words: &[&str]) -> String {
            let (name, number, kinds) = CALLS.into_iter().find(|(name, ..)| *name == words[0]).unwrap();
            let (mut arguments, mut at, mut words) = (Vec::new(), DATA, words[1..].iter());
            for kind in kinds.bytes() {
                let word = if kind == b'g' { "" } else { *words.next().unwrap() };
                match kind {
                    b'i' => arguments.push(number_of(word)),
                    // (`isatty` が ioctl に渡す命令。列には書かれない)
                    b'g' => arguments.push(TIOCGETA),
                    b'o' => arguments.extend([OUT, number_of(word)]),
                    _ => {
                        let text = if word == "''" { "" } else { word };
                        self.put(at, format!("{text}\0").as_bytes());
                        arguments.push(at);
                        at = at.checked_add(0x1000).unwrap();
                        if kind == b'b' {
                            arguments.push(text.len().try_into().unwrap());
                        }
                    }
                }
            }
            match self.call(number, &arguments) {
                Err(end) => format!("{end:?}"),
                Ok(Err(errno)) => format!("errno {errno}"),
                Ok(Ok((first, second))) if name == "pipe" => format!("{first} {second}"),
                Ok(Ok((first, 0))) if kinds.contains('o') => {
                    format!("{first} {}", hex(&self.get(OUT, first.try_into().unwrap())))
                }
                Ok(Ok((first, 0))) => first.cast_signed().to_string(),
                Ok(Ok(other)) => format!("RDX が 0 でない {other:x?}"),
            }
        }
    }

    fn number_of(word: &str) -> u64 {
        let (digits, negative) = word.strip_prefix('-').map_or((word, false), |digits| (digits, true));
        let (digits, base) = match digits.strip_prefix("0x") {
            Some(digits) => (digits, 16),
            None if digits.len() > 1 && digits.starts_with('0') => (digits, 8),
            None => (digits, 10),
        };
        let size = u64::from_str_radix(digits, base).unwrap();
        if negative { size.wrapping_neg() } else { size }
    }

    /// 記録の一行の、操作と答え。`stat` の答えの形は、時刻を持つファイルの層で確かめるので飛ばす。
    fn recorded(line: &str) -> Option<(&str, Vec<&str>, &str)> {
        let (operation, expected) = line.split_once(" = ").unwrap();
        let words: Vec<&str> = operation.split_ascii_whitespace().collect();
        (!words[0].ends_with("stat")).then_some((operation, words, expected))
    }

    #[test]
    fn every_call_answers_as_macos_did() {
        let (mut cases, mut wrong) = (0, Vec::new());
        for suite in SUITES {
            let (mut guest, mut case) = (Guest::new(), "");
            for line in suite.lines() {
                if let Some(name) = line.strip_prefix("case ") {
                    // (アドレス空間は使い回し、ファイルと記述子だけを新しくする)
                    guest.files = files();
                    case = name;
                    cases += 1;
                    continue;
                }
                let Some((operation, words, expected)) = recorded(line) else { continue };
                let answer = guest.line(&words);
                if answer != expected {
                    wrong.push(format!("{case}: {operation}: {answer} (macOS は {expected})"));
                }
            }
        }
        assert_eq!(cases, 14_513);
        assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }

    /// 記録したメモリの操作の番地 0。
    const REGION: u64 = 0x5000_0000_0000;

    impl Guest {
        /// メモリの操作の一行の答え。他の操作は [`Guest::line`]。
        fn memory_line(&mut self, words: &[&str]) -> Result<String, End> {
            let at = |word: &str| REGION.wrapping_add(number_of(word));
            let (number, arguments) = match *words {
                ["pages"] => {
                    let pages: Vec<String> = (REGION..REGION + 0x1_0000).step_by(0x1000).map(|page| self.page(page)).collect();
                    return Ok(pages.join(" "));
                }
                ["mmap", hint, size, protection, flags, fd, offset] => (197, vec![at(hint), number_of(size), number_of(protection), number_of(flags), number_of(fd), number_of(offset)]),
                ["munmap", from, size] => (73, vec![at(from), number_of(size)]),
                ["mprotect", from, size, protection] => (74, vec![at(from), number_of(size), number_of(protection)]),
                ["msync", from, size, flags] => (65, vec![at(from), number_of(size), number_of(flags)]),
                ["fill", fd, to, count, offset] => (153, vec![number_of(fd), at(to), number_of(count), number_of(offset)]),
                ["spill", fd, from, count, offset] => (154, vec![number_of(fd), at(from), number_of(count), number_of(offset)]),
                _ => return Ok(self.line(words)),
            };
            Ok(match self.call(number, &arguments)? {
                Err(errno) => format!("errno {errno}"),
                Ok((0, 0)) if number == 197 => "null".to_owned(),
                Ok((place, 0)) if number == 197 => {
                    let place = place.wrapping_sub(REGION).cast_signed();
                    if (-0x4_0000..0x4_0000).contains(&place) { place.to_string() } else { "elsewhere".to_owned() }
                }
                Ok((answer, 0)) => answer.to_string(),
                Ok(other) => format!("RDX が 0 でない {other:x?}"),
            })
        }

        /// ページの見え方: 読めるか、書けるかと、先頭のバイト。書けるページには最後のバイトを書いて戻す。
        fn page(&mut self, at: u64) -> String {
            let (mut first, mut last, end) = ([0], [0], at | 0xFFF);
            if self.memory.view().copy_in(&mut self.files, at, &mut first) != Ok(1) {
                return "-".to_owned();
            }
            assert_eq!(self.memory.view().copy_in(&mut self.files, end, &mut last), Ok(1));
            let kind = if self.memory.view().copy_out(&mut self.files, end, &last) == Ok(1) { 'w' } else { 'r' };
            format!("{kind}{}", first[0])
        }
    }

    #[test]
    fn memory_answers_as_macos_did() {
        let (mut whole, mut stopped, mut wrong) = (0, BTreeMap::new(), Vec::new());
        for case in include_str!("macos/memory.txt").split("case ").skip(1) {
            let (name, lines) = case.split_once('\n').unwrap();
            let mut guest = Guest::new();
            let mut end = None;
            for line in lines.lines() {
                let Some((operation, words, expected)) = recorded(line) else { continue };
                match guest.memory_line(&words) {
                    Ok(answer) if answer == expected => {}
                    Ok(answer) => wrong.push(format!("{name}: {operation}: {answer} (macOS は {expected})")),
                    Err(why) => {
                        end = Some(why);
                        break;
                    }
                }
            }
            match end {
                None => whole += 1,
                Some(End::Unsupported(why)) => *stopped.entry(format!("{why:?}")).or_insert(0) += 1,
                Some(end) => wrong.push(format!("{name}: {end:?}")),
            }
        }
        assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
        // 他は、コードの署名に当たる所まで比べた
        assert_eq!((whole, stopped), (2438, BTreeMap::from([("Use(74, Signing)".to_owned(), 6)])));
    }

    #[test]
    fn a_process_is_who_it_says() {
        let mut guest = Guest::new();
        let mut number = |number| guest.call(number, &[]).unwrap().unwrap().0;
        let [pid, parent, user, effective_user, group, effective_group] = [20, 39, 24, 25, 47, 43].map(&mut number);
        assert_eq!((pid, parent, user, effective_user, group, effective_group), (2, 1, 501, 501, 20, 20));
        // macOS の記録 (kikizake mac/cases/process.txt) の関係
        assert!(user == effective_user && group == effective_group && pid > 1 && parent > 0 && pid != parent);
        // 作ったファイルは利用者のもの
        guest.put(DATA, b"who\0");
        assert_eq!(guest.call(5, &[DATA, 0x202, 0o644]), Ok(Ok((3, 0))));
        assert_eq!(guest.call(339, &[3, OUT]), Ok(Ok((0, 0))));
        let stat = guest.get(OUT, 144);
        assert_eq!(u64::from(u32::from_le_bytes([stat[16], stat[17], stat[18], stat[19]])), effective_user);
    }

    /// `cpu` のレジスタを、`number` の呼び出しを始める形にする。
    fn start(cpu: &mut Cpu, number: u32, arguments: &[u64]) {
        cpu.set_reg(Reg::Rax, u64::from((2_u32 << 24).checked_add(number).unwrap()));
        for (reg, value) in [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].into_iter().zip(arguments) {
            cpu.set_reg(reg, *value);
        }
    }

    /// `number` の呼び出しを始めた CPU。
    fn calling(number: u32, arguments: &[u64]) -> Cpu {
        let mut cpu = Cpu::new(0x1000);
        start(&mut cpu, number, arguments);
        cpu
    }

    #[test]
    fn outside_connections_wait_for_the_host() {
        use sake_mac::calls::Outcome;
        use sake_net_core::inet::Endpoint;
        use sake_net_core::inet::outbound::Outbound;
        use sake_net_core::inet::attempts::Unreached;

        const MORE: u64 = DATA + SIZE;
        const LONG: u64 = 6 << 20;
        let mut guest = Guest::new();
        // 10.0.0.1:7
        guest.put(DATA, &[16, 2, 0, 7, 10, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        // 引き受ける前は、ネットワークに届かない
        assert_eq!(guest.call(97, &[2, 1, 0]), Ok(Ok((3, 0))));
        assert_eq!(guest.call(98, &[3, DATA, 16]), Ok(Err(51)));
        guest.files.wire().open([10, 0, 0, 2]);
        let mut connect = calling(98, &[3, DATA, 16]);
        assert_eq!(guest.once(&mut connect), Ok(Outcome::Wait));
        let dials = guest.files.wire().dials();
        assert_eq!(dials.len(), 1);
        assert_eq!(guest.once(&mut connect), Ok(Outcome::Wait));
        let [(dialer, _)] = <[_; 1]>::try_from(dials).unwrap();
        let socket = guest.files.wire().dialled(dialer, Endpoint { address: [10, 0, 0, 2], port: 50000 }).unwrap().unwrap();
        assert_eq!(guest.once(&mut connect), Ok(Outcome::Continue));
        assert_eq!((connect.reg(Reg::Rax), connect.flags.any(Flags::CF)), (0, false));
        // 外が読むまで、長い送りは戻らない
        assert_eq!(guest.call(197, &[MORE, 8 << 20, 3, 0x1012, u64::MAX, 0]), Ok(Ok((MORE, 0))));
        let data: Vec<u8> = (0..=250).cycle().take(usize::try_from(LONG).unwrap()).collect();
        guest.put(MORE, &data);
        let mut send = calling(133, &[3, MORE, LONG, 0, 0, 0]);
        let (mut arrived, mut waits) = (Vec::new(), 0);
        let mut piece = vec![0; 1 << 16];
        loop {
            let outcome = guest.once(&mut send).unwrap();
            while let Ok(count) = guest.files.wire().receive(&socket, &mut piece) {
                assert_ne!(count, 0);
                arrived.extend_from_slice(&piece[..count]);
            }
            if outcome == Outcome::Continue {
                break;
            }
            waits += 1;
            assert!(waits < 1000);
        }
        assert!(waits > 0);
        assert_eq!((send.reg(Reg::Rax), arrived == data), (LONG, true));
        // 返事が来るまで受け取りは待ち、来れば受け取る
        let woken = |guest: &mut Guest, mut waiting: Cpu, data: &[u8]| {
            assert_eq!(guest.once(&mut waiting), Ok(Outcome::Wait));
            assert_eq!(guest.files.wire().send(&socket, data), Ok(data.len()));
            assert_eq!(guest.once(&mut waiting), Ok(Outcome::Continue));
            waiting.reg(Reg::Rax)
        };
        assert_eq!((woken(&mut guest, calling(29, &[3, OUT, 4, 0, 0, 0]), b"pong"), guest.get(OUT, 4)), (4, b"pong".to_vec()));
        // 外の相手を待つ poll は呼ぶ側に返し、届けば起きたことを、期限が過ぎれば 0 を答える
        guest.put(OUT, &[3, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!((woken(&mut guest, calling(230, &[OUT, 1, 1000]), b"!"), guest.get(OUT + 6, 2)), (1, vec![1, 0]));
        assert_eq!(guest.call(29, &[3, OUT + 16, 4, 0, 0, 0]), Ok(Ok((1, 0))));
        let mut late = calling(230, &[OUT, 1, 5]);
        assert_eq!(guest.once(&mut late), Ok(Outcome::Wait));
        assert_eq!(guest.once(&mut late), Ok(Outcome::Wait));
        let over = Instant::from_nanos(guest.host.now().nanos().saturating_add(5_000_000));
        guest.host.sleep_until(over);
        assert_eq!(guest.once(&mut late), Ok(Outcome::Continue));
        assert_eq!((late.reg(Reg::Rax), guest.get(OUT + 6, 2)), (0, vec![0, 0]));
        // 届かなかった接続は、一度目が理由を、二度目はつながっていると答える
        assert_eq!(guest.call(97, &[2, 1, 0]), Ok(Ok((4, 0))));
        let mut refused = calling(98, &[4, DATA, 16]);
        assert_eq!(guest.once(&mut refused), Ok(Outcome::Wait));
        for (dialer, _) in guest.files.wire().dials() {
            guest.files.wire().unreached(dialer, Unreached::Refused);
        }
        assert_eq!(guest.once(&mut refused), Ok(Outcome::Continue));
        assert_eq!((refused.reg(Reg::Rax), refused.flags.any(Flags::CF)), (61, true));
        assert_eq!(guest.call(98, &[4, DATA, 16]), Ok(Err(56)));
    }

    #[test]
    fn unknown_calls_stop_with_their_number() {
        let mut guest = Guest::new();
        assert_eq!(guest.call(999, &[]), Err(End::Unsupported(Unsupported::Call(0x200_03E7))));
        assert_eq!(guest.call(1 << 24, &[]), Err(End::Unsupported(Unsupported::Call(3 << 24))));
        // 引数で番号を渡す形でも同じ番号
        assert_eq!(guest.call(0, &[999]), Err(End::Unsupported(Unsupported::Call(0x200_03E7))));
        assert_eq!(guest.call(0, &[60, 0o77]), Ok(Ok((0o22, 0))));
        assert_eq!(guest.call(5, &[DATA, 0x10]), Err(End::Unsupported(Unsupported::Use(5, Case::Flags))));
        // 端末の設定を聞く命令の他は確かめていない。無い記述子は先に断る
        assert_eq!(guest.call(54, &[0, 0x4008_7468, OUT]), Err(End::Unsupported(Unsupported::Use(54, Case::Command))));
        assert_eq!(guest.call(54, &[9, 0x4008_7468, OUT]), Ok(Err(9)));
        // 出力の先も端末ではない
        assert_eq!(guest.call(54, &[1, TIOCGETA, OUT]), Ok(Err(25)));
        assert_eq!(guest.call(12, &[0]), Err(End::Unsupported(Unsupported::Use(12, Case::Address))));
        // 種類の違う呼び出し (Mach)
        let mut cpu = Cpu::new(0);
        cpu.set_reg(Reg::Rax, 0x100_001A);
        let end = Service { memory: guest.memory.view(), files: &mut guest.files, host: &mut guest.host, input: &mut guest.input, pipe: &mut guest.pipe, libc: &mut guest.libc, pending: &mut Pending::default() }.call(&mut cpu);
        assert_eq!(end, Err(End::Unsupported(Unsupported::Call(0x100_001A))));
    }

    #[test]
    fn answers_reach_the_right_registers_and_outlets() {
        let mut guest = Guest::new();
        guest.put(DATA, b".\0abc");
        // ディレクトリを開き、その記述子で入る (O_DIRECTORY)
        assert_eq!(guest.call(5, &[DATA, 0x10_0000]), Ok(Ok((3, 0))));
        assert_eq!(guest.call(13, &[3]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(13, &[4]), Ok(Err(9)));
        // 向きの合わない標準の記述子
        assert_eq!(guest.call(4, &[0, DATA, 5]), Ok(Err(9)));
        assert_eq!(guest.call(3, &[1, OUT, 5]), Ok(Err(9)));
        assert_eq!(guest.call(4, &[1, DATA, 1]), Ok(Ok((1, 0))));
        assert_eq!(guest.call(4, &[2, DATA + 2, 3]), Ok(Ok((3, 0))));
        assert_eq!((guest.host.stdout(), guest.host.stderr()), (b".".as_slice(), b"abc".as_slice()));
        // どの版にも無い命令 (201 から) は断り、他の知らない命令は止まる
        for (fd, error) in [(3, 25), (5, 9)] {
            assert_eq!(guest.call(92, &[fd, 201, 0]), Ok(Err(error)));
            assert_eq!(guest.call(92, &[fd, 200, 0]), Err(End::Unsupported(Unsupported::Use(92, Case::Command))));
            let pipe = guest.call(42, &[]);
            assert!(pipe == Ok(Ok((4, 5))) || fd == 5, "{pipe:?}");
        }
        // 答えは CF だけを変える
        for (number, carry) in [(0x200_0006, Flags::CF), (0x200_003C, 0)] {
            let mut cpu = Cpu::new(0);
            cpu.set_reg(Reg::Rax, number);
            cpu.set_reg(Reg::Rdi, 60);
            cpu.flags = Flags::from_bits(Flags::DF | Flags::ZF | Flags::CF);
            Service { memory: guest.memory.view(), files: &mut guest.files, host: &mut guest.host, input: &mut guest.input, pipe: &mut guest.pipe, libc: &mut guest.libc, pending: &mut Pending::default() }.call(&mut cpu).unwrap();
            assert_eq!(cpu.flags, Flags::from_bits(Flags::DF | Flags::ZF | carry));
        }
    }

    #[test]
    fn a_transfer_takes_only_what_is_there() {
        let mut guest = Guest::new();
        let data: Vec<u8> = (0..=250).cycle().take(0x7000 * 2 + 5).collect();
        let length = u64::try_from(data.len()).unwrap();
        guest.put(DATA + 0x10, &data);
        guest.put(DATA, b"f\0");
        assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
        // 長さの上限。無い番地へ届く長さは、ある所までしか用意せずに断る
        assert_eq!(guest.call(4, &[1, DATA, 0x8000_0000]), Ok(Err(22)));
        assert_eq!(guest.call(4, &[1, DATA, 0x7FFF_FFFF]), Ok(Err(14)));
        assert_eq!(guest.call(4, &[3, DATA + 0x10, length]), Ok(Ok((length, 0))));
        assert_eq!(guest.call(3, &[3, DATA, 0x8000_0000]), Ok(Err(22)));
        guest.put(DATA + 0x10, &vec![0; data.len()]);
        assert_eq!(guest.call(153, &[3, DATA + 0x10, 0x7FFF_FFFF, 0]), Ok(Ok((length, 0))));
        assert_eq!(guest.get(DATA + 0x10, data.len()), data);
        // 書けない番地へ読むと何が残るかは、本物で確かめていない
        assert_eq!(guest.call(199, &[3, 0, 0]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(3, &[3, DATA + SIZE, 1]), Err(End::Unsupported(Unsupported::Use(3, Case::Address))));
        // 終わりでは 0
        assert_eq!(guest.call(199, &[3, 0, 2]), Ok(Ok((length, 0))));
        assert_eq!(guest.call(3, &[3, DATA, 0x7FFF_FFFF]), Ok(Ok((0, 0))));
        // 一切れ (64 KiB) より長い書き込み
        assert_eq!(guest.call(197, &[DATA + SIZE, 2 * SIZE, 3, 0x1012, u64::MAX, 0]), Ok(Ok((DATA + SIZE, 0))));
        guest.put(DATA + SIZE, &[9; 100]);
        assert_eq!(guest.call(4, &[1, DATA, 2 * SIZE + 3]), Ok(Ok((2 * SIZE + 3, 0))));
        let written = guest.host.stdout();
        assert_eq!((written.len(), &written[0x10..][..data.len()], &written[0x1_0000..][..101]), (0x2_0003, data.as_slice(), [&[9; 100][..], &[0]].concat().as_slice()));
    }

    /// 内容を置く資源が尽きれば、errno にはせずに止まる。
    #[test]
    fn memory_out_of_resources_stops() {
        let stopped = End::Aborted(Abort::Limit(Resource::Mappings));
        for limit in 1..6 {
            let mut guest = Guest { memory: Empty::new(Limits::DEFAULT.with_mappings(limit)), files: files(), host: FakeHost::new(Behavior::default()), input: Parts::new(&[b"abcdef"]), pipe: StandardPipe::default(), libc: Libc::default(), pending: Pending::default() };
            let fixed = |at: u64, size: u64, fd: u64, flags: u64| [at, size, 3, flags, fd, 0];
            assert_eq!(guest.call(197, &fixed(DATA, 1 << 20, u64::MAX, 0x1012)), Ok(Ok((DATA, 0))));
            guest.put(DATA, b"f\0");
            assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
            // 離れた所に触れるか、途中を外すか、ファイルを置くたびに、対応が一つずつ増える
            let mut ends = Vec::new();
            ends.push(guest.memory.view().copy_out(&mut guest.files, DATA + 0x8_0000, b"x").map_err(End::from).map(|_| ()));
            ends.push(guest.memory.view().copy_in(&mut guest.files, DATA + 0xC_0000, &mut [0]).map_err(End::from).map(|_| ()));
            ends.push(guest.memory.view().touch(&mut guest.files, DATA + 0x4_0000, Access::Read).map(|signal| assert_eq!(signal, None)));
            ends.push(guest.call(73, &[DATA + 0x1000, 0x1000]).map(|answer| assert_eq!(answer, Ok((0, 0)))));
            ends.push(guest.call(197, &fixed(REGION, 0x1000, 3, 0x12)).map(|answer| assert_eq!(answer, Ok((REGION, 0)))));
            // (ファイルはまだ空で、書いたときに内容を置く)
            ends.push(guest.call(4, &[3, DATA, 1]).map(|answer| assert_eq!(answer, Ok((1, 0)))));
            let done = ends.iter().take_while(|end| end.is_ok()).count();
            assert!(ends.iter().all(|end| end.is_ok() || *end == Err(stopped)), "{ends:?}");
            assert_eq!(done, [0, 1, 2, 3, 5][usize::try_from(limit).unwrap() - 1], "{ends:?}");
            // 外せなければ、内容はそのまま
            assert_eq!(guest.get(DATA, 2), b"f\0");
        }
    }

    /// `MAP_TPRO` の対応づけは、書く権限を求めても読めるだけ。
    #[test]
    fn a_protected_mapping_only_reads() {
        let mut guest = Guest::new();
        assert_eq!(guest.call(197, &[REGION, 0x1000, 3, 0x8_1012, u64::MAX, 0]), Ok(Ok((REGION, 0))));
        assert_eq!(guest.memory.view().copy_out(&mut guest.files, REGION, b"x"), Ok(0));
        assert_eq!(guest.get(REGION, 1), [0]);
    }

    /// 本物で確かめていない使い方は、答えを作らずに止まる。
    #[test]
    fn unmeasured_mappings_stop() {
        let mut guest = Guest::new();
        guest.put(DATA, b"f\0");
        assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
        let anonymous = |at: u64, flags: u64| [at, 0x1000, 3, flags, u64::MAX, 0];
        for (number, arguments, case) in [
            (197, anonymous(0x1000, 0x1002), Case::LowAddress),
            (197, anonymous(0, 0x1012), Case::LowAddress),
            (197, anonymous(0, 0x9002), Case::LowAddress),
            (73, [0, 0x1000, 0, 0, 0, 0], Case::PageZero),
            (74, [0, 0x1000, 1, 0, 0, 0], Case::PageZero),
            (65, [0, 0x1000, 0, 0, 0, 0], Case::PageZero),
            (74, [DATA, 0x1000, 0x20, 0, 0, 0], Case::Signing),
        ] {
            assert_eq!(guest.call(number, &arguments), Err(End::Unsupported(Unsupported::Use(number, case))), "{arguments:x?}");
        }
        assert_eq!(guest.call(0, &[197, 0, 0x1000, 3, 0x1002, u64::MAX]), Err(End::Unsupported(Unsupported::Use(197, Case::SixthArgument))));
        // 番地を選ばなければ、page zero のすぐ上の空き
        assert_eq!(guest.call(197, &anonymous(0, 0x1002)), Ok(Ok((DATA + SIZE, 0))));
    }

    /// 共有する対応づけとファイルは、どちらから書いても同じ内容。記述子と名前が無くなっても対応づけは残り、終わるときに
    /// 書いたものはファイルにある。
    #[test]
    fn shared_mappings_follow_the_file() {
        const AT: u64 = DATA + 0x2_0000;
        let mut guest = Guest::with_hello(b'f', 0o600);
        assert_eq!(guest.call(197, &[AT, 0x1000, 3, 0x11, 3, 0]), Ok(Ok((AT, 0))));
        assert_eq!(guest.get(AT, 6), b"hello\0");
        // 対応づけへ書いたものは、次の読み出しが見る
        guest.put(AT, b"HE");
        assert_eq!(guest.call(153, &[3, OUT, 5, 0]), Ok(Ok((5, 0))));
        assert_eq!(guest.get(OUT, 5), b"HEllo");
        // ファイルへ書いたものは、対応づけが見る
        assert_eq!(guest.call(154, &[3, DATA + 0x100, 5, 5]), Ok(Ok((5, 0))));
        assert_eq!(guest.get(AT, 10), b"HEllohello");
        assert_eq!(guest.call(6, &[3]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(10, &[DATA]), Ok(Ok((0, 0))));
        guest.put(AT + 1, b"i");
        assert_eq!(guest.get(AT, 3), b"Hil");
        // 名前の無いファイルも、対応づけが終わるまで内容がある
        assert_eq!(guest.memory.view().leave(&mut guest.files), Ok(()));
        assert_eq!(guest.files.audit(), Ok(()));
        assert_eq!(guest.memory.view().copy_in(&mut guest.files, AT, &mut [0]), Ok(0));
    }

    /// ディレクトリの列挙は、struct dirent の並びと、読み始めた位置と、終わりの旗を書く。
    #[test]
    fn a_directory_is_listed_as_dirents() {
        let mut guest = Guest::new();
        guest.put(DATA, b"Ab\0");
        guest.put(DATA + 0x10, b".\0");
        assert_eq!(guest.call(5, &[DATA, 0x201, 0o600]), Ok(Ok((3, 0))));
        assert_eq!(guest.call(5, &[DATA + 0x10, 0, 0]), Ok(Ok((4, 0))));
        assert_eq!(guest.call(344, &[4, OUT, 1024, OUT + 0x1000]), Ok(Ok((96, 0))));
        // 三つ目は名前 "Ab" の普通のファイル: 番号の後に、d_seekoff 0、長さ 32、名前の長さ 2、種類 8
        let third = guest.get(OUT + 64, 32);
        assert_eq!(third[8..24], [0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 2, 0, 8, b'A', b'b', 0]);
        assert_eq!(guest.get(OUT + 1020, 4), [1, 0, 0, 0]);
        assert_eq!(guest.get(OUT + 0x1000, 8), [0; 8]);
        assert_eq!(guest.call(344, &[3, OUT, 1024, OUT + 0x1000]), Ok(Err(22)));
    }

    /// 8 バイトの数を読む。
    fn long(data: &[u8], at: usize) -> i64 {
        i64::from_le_bytes(data.get(at..).unwrap().first_chunk().copied().unwrap())
    }

    /// stat64 の系は XNU の並びの struct stat を書き、utimes の系は struct timeval を読む。
    #[test]
    fn stat_and_times_reach_the_guest() {
        let mut guest = Guest::with_hello(b'a', 0o640);
        assert_eq!(guest.call(338, &[DATA, OUT]), Ok(Ok((0, 0))));
        let stat = guest.get(OUT, 144);
        // st_mode, st_nlink, st_uid, st_size, st_blocks, st_blksize
        assert_eq!(stat[4..8], [0xA0, 0x81, 1, 0]);
        assert_eq!(stat[16..20], 501_u32.to_le_bytes());
        assert_eq!((long(&stat, 96), long(&stat, 104), long(&stat, 112)), (5, 8, 4096));
        assert!(long(&stat, 80) > 0, "作った時刻はホストの壁時計");
        // 読んだ時刻 -5 秒、変えた時刻 7 秒と 150 万マイクロ秒
        let timevals: Vec<u8> = [-5_i64, 0, 7, 1_500_000].iter().flat_map(|value| value.to_le_bytes()).collect();
        guest.put(DATA + 0x200, &timevals);
        assert_eq!(guest.call(138, &[DATA, DATA + 0x200]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(340, &[DATA, OUT]), Ok(Ok((0, 0))));
        let stat = guest.get(OUT, 144);
        assert_eq!((long(&stat, 32), long(&stat, 40), long(&stat, 48), long(&stat, 56)), (-5, 0, 8, 500_000_000));
        // 番地が 0 なら今の時刻
        assert_eq!(guest.call(139, &[3, 0]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(339, &[3, OUT]), Ok(Ok((0, 0))));
        assert!(long(&guest.get(OUT, 144), 48) > 8);
        assert_eq!(guest.call(138, &[DATA, 1]), Ok(Err(14)));
        assert_eq!(guest.call(338, &[DATA, 1]), Ok(Err(14)));
        // パイプ: 大きさは待っている長さ、塊は PIPE_SIZE
        assert_eq!(guest.call(42, &[]), Ok(Ok((4, 5))));
        assert_eq!(guest.call(4, &[5, DATA + 0x100, 5]), Ok(Ok((5, 0))));
        assert_eq!(guest.call(339, &[4, OUT]), Ok(Ok((0, 0))));
        let stat = guest.get(OUT, 144);
        assert_eq!(stat[4..8], [0xB0, 0x11, 0, 0]);
        assert_eq!((long(&stat, 96), long(&stat, 104), long(&stat, 112)), (5, 1, 16384));
        assert_eq!(guest.call(139, &[4, 0]), Ok(Err(22)));
    }

    /// 標準入力は、頼んだ長さまで、届いた順に渡す。終わりなら 0。
    #[test]
    fn standard_input_is_read_in_order() {
        let mut guest = Guest::new();
        assert_eq!(guest.call(3, &[0, OUT, 0]), Ok(Ok((0, 0))));
        assert_eq!(guest.call(3, &[0, OUT, 4]), Ok(Ok((4, 0))));
        assert_eq!(guest.get(OUT, 5), b"abcd\0");
        // 写しても同じ標準入力
        assert_eq!(guest.call(41, &[0]), Ok(Ok((3, 0))));
        assert_eq!(guest.call(3, &[3, OUT, 16]), Ok(Ok((2, 0))));
        assert_eq!(guest.get(OUT, 2), b"ef");
        assert_eq!(guest.call(3, &[0, OUT, 16]), Ok(Ok((0, 0))));
        // 書けない番地は、何も読まずに EFAULT
        let mut guest = Guest::new();
        assert_eq!(guest.call(3, &[0, 1, 4]), Ok(Err(14)));
        assert_eq!(guest.call(3, &[0, OUT, 2]), Ok(Ok((2, 0))));
        // 書くだけの口は読めない
        assert_eq!(guest.call(3, &[1, OUT, 4]), Ok(Err(9)));
    }

    /// 組の行を順に行い、比べた数と、違った行を返す。
    fn standard_suite(guest: &mut Guest, suite: &'static str) -> (usize, Vec<String>) {
        let (mut compared, mut wrong) = (0_usize, Vec::new());
        for line in suite.lines() {
            if let Some(part) = line.strip_prefix("feed ") {
                guest.input.feed(part.as_bytes());
                continue;
            }
            if line.starts_with("case ") {
                continue;
            }
            let (operation, expected) = line.split_once(" = ").unwrap();
            let words: Vec<&str> = operation.split_ascii_whitespace().collect();
            compared = compared.saturating_add(1);
            let answer = guest.standard_line(&words);
            if answer != expected {
                wrong.push(format!("{operation}: {answer} (macOS は {expected})"));
            }
        }
        (compared, wrong)
    }

    /// kikizake の組 stdin: 分かれて届く標準入力への呼び出しは、macOS と同じ答え。
    #[test]
    fn standard_input_is_read_as_on_macos() {
        let mut guest = Guest::new();
        guest.input = Parts::new(&[]);
        assert_eq!(standard_suite(&mut guest, include_str!("macos/stdin.txt")), (26, Vec::new()));
    }

    /// kikizake の組 output: 標準出力と標準エラー出力への呼び出しは、macOS と同じ答え。
    #[test]
    fn standard_output_answers_as_on_macos() {
        assert_eq!(standard_suite(&mut Guest::new(), include_str!("macos/output.txt")), (15, Vec::new()));
    }

    /// 書く側の時刻は、作った時刻のままの読んだ時刻と、書くたびに進む変えた時刻。
    #[test]
    fn standard_output_keeps_the_times_of_its_writes() {
        const SECOND: u64 = 10_000_000;
        let mut guest = Guest::new();
        // (`seconds` 秒に始めるホストに替えて、時刻を聞くか書くかする)
        let at = |seconds: u64| {
            let utc = WallClock::EPOCH_1970.saturating_add(seconds.saturating_mul(SECOND));
            FakeHost::new(Behavior { wall: WallClock { utc, ..Behavior::default().wall }, ..Behavior::default() })
        };
        let times = |guest: &mut Guest| {
            assert_eq!(guest.call(339, &[1, OUT]), Ok(Ok((0, 0))));
            let stat = guest.get(OUT, 144);
            [long(&stat, 32), long(&stat, 48), long(&stat, 64)]
        };
        guest.host = at(1);
        assert_eq!(times(&mut guest), [1, 1, 1]);
        guest.host = at(6);
        assert_eq!(guest.call(4, &[2, DATA, 1]), Ok(Ok((1, 0))));
        guest.host = at(9);
        assert_eq!(times(&mut guest), [1, 6, 6]);
    }

    /// 何も届いていない標準入力の読み出しは、レジスタもメモリも変えずに待てと答える。届けば同じ呼び出しで読める。
    #[test]
    fn a_read_of_nothing_yet_changes_nothing() {
        let mut guest = Guest::new();
        guest.input = Parts::new(&[b"", b"xy"]);
        let mut cpu = Cpu::new(0x1000);
        for (reg, value) in [(Reg::Rax, (2 << 24) + 3), (Reg::Rdi, 0), (Reg::Rsi, OUT), (Reg::Rdx, 5)] {
            cpu.set_reg(reg, value);
        }
        let before = cpu;
        assert_eq!(guest.once(&mut cpu), Ok(sake_mac::calls::Outcome::Wait));
        assert_eq!(cpu, before);
        assert_eq!(guest.get(OUT, 2), [0, 0]);
        guest.input.wait(None).unwrap();
        assert_eq!(guest.once(&mut cpu), Ok(sake_mac::calls::Outcome::Continue));
        assert_eq!(cpu.reg(Reg::Rax), 2);
        assert_eq!(guest.get(OUT, 2), b"xy");
    }

    /// 性質の試験で読ませる中身。
    const TEXT: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        /// どこで分かれて届いても、どの長さで読んでも、途中で触れられない番地へ読んでも、読めた並びは送った中身で、終わりの後は 0。
        #[test]
        fn standard_input_survives_any_arrival(cuts in prop::collection::vec(0..TEXT.len(), 0..8), reads in prop::collection::vec((0_u64..20, prop::bool::weighted(0.2)), 0..40)) {
            let mut ends = cuts;
            ends.extend([0, TEXT.len()]);
            ends.sort_unstable();
            ends.dedup();
            let parts: Vec<&[u8]> = ends.windows(2).filter_map(|pair| TEXT.get(pair[0]..pair[1])).collect();
            let mut guest = Guest::new();
            guest.input = Parts::new(&parts);
            let (mut got, mut next) = (Vec::new(), parts.iter().copied());
            let mut waiting: &[u8] = &[];
            for (size, bad) in reads.into_iter().chain(std::iter::repeat_n((7, false), TEXT.len().saturating_add(2))) {
                if size > 0 && waiting.is_empty() {
                    waiting = next.next().unwrap_or_default();
                }
                let taken = waiting.len().min(usize::try_from(size).unwrap());
                let answer = guest.call(3, &[0, if bad { 0x10 } else { OUT }, size]).unwrap();
                if bad && taken > 0 {
                    prop_assert_eq!(answer, Err(14));
                    continue;
                }
                let (count, _) = answer.unwrap();
                prop_assert_eq!(usize::try_from(count).unwrap(), taken);
                let bytes = if taken == 0 { Vec::new() } else { guest.get(OUT, taken) };
                got.extend(bytes);
                waiting = waiting.get(taken..).unwrap_or_default();
            }
            prop_assert_eq!(got.as_slice(), TEXT);
            prop_assert_eq!(guest.call(3, &[0, OUT, 1]), Ok(Ok((0, 0))));
        }
    }
}
