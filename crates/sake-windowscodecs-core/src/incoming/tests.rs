//! 期待する呼び順は Windows 実機の記録 (docs/measured/windowscodecs.md) のもの。

use proptest::prelude::{ProptestConfig, any, prop_assert, proptest};

use super::{Answer, Ask, Chunk, NO_COMPONENT, Next, Opened, Opening, SIGNATURE, UNKNOWN_FORMAT};

/// E_NOINTERFACE。
const NO_INTERFACE: u32 = 0x8000_4002;
/// 塊を読み始める前の呼び出し。
const ASKED: &str = "q:43 + q:1a q:43";
/// 試験の流れの失敗の HRESULT。
const BROKEN: u32 = 0x8004_1234;

/// 答えの乱し方。数は何回目の呼び出しか (1 から)。
#[derive(Clone, Copy, Default)]
struct Fault {
    /// 失敗する Read。
    read: u32,
    /// 失敗する Seek。
    seek: u32,
    /// 1 バイト短い Read。
    short: u32,
    /// 0 バイトで成功する Read。
    zero: u32,
}

/// Seek の呼び出し一つの答えと記録。`to` が無ければ今の位置。
fn moved(answer: &mut Answer, at: &mut u64, seeks: &mut u32, fault: Fault, token: String, to: Option<u64>) -> String {
    *seeks = seeks.saturating_add(1);
    if *seeks == fault.seek {
        answer.result = BROKEN;
        return format!("{token}FAIL");
    }
    *at = to.unwrap_or(*at);
    answer.value = *at;
    token
}

/// 流れ `data` で読み終えるまで進め、呼び順を実機の記録の書き方で返す。
fn run(data: &[u8], fault: Fault) -> (String, Result<u64, u32>) {
    from(data, 0, fault)
}

/// [`run`] を、流れの位置 `start` から始める。
fn from(data: &[u8], start: u64, fault: Fault) -> (String, Result<u64, u32>) {
    let (mut opening, mut ask) = Opening::new(24);
    let (mut log, mut at, mut reads, mut seeks) = (Vec::new(), start, 0_u32, 0_u32);
    loop {
        let mut answer = Answer::default();
        let token = match ask {
            Ask::Query { iid } => {
                answer.result = NO_INTERFACE;
                format!("q:{:02x}", iid[0])
            }
            Ask::AddRef => "+".to_owned(),
            Ask::Release => "-".to_owned(),
            Ask::Here => moved(&mut answer, &mut at, &mut seeks, fault, "s1:0".to_owned(), None),
            Ask::Back { at: to } => moved(&mut answer, &mut at, &mut seeks, fault, format!("s0:{to}n"), Some(to)),
            Ask::Go { at: to } => moved(&mut answer, &mut at, &mut seeks, fault, format!("s0:{to}"), Some(to)),
            Ask::Read { len } => {
                reads = reads.saturating_add(1);
                let left = usize::try_from(at).ok().and_then(|at| data.get(at..)).unwrap_or(&[]);
                let mut count = left.len().min(usize::try_from(len).unwrap());
                let mut token = format!("r{len}");
                if reads == fault.read {
                    answer.result = BROKEN;
                    token.push_str("FAIL");
                    count = 0;
                }
                if reads == fault.short {
                    token.push_str("SHORT");
                    count = count.saturating_sub(1);
                }
                if reads == fault.zero {
                    token.push_str("ZERO");
                    count = 0;
                }
                answer.bytes = left.get(..count).unwrap_or(left).to_vec();
                at = at.saturating_add(u64::try_from(count).unwrap());
                token
            }
            Ask::Stat => {
                answer.value = u64::try_from(data.len()).unwrap();
                "stat1".to_owned()
            }
        };
        log.push(token);
        match opening.step(&answer) {
            Next::Ask(next) => ask = next,
            Next::Opened(opened) => return (folded(&log), Ok(opened.at)),
            Next::Refused(result) => return (folded(&log), Err(result)),
            Next::Accepted => return (folded(&log), Ok(0)),
            Next::Bitmap(found) => return (folded(&log), Ok(found.size)),
            Next::Jpeg(found) => return (folded(&log), Ok(found.size)),
            Next::Gif { found, .. } => return (folded(&log), Ok(found.at)),
            Next::Unmeasured => return (folded(&log), Ok(1)),
            Next::Animated { loaded, .. } => return (folded(&log), Ok(loaded.first.at)),
        }
    }
}

