//! 実行ファイルの並べ方の試験。大きさと import を無作為に選んだ小さな NE を書き、並べて結び付けたものを確かめる。

use core::num::NonZeroU32;

use proptest::prelude::*;
use sake_win16::longs::ENTRY_SLOT;
use sake_win16::selector::Block;

use super::*;

/// ファイルの中の、コードのセグメントの位置。
const CODE: u16 = 0x400;
/// コードのセグメントの長さ。
const CODE_LEN: u16 = 0x100;
/// NE の頭の位置。
const HEADER: u16 = 0x40;

/// 書くファイル。
#[derive(Clone, Debug)]
struct File {
    data: Vec<u8>,
    heap: u16,
    stack: u16,
    ip: u16,
    /// 自動データの後ろでない所に置くスタックの上。
    top: Option<u16>,
    /// KERNEL から番号で import する関数。
    imports: Vec<u16>,
    resource: Vec<u8>,
}

fn at(value: usize) -> u16 {
    u16::try_from(value).unwrap()
}

/// 16 バイトの倍数に揃える。
fn aligned(out: &mut Vec<u8>) -> u16 {
    out.resize(out.len().next_multiple_of(16), 0);
    at(out.len())
}

impl File {
    /// import が値を書く、コードの中の位置。
    fn site(index: usize) -> u16 {
        at(index).checked_mul(8).unwrap()
    }

    fn write(&self) -> Vec<u8> {
        let words = |values: &[u16]| values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<u8>>();
        let mut body = vec![0_u8; usize::from(CODE_LEN)];
        for index in 0..self.imports.len() {
            // 同じ値を書く所の鎖は、一つで終わる。
            let site = usize::from(File::site(index));
            body[site..][..2].copy_from_slice(&[0xFF, 0xFF]);
        }
        body.extend(at(self.imports.len()).to_le_bytes());
        for (index, ordinal) in self.imports.iter().enumerate() {
            // far の番地 (3) を、一つ目のモジュールの序数 (1) から。
            body.extend([3, 1]);
            body.extend(words(&[File::site(index), 1, *ordinal]));
        }
        let base = usize::from(CODE);
        let mut contents = vec![0; base];
        contents.extend(body);
        let data_at = aligned(&mut contents);
        contents.extend(&self.data);
        let resource_at = aligned(&mut contents);
        contents.extend(&self.resource);
        aligned(&mut contents);

        let segments = words(&[CODE >> 4, CODE_LEN, 0x100, CODE_LEN, data_at >> 4, at(self.data.len()), 1, at(self.data.len())]);
        let resources = words(&[4, 0x800A, 1, 0, 0, resource_at >> 4, at(self.resource.len().div_ceil(16)), 0, 0x8007, 0, 0, 0]);
        let resident = b"\x04TEST\x00\x00\x00".to_vec();
        let modules = words(&[1]);
        let imported = b"\x00\x06KERNEL".to_vec();
        let mut tables = Vec::new();
        let [segment_at, resource_table, resident_at, module_at, import_at, entry_at] = [segments, resources, resident, modules, imported, vec![0]].map(|table| {
            let place = at(tables.len()).checked_add(0x40).unwrap();
            tables.extend(table);
            place
        });
        let (top, stack_segment) = self.top.map_or((0, 2), |top| (top, 2));
        let mut header = b"NE\x05\x0A".to_vec();
        header.extend(words(&[entry_at, 1, 0, 0, 0x0302, 2, self.heap, self.stack, self.ip, 1, top, stack_segment, 2, 1, 0, segment_at, resource_table, resident_at, module_at, import_at]));
        header.extend([0; 6]);
        header.extend(words(&[4, 0]));
        header.extend([2, 0, 0, 0, 0, 0, 0, 0, 0x0A, 3]);

        contents[..2].copy_from_slice(b"MZ");
        contents[0x3C] = u8::try_from(HEADER).unwrap();
        let start = usize::from(HEADER);
        contents[start..][..header.len()].copy_from_slice(&header);
        contents[start.checked_add(0x40).unwrap()..][..tables.len()].copy_from_slice(&tables);
        contents
    }
}

/// INITTASK だけを実装している表。
fn offers(module: &str, name: &str) -> bool {
    (module, name) == ("KERNEL", "INITTASK")
}

