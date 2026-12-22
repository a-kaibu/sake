//! 本物の macOS が 488 個の実行ファイルに出した答えとの照合。
//!
//! `macos/loads.txt` (ファイル) と `macos/answers.txt` (macOS 26.7.3 の答え) は komodaru/kikizake の
//! `mac/cases/loads.txt` と `mac/golden/loads/stdout.txt` の写し (8b57e09)。ファイルの中のプログラムは自分のメモリを書き出し、
//! 書き込み、呼び出す。答えは `errno <番号>`、`signal <番号> <出力>`、`exit <値> <出力>`。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod macos {
use std::fmt::Write as _;

use proptest::prelude::*;
use sake_macho::{END, Image, PAGE, Refusal, Region, Rights, load};

const FILES: &str = include_str!("macos/loads.txt");
const ANSWERS: &str = include_str!("macos/answers.txt");

/// 十六進の並び。
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

/// 名前と内容。
fn files() -> Vec<(&'static str, Vec<u8>)> {
    let mut all: Vec<(&str, Vec<u8>)> = Vec::new();
    for line in FILES.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["case", name] => all.push((name, Vec::new())),
            ["file", size] => all.last_mut().unwrap().1 = vec![0; size.parse().unwrap()],
            ["at", at, data] => {
                let (at, data): (usize, _) = (at.parse().unwrap(), unhex(data));
                all.last_mut().unwrap().1[at..][..data.len()].copy_from_slice(&data);
            }
            ["run" | "end"] | [] => {}
            [first, ..] => assert!(first.starts_with('#'), "知らない行: {line}"),
        }
    }
    all
}

/// 終わり方: `exit` か `signal` と、その番号。
type Ending = (&'static str, u32);
/// 権限の無い番地 (SIGBUS) と、何も無い番地 (SIGSEGV)。
const FORBIDDEN: Ending = ("signal", 10);
const ABSENT: Ending = ("signal", 11);

/// ファイルの中のプログラムを動かすもの。kikizake の `mac/src/macho.rs` が書く命令だけを知る。
struct Machine<'a> {
    image: &'a Image<'a>,
    stored: Vec<(u64, u8)>,
    returns: Vec<u64>,
    at: u64,
    rax: u64,
    rsi: u64,
    edi: u32,
    edx: u32,
    failed: u32,
    carry: bool,
    out: String,
}

impl<'a> Machine<'a> {
    fn region(&self, at: u64, may: fn(Rights) -> bool) -> Result<&'a Region<'a>, Ending> {
        let region = self.image.regions.iter().find(|region| (region.start..region.end()).contains(&at)).ok_or(ABSENT)?;
        if may(region.rights) { Ok(region) } else { Err(FORBIDDEN) }
    }
    fn byte(&self, at: u64, may: fn(Rights) -> bool) -> Result<u8, Ending> {
        let region = self.region(at, may)?;
        let first = region.bytes.get(usize::try_from(at.checked_sub(region.start).unwrap()).unwrap()).copied().unwrap_or(0);
        Ok(self.stored.iter().rev().find(|stored| stored.0 == at).map_or(first, |stored| stored.1))
    }
    fn next<const N: usize>(&mut self) -> Result<[u8; N], Ending> {
        let mut bytes = [0; N];
        for byte in &mut bytes {
            *byte = self.byte(self.at, Rights::executes)?;
            self.at = self.at.checked_add(1).ok_or(ABSENT)?;
        }
        Ok(bytes)
    }
    fn step(&mut self) -> Result<(), Ending> {
        match self.next::<1>()?[0] {
            // xor r12d, r12d; adc r12d, r12d
            0x45 => match self.next()? {
                [0x31, 0xE4] => self.failed = 0,
                [0x11, 0xE4] => self.failed = self.failed << 1 | u32::from(self.carry),
                other => panic!("45 {other:x?}"),
            },
            // mov edi, r12d
            0x44 => {
                assert_eq!(self.next()?, [0x89, 0xE7]);
                self.edi = self.failed;
            }
            0xBF => self.edi = u32::from_le_bytes(self.next()?),
            0xBA => self.edx = u32::from_le_bytes(self.next()?),
            0xB8 => self.rax = u32::from_le_bytes(self.next()?).into(),
            0x48 => match self.next()? {
                [0xBE] => self.rsi = u64::from_le_bytes(self.next()?),
                [0xB8] => self.rax = u64::from_le_bytes(self.next()?),
                other => panic!("48 {other:x?}"),
            },
            // mov byte [rax], imm8
            0xC6 => {
                let [mode, value] = self.next()?;
                assert_eq!(mode, 0);
                self.region(self.rax, Rights::writes)?;
                self.stored.push((self.rax, value));
            }
            // call rax; ret (最初の呼び出しの上には引数の数 1 がある)
            0xFF => {
                assert_eq!(self.next()?, [0xD0]);
                self.returns.push(self.at);
                self.at = self.rax;
            }
            0xC3 => self.at = self.returns.pop().unwrap_or(1),
            // ファイルの先頭のバイト (iret): 空のセグメントへ戻ろうとする
            0xCF => return Err(ABSENT),
            // text の最後の 0 (add): 続きのバイトは実行できない頁にある
            0 => panic!("00 {:x?}", self.next::<1>()?),
            0x0F => {
                assert_eq!(self.next()?, [0x05]);
                match self.rax {
                    0x200_0001 => return Err(("exit", self.edi & 0xFF)),
                    0x200_0004 => {
                        assert_eq!(self.edi, 1);
                        let bytes: Result<Vec<u8>, Ending> = (0..self.edx).map(|n| self.byte(self.rsi.wrapping_add(n.into()), Rights::reads)).collect();
                        self.carry = bytes.is_err();
                        for byte in bytes.unwrap_or_default() {
                            write!(self.out, "{byte:02x}").unwrap();
                        }
                    }
                    other => panic!("syscall {other:x}"),
                }
            }
            other => panic!("{other:02x} ({:x})", self.at),
        }
        Ok(())
    }
}