/// 続く同じ呼び出しを `*数` にまとめる。
fn folded(log: &[String]) -> String {
    let mut runs: Vec<(&String, u32)> = Vec::new();
    for token in log {
        match runs.last_mut() {
            Some((last, count)) if *last == token => *count = count.saturating_add(1),
            Some(_) | None => runs.push((token, 1)),
        }
    }
    runs.iter().map(|(token, count)| if *count > 1 { format!("{token}*{count}") } else { (*token).clone() }).collect::<Vec<_>>().join(" ")
}

/// 塊。CRC は読み方に関わらないので 0。
fn chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let length = u32::try_from(data.len()).unwrap().to_be_bytes();
    [&length[..], &kind, data, &[0; 4]].concat()
}

/// 色の種類 `color` の PNG の、`between` の塊を挟んだファイル。
fn file(color: u8, between: &[Vec<u8>]) -> Vec<u8> {
    let mut data = SIGNATURE.to_vec();
    data.extend(chunk(*b"IHDR", &[0, 0, 0, 5, 0, 0, 0, 4, 8, color, 0, 0, 0]));
    data.extend(between.concat());
    data.extend(chunk(*b"IDAT", &[0; 60]));
    data.extend(chunk(*b"IEND", &[]));
    data
}

/// 塊を読み始めるまでの呼び順。
const HEAD: &str = "q:43 + q:1a q:43 s1:0 r24 s0:0n*15 s1:0 s0:0n s1:0 stat1 s0:0 r8";

#[test]
fn a_plain_file_is_read_in_the_order_of_windows() {
    let (log, result) = run(&file(2, &[]), Fault::default());
    assert_eq!(log, format!("{HEAD} s0:8 r8 s0:16 r17 s0:33 r8"));
    assert_eq!(result, Ok(33));
    let texts = [chunk(*b"tEXt", b"Title\0abc"), chunk(*b"tEXt", b"Title\0abc")];
    assert_eq!(run(&file(2, &texts), Fault::default()).0, format!("{HEAD} s0:8 r8 s0:16 r17 s0:33 r8 s0:41 r13 s0:54 r8 s0:62 r13 s0:75 r8"));
}

#[test]
fn a_palette_is_read_after_the_pixels_are_found() {
    let chunks = [chunk(*b"PLTE", &[7; 48]), chunk(*b"tEXt", b"Title\0abc")];
    let (log, result) = run(&file(3, &chunks), Fault::default());
    assert_eq!(log, format!("{HEAD} s0:8 r8 s0:16 r17 s0:33 r8 s0:93 r8 s0:101 r13 s0:114 r8 s0:33 r60"));
    assert_eq!(result, Ok(114));
    // 索引の色でなければ PLTE は読まない。
    assert_eq!(run(&file(2, &chunks), Fault::default()).0, format!("{HEAD} s0:8 r8 s0:16 r17 s0:33 r8 s0:93 r8 s0:101 r13 s0:114 r8"));
}

/// [`file`] の IDAT の後に `after` を挟んだファイル。
fn trailed(after: &[Vec<u8>]) -> Vec<u8> {
    let mut data = file(3, &[]);
    let end = data.split_off(data.len().saturating_sub(12));
    data.extend(after.concat());
    data.extend(end);
    data
}

#[test]
fn a_palette_after_the_pixels_is_searched_for() {
    let palette = chunk(*b"PLTE", &[7; 48]);
    let text = chunk(*b"tEXt", b"Title\0abc");
    let more = chunk(*b"IDAT", &[0; 4]);
    let log = |after: &[Vec<u8>]| run(&trailed(after), Fault::default());
    let head = format!("{HEAD} s0:8 r8 s0:16 r17 s0:33 r8");
    assert_eq!(log(std::slice::from_ref(&palette)), (format!("{head} s0:105 r8 s0:105 r60"), Ok(33)));
    assert_eq!(log(&[text, palette.clone()]), (format!("{head} s0:105 r8 s0:113 r13 s0:126 r8 s0:126 r60"), Ok(33)));
    assert_eq!(log(&[more, palette]), (format!("{head} s0:105 r8 s0:121 r8 s0:121 r60"), Ok(33)));
    assert_eq!(log(&[]), (format!("{head} s0:105 r8 s0:0n -"), Err(UNKNOWN_FORMAT)));
}

