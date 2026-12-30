//! 記録の一行の操作を客に行わせ、macOS の答えの書き方にする。

use sake_mac::end::End;

use crate::common::hex;
use crate::guest::{DATA, Guest, OUT, REGION, TIOCGETA, long};

/// 操作の名前・番号・引数の種類 (i 数、s 名前、b 書くバイト列、o 読む場所)。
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

impl Guest {
        /// 組 stdin の一行を行い、macOS の答えの書き方にする。
        pub(crate) fn standard_line(&mut self, words: &[&str]) -> String {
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

        /// 列の一行を行い、macOS の答えの書き方にする。
        pub(crate) fn line(&mut self, words: &[&str]) -> String {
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

        /// メモリの操作の一行の答え。他の操作は [`Guest::line`]。
        pub(crate) fn memory_line(&mut self, words: &[&str]) -> Result<String, End> {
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

pub(crate) fn number_of(word: &str) -> u64 {
    let (digits, negative) = word.strip_prefix('-').map_or((word, false), |digits| (digits, true));
    let (digits, base) = match digits.strip_prefix("0x") {
        Some(digits) => (digits, 16),
        None if digits.len() > 1 && digits.starts_with('0') => (digits, 8),
        None => (digits, 10),
    };
    let size = u64::from_str_radix(digits, base).unwrap();
    if negative { size.wrapping_neg() } else { size }
}