/// KERNEL の `name` の序数。
fn ordinal(name: &str) -> u16 {
    api::named(b"KERNEL", name.as_bytes()).unwrap().ordinal
}

fn file() -> impl Strategy<Value = File> {
    let imports = prop::collection::vec(prop::sample::select(vec!["INITTASK", "__AHSHIFT", "__AHINCR", "__WINFLAGS", "WAITEVENT"]), 0..8);
    let data = prop::collection::vec(any::<u8>(), 1..300);
    let resource = prop::collection::vec(any::<u8>(), 1..60);
    (data, 1_u16..0x2000, 2_u16..0x4000, 0_u16..CODE_LEN, prop::option::of(0x1000_u16..0xF000), imports, resource)
        .prop_map(|(data, heap, stack, ip, top, imports, resource)| File { data, heap, stack, ip, top, imports: imports.into_iter().map(ordinal).collect(), resource })
}

proptest! {
    /// 並べたイメージは、ファイルの中身、延ばした自動データ、選んだ関数の入口か値を持ち、タスクはその場所から走る。
    #[test]
    fn a_program_is_laid_out_and_linked(file in file()) {
        let exe = file.write();
        prop_assert_eq!(resources::extract(&ne::parse(&exe).unwrap(), &exe).len(), 1);
        let program = Program::read(&exe).unwrap();
        let mut placing = program.arrange().unwrap();
        prop_assert_eq!(placing.name(), &b"TEST"[..]);
        prop_assert_eq!(placing.header.len(), 0x40);
        prop_assert_eq!(placing.resources.len(), 1);
        let (bytes, table, stored) = resources::image(&placing.resources, &Never).unwrap();
        let found = table.only(10).unwrap();
        let whole = file.resource.len().next_multiple_of(16);
        let begin = usize::try_from(stored.get(&found.rva).unwrap().rva).unwrap();
        prop_assert_eq!(&bytes[begin..][..file.resource.len()], &file.resource[..]);
        prop_assert_eq!(usize::try_from(found.size).unwrap(), whole);

        let mut selectors = Selectors::default();
        let mut numbers = Vec::new();
        for (index, (contents, usage)) in (1_u32..).zip(placing.segments()) {
            let base = index.checked_mul(0x10_0000).unwrap();
            let size = NonZeroU32::new(u32::try_from(contents.len()).unwrap()).unwrap();
            numbers.push(selectors.place(Block::new(base, size, usage).unwrap()).unwrap());
        }
        let place = |selectors: &mut Selectors, usage| selectors.place(Block::new(0x5000, NonZeroU32::new(0x1_0000).unwrap(), usage).unwrap()).unwrap();
        let (gate, psp) = (place(&mut selectors, Usage::Code), place(&mut selectors, Usage::Data));
        let entries = placing.link(gate, &numbers, offers).unwrap();
        let (code, data) = { let mut all = placing.segments(); (all.next().unwrap(), all.next().unwrap()) };
        prop_assert_eq!((code.1, data.1), (Usage::Code, Usage::Data));
        prop_assert_eq!(data.0.len(), SEGMENT);
        prop_assert_eq!(&data.0[..file.data.len()], &file.data[..]);
        prop_assert!(data.0[file.data.len()..].iter().all(|byte| *byte == 0));

        // import した所には、値か、入口の番地がある。
        for (index, ordinal) in file.imports.iter().enumerate() {
            let site = usize::from(File::site(index));
            let far = FarPointer::from_u32(u32::from_le_bytes(*code.0[site..].first_chunk().unwrap()));
            let listed = api::numbered(b"KERNEL", *ordinal).unwrap();
            if let Some(value) = constant("KERNEL", listed.name) {
                prop_assert_eq!(far.offset, value);
                continue;
            }
            prop_assert_eq!(far.selector, gate.get());
            prop_assert_eq!(far.offset % ENTRY_SLOT, 0);
            let entry = &entries[usize::from(far.offset.checked_div(ENTRY_SLOT).unwrap())];
            let expected = if offers("KERNEL", listed.name) { Entry::Api(Row::new(listed)) } else { Entry::Missing { module: String::from("KERNEL"), symbol: String::from(listed.name) } };
            prop_assert_eq!(entry, &expected);
        }

        let task = placing.task(&selectors, &numbers, psp, 0x1234).unwrap();
        let reg = |reg| u16::try_from(task.cpu.cpu.reg(reg)).unwrap();
        prop_assert_eq!(task.cpu.cpu.eip, u32::from(file.ip));
        prop_assert_eq!((reg(Reg::Ebx), reg(Reg::Ecx), reg(Reg::Edi)), (file.stack, file.heap, numbers[1].get()));
        prop_assert_eq!(task.cpu.segments.es.selector, psp.get());
        prop_assert_eq!(placing.data(&numbers), Some(numbers[1]));
        let (top, bottom) = task.stack;
        prop_assert_eq!(reg(Reg::Esp), top);
        prop_assert!(usize::from(bottom) >= file.data.len() && bottom % 2 == 0);
        match file.top {
            Some(at) => prop_assert_eq!(top, at),
            None => prop_assert!(top.checked_sub(bottom).unwrap() >= file.stack),
        }
    }

    /// 自動データとスタックが 64 KiB に収まらなければ断る。
    #[test]
    fn a_full_segment_is_refused(file in file(), stack in 0xFFF0_u16..) {
        let file = File { stack, top: None, data: vec![1; 0x20], ..file };
        prop_assert_eq!(Program::read(&file.write()).unwrap().arrange().unwrap_err(), Unplaced::TooLarge);
    }

    /// 16 ビットの実行ファイルでないものは断り、どこで切れても落ちない。
    #[test]
    fn other_files_are_refused(bytes in prop::collection::vec(any::<u8>(), 0..200), file in file(), cut in any::<prop::sample::Index>()) {
        prop_assert!(Program::read(&bytes).is_none() || bytes.starts_with(b"MZ"));
        let whole = file.write();
        let head = &whole[..cut.index(usize::from(HEADER))];
        prop_assert!(Program::read(head).is_none());
        let mut other = whole.clone();
        other[usize::from(HEADER)] = b'P';
        prop_assert!(Program::read(&other).is_none());
    }

    /// 名前の後ろだけが、126 バイトまで渡る。
    #[test]
    fn the_command_tail_follows_the_name(quoted: bool, name in "[A-Z:\\\\.]{1,20}", tail in "( [a-z\" ]{0,150})?") {
        let command = if quoted { format!("\"{name} X\"{tail}") } else { format!("{name}{tail}") };
        let expected: Vec<u8> = tail.bytes().take(126).collect();
        prop_assert_eq!(arguments(command.as_bytes()), expected);
    }

    /// 前置きは INT 20h で始まり、長さ・中身・CR の順に引数を持ち、環境のセレクターを指す。126 バイトを越える引数は断る。
    #[test]
    fn the_prefix_holds_the_tail(tail in prop::collection::vec(any::<u8>(), 0..=200)) {
        let selector = Selectors::default().place(Block::new(0, NonZeroU32::new(1).unwrap(), Usage::Data).unwrap()).unwrap();
        let Some(psp) = prefix(&tail, selector) else {
            prop_assert!(tail.len() > 126);
            return Ok(());
        };
        prop_assert!(tail.len() <= 126);
        prop_assert_eq!(psp.len(), 0x100);
        prop_assert_eq!(&psp[..2], &[0xCD, 0x20][..]);
        let line = &psp[TAIL..];
        prop_assert_eq!(usize::from(line[0]), tail.len());
        let (text, end) = line[1..].split_at(tail.len());
        prop_assert_eq!(text, &tail[..]);
        prop_assert_eq!(end[0], 0x0D);
        let at = environment_at(7);
        prop_assert_eq!(at.selector, 7);
        prop_assert_eq!(&psp[usize::from(at.offset)..][..2], &selector.get().to_le_bytes()[..]);
    }

    /// 環境は、変数、個数 1、パスの順で、0 で終わる。
    #[test]
    fn the_environment_ends_with_the_path(variables: Vec<u8>, path: Vec<u8>) {
        let bytes = environment(&variables, &path);
        let (head, rest) = bytes.split_at(variables.len());
        prop_assert_eq!(head, &variables[..]);
        prop_assert_eq!(&rest[..2], &[1, 0][..]);
        prop_assert_eq!(rest[2..].split_last(), Some((&0, &path[..])));
    }
}

/// 文字列を広げない、資源の中身を見るだけのもの。
struct Never;

impl sake_win16::menu::Widen for Never {
    fn widen(&self, _: &[u8]) -> Option<Vec<u16>> {
        None
    }
}