#[test]
fn an_animation_is_walked_to_its_first_picture() {
    let data = [
        0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x05, 0x00, 0x04, 0x00, 0xf1, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0xff, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x04, 0x00, 0x00, 0x02, 0x10, 0x04, 0x47, 0x31, 0x04, 0xc1, 0x51, 0x0c, 0x41, 0x70, 0x14, 0x43, 0x10, 0x1c, 0xc5, 0x10, 0x2c, 0x00, 0x3b
    ];
    let (log, result) = run(&data, Fault::default());
    let head = format!("{ASKED} s1:0 r24 s0:0n*15 s1:0 s0:0n s1:0 s0:0 s1:0 r4096 s1:0 s0:0 stat1 s0:55 s1:0 s0:0n r13 s0:55n");
    assert_eq!(log, format!("{head} s1:0 s0:25 s0:55"));
    assert_eq!(result, Ok(25));
    // GIF の読み手の番は 1 回目の戻し。
    assert_eq!(run(&data, Fault { seek: 3, ..Fault::default() }).1, Err(NO_COMPONENT));
    assert_eq!(run(&data, Fault { seek: 2, ..Fault::default() }).1, Ok(25));
}

#[test]
fn an_unreadable_file_is_given_back() {
    let (mut opening, _) = Opening::new(24);
    assert_eq!(opening.give_up(UNKNOWN_FORMAT), Next::Ask(Ask::Back { at: 0 }));
    assert_eq!(opening.step(&Answer::default()), Next::Ask(Ask::Release));
    assert_eq!(opening.step(&Answer::default()), Next::Refused(UNKNOWN_FORMAT));
}

#[test]
fn failures_and_short_reads_follow_windows() {
    let plain = file(2, &[]);
    let case = |fault| run(&plain, fault);
    assert_eq!(case(Fault { read: 1, ..Fault::default() }), (format!("{ASKED} s1:0 r24FAIL -"), Err(BROKEN)));
    assert_eq!(case(Fault { read: 2, ..Fault::default() }).1, Err(BROKEN));
    assert_eq!(case(Fault { read: 3, ..Fault::default() }), (format!("{HEAD} s0:8 r8FAIL s0:0n -"), Err(UNKNOWN_FORMAT)));
    assert_eq!(case(Fault { read: 4, ..Fault::default() }).1, Err(UNKNOWN_FORMAT));
    assert_eq!(case(Fault { short: 2, ..Fault::default() }).1, Err(UNKNOWN_FORMAT));
    assert_eq!(case(Fault { short: 1, ..Fault::default() }).1, Ok(33));
    // 何も読めなければ、Windows は全ての読み手に読ませる。
    assert_eq!(case(Fault { zero: 1, ..Fault::default() }), (format!("{ASKED} s1:0 r24ZERO"), Ok(1)));
    // Seek の 7 回目は PNG の読み手の番、16 回目は調べ終えた戻し。
    assert_eq!(case(Fault { seek: 7, ..Fault::default() }), (format!("{ASKED} s1:0 r24 s0:0n*5 s0:0nFAIL s0:0n*9 s1:0 -"), Err(NO_COMPONENT)));
    assert_eq!(case(Fault { seek: 2, ..Fault::default() }).1, Ok(33));
    assert_eq!(case(Fault { seek: 16, ..Fault::default() }), (format!("{ASKED} s1:0 r24 s0:0n*14 s0:0nFAIL -"), Err(BROKEN)));
    assert_eq!(case(Fault { seek: 20, ..Fault::default() }), (format!("{ASKED} s1:0 r24 s0:0n*15 s1:0 s0:0n s1:0 stat1 s0:0FAIL s0:0n -"), Err(BROKEN)));
    assert_eq!(case(Fault { seek: 21, ..Fault::default() }), (format!("{HEAD} s0:8FAIL s0:0n -"), Err(UNKNOWN_FORMAT)));
    assert_eq!(case(Fault { seek: 22, ..Fault::default() }).1, Err(UNKNOWN_FORMAT));
    // 補助の塊の中身は、移れなくても読めなくても進む。
    let texts = file(2, &[chunk(*b"tEXt", b"Title\0abc")]);
    assert_eq!(run(&texts, Fault { seek: 24, ..Fault::default() }), (format!("{HEAD} s0:8 r8 s0:16 r17 s0:33 r8 s0:41FAIL s0:54 r8"), Ok(54)));
    assert_eq!(run(&texts, Fault { read: 6, ..Fault::default() }).1, Ok(54));
    // 索引の色の PLTE の読みの失敗は、流れの失敗がそのまま返る。
    let palette = file(3, &[chunk(*b"PLTE", &[7; 48])]);
    assert_eq!(run(&palette, Fault { read: 7, ..Fault::default() }).1, Err(BROKEN));
    assert_eq!(run(&palette, Fault { short: 7, ..Fault::default() }).1, Ok(93));
}