/// 始めたプログラムの終わり方と出力。
fn run(image: &Image<'_>) -> String {
    let mut machine = Machine { image, stored: Vec::new(), returns: Vec::new(), at: image.entry, rax: 0, rsi: 0, edi: 0, edx: 0, failed: 0, carry: false, out: String::new() };
    loop {
        if let Err((kind, number)) = machine.step() {
            return format!("{kind} {number} {}", machine.out).trim_end().to_owned();
        }
    }
}

/// 一つのファイルの答え。
fn outcome(file: &[u8]) -> String {
    match load(file, 0x0123_4000) {
        Ok(image) => run(&image),
        Err(Refusal::NotExecutable) => "errno 8".to_owned(),
        Err(Refusal::OtherProcessor) => "errno 86".to_owned(),
        Err(Refusal::BadTable) => "errno 88".to_owned(),
        Err(Refusal::Killed(_)) => "signal 9".to_owned(),
    }
}

/// 全てのファイルを macOS と同じに拒み、始め、同じ内容のメモリを見せる。
#[test]
fn every_file_starts_as_on_macos() {
    let answers: Vec<(&str, &str)> = ANSWERS.lines().filter_map(|line| line.strip_prefix("case ")).zip(ANSWERS.lines().filter_map(|line| line.strip_prefix("run "))).collect();
    let files = files();
    assert_eq!((files.len(), answers.len()), (488, 488));
    for ((name, file), (case, answer)) in files.iter().zip(answers) {
        assert_eq!((*name, outcome(file).as_str()), (case, answer));
    }
}

/// 別に書かれた解析 (object) の読むセグメントの始まり・大きさ・内容と、置いた範囲が合うことを確かめる。object が最後まで読めれば真
/// (macOS が受け付ける、8 の倍数でない長さのコマンドを object は読まない)。
fn segments_agree(file: &[u8]) -> bool {
    use object::macho::{MachHeader64, SegmentCommand64};
    use object::read::macho::{MachHeader as _, Segment as _};
    use object::Endianness;

    let Ok(image) = load(file, 0) else { return true };
    // (幾つもの CPU のものは、表の無いファイルの試験が一つずつ見る)
    let Ok(head) = MachHeader64::<Endianness>::parse(file, 0) else { return true };
    let mut commands = head.load_commands(Endianness::Little, file, 0).unwrap();
    loop {
        let command = match commands.next() {
            Ok(Some(command)) => command,
            Ok(None) => return true,
            Err(_) => return false,
        };
        let Some((segment, _)) = SegmentCommand64::<Endianness>::from_command(command).unwrap() else { continue };
        let (address, size) = (segment.vmaddr(Endianness::Little), segment.vmsize(Endianness::Little));
        let bytes = segment.data(Endianness::Little, file).unwrap();
        // (page zero と、大きさが 0 か、番地の終わりを回って何も置かないものを除く)
        let nowhere = size == 0 || sake_macho::page_after(address.wrapping_add(size)) == sake_macho::page_of(address);
        if nowhere || address < image.lowest {
            continue;
        }
        let region = image.regions.iter().find(|region| region.start == sake_macho::page_of(address));
        let region = region.expect("セグメントの範囲がある");
        if !bytes.is_empty() {
            assert_eq!(&region.bytes[..bytes.len()], bytes);
        }
    }
}

/// 記録したファイルの全てで、object の読むものと合う。
#[test]
fn recorded_segments_read_the_same_as_object() {
    let unread: Vec<&str> = files().into_iter().filter(|(_, file)| !segments_agree(file)).map(|(name, _)| name).collect();
    assert_eq!(unread, ["sections-one-more"]);
}

/// 記録したファイルの頭とコマンドを、幾つかのバイトだけ変えたもの。
fn changed() -> impl Strategy<Value = Vec<u8>> {
    let files: Vec<Vec<u8>> = files().into_iter().map(|file| file.1).collect();
    let byte = prop_oneof![Just(0_u8), Just(1), Just(5), Just(7), Just(0xFF), any::<u8>()];
    (prop::sample::select(files), prop::collection::vec((0_usize..0x200, byte), 0..4)).prop_map(|(mut file, changes)| {
        for (at, byte) in changes {
            if let Some(old) = file.get_mut(at) {
                *old = byte;
            }
        }
        file
    })
}

proptest! {
    /// どんなファイルでも、範囲は頁の倍数で重ならず、使える番地の中にあり、入口は範囲の中にある。
    #[test]
    fn every_image_is_whole_pages_of_its_own(file in changed()) {
        if let Ok(image) = load(&file, 0) {
            prop_assert!(image.lowest >= PAGE);
            let mut rest = image.regions.as_slice();
            while let Some((region, others)) = rest.split_first() {
                prop_assert!(region.size > 0 && region.start % PAGE == 0 && region.size % PAGE == 0);
                prop_assert!(region.start >= image.lowest && region.end() <= END);
                prop_assert!(u64::try_from(region.bytes.len()).unwrap() <= region.size);
                prop_assert!(others.iter().all(|other| other.end() <= region.start || region.end() <= other.start));
                rest = others;
            }
            prop_assert!(image.regions.iter().any(|region| (region.start..region.end()).contains(&image.entry)));
        }
    }

    /// 幾つかのバイトを変えたファイルでも、object の読むものと合う。
    #[test]
    fn segments_read_the_same_as_object(file in changed()) {
        segments_agree(&file);
    }
}
}