#[test]
fn a_stream_is_read_from_its_first_byte() {
    // 2 枚目の PNG の位置で作っても、読むのは先頭の 1 枚目。
    let first = file(2, &[]);
    let start = u64::try_from(first.len()).unwrap();
    let two = [first.clone(), first.clone()].concat();
    let (log, result) = from(&two, start, Fault::default());
    assert_eq!(log, format!("{ASKED} s1:0 r24 s0:{start}n*15 s1:0 s0:{start}n s1:0 stat1 s0:0 r8 s0:8 r8 s0:16 r17 s0:33 r8"));
    assert_eq!(result, Ok(33));
    // 先頭が PNG でなければ、もう一度読んで断り、呼ばれた位置へ戻す。
    let shifted = [b"XXXXXXX".to_vec(), first].concat();
    assert_eq!(from(&shifted, 7, Fault::default()), (format!("{ASKED} s1:0 r24 s0:7n*15 s1:0 s0:7n s1:0 stat1 s0:0 r8 s0:0 r8 s0:7n -"), Err(UNKNOWN_FORMAT)));
}

#[test]
fn the_sniff_is_told_apart() {
    // 途中から始まる中身は、読み手を調べた後で読み手が見つからない。
    assert_eq!(from(&file(2, &[]), 7, Fault::default()), (format!("{ASKED} s1:0 r24 s0:7n*15 s1:0 -"), Err(NO_COMPONENT)));
    let asked = (format!("{ASKED} s1:0 r24"), Ok(1));
    for start in [&b"GIF88a"[..], b"II*\0", b"MM\0*", b"\0\0\x01\0"] {
        let mut data = start.to_vec();
        data.resize(64, 0);
        assert_eq!(run(&data, Fault::default()), asked);
    }
    assert_eq!(run(&SIGNATURE, Fault::default()), asked);
}

#[test]
fn the_chunks_read_make_a_file() {
    let header = *b"\0\0\0\x03PLTE";
    let colors = Chunk { at: 33, header, body: vec![1, 2, 3, 9, 9, 9, 9] };
    let opened = Opened { base: 0, size: 100, chunks: vec![colors], pixels: *b"\0\0\0\x3cIDAT", at: 48 };
    let made = opened.file().unwrap();
    assert_eq!(made, [&SIGNATURE[..], &header, &[1, 2, 3, 9, 9, 9, 9], b"\0\0\0\x3cIDAT"].concat());
    // 色の塊が途中までなら、並べない。
    let cut = Opened { chunks: vec![Chunk { at: 33, header, body: vec![1, 2] }], ..opened.clone() };
    assert_eq!(cut.file(), None);
    // 読まなかった色の塊 (索引でない色) は省き、補助の塊の足りない分は 0 で埋める。
    let text = Chunk { at: 48, header: *b"\0\0\0\x02tEXt", body: vec![7] };
    let skipped = Opened { chunks: vec![Chunk { at: 33, header, body: Vec::new() }, text], ..opened };
    assert_eq!(skipped.file().unwrap(), [&SIGNATURE[..], b"\0\0\0\x02tEXt", &[7, 0, 0, 0, 0, 0], b"\0\0\0\x3cIDAT"].concat());
    // IHDR を 1 バイトも読めずに PLTE のある絵は断る。
    let palette = file(3, &[chunk(*b"PLTE", &[7; 48])]);
    assert_eq!(run(&palette, Fault { zero: 4, ..Fault::default() }).1, Err(UNKNOWN_FORMAT));
}

#[test]
fn broken_chunk_lists_are_refused() {
    let head = file(2, &[])[..33].to_vec();
    let refused = |tail: &[u8]| run(&[head.clone(), tail.to_vec()].concat(), Fault::default());
    let walked = format!("{HEAD} s0:8 r8 s0:16 r17");
    // 見出しが収まらなければ読まない。
    assert_eq!(refused(&[]), (format!("{walked} s0:0n -"), Err(UNKNOWN_FORMAT)));
    // IEND と、流れより長い塊は中身を読まない。
    assert_eq!(refused(&chunk(*b"IEND", &[])), (format!("{walked} s0:33 r8 s0:0n -"), Err(UNKNOWN_FORMAT)));
    let huge = [&100_000_u32.to_be_bytes()[..], b"tEXt", &[0; 40]].concat();
    assert_eq!(refused(&huge), (format!("{walked} s0:33 r8 s0:0n -"), Err(UNKNOWN_FORMAT)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな中身と乱し方でも、呼び出しは中身の長さに比例した回数で終わる。
    #[test]
    fn any_stream_ends(tail in proptest::collection::vec(any::<u8>(), 0..300), read in 0_u32..12, seek in 0_u32..30, short in 0_u32..12, zero in 0_u32..12) {
        let data = [file(3, &[])[..33].to_vec(), tail].concat();
        let (log, _) = run(&data, Fault { read, seek, short, zero });
        prop_assert!(log.split(' ').count() <= data.len().saturating_div(3).saturating_add(40), "{log}");
    }
}
