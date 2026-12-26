//! 表と鎖を自分で組んだファイルを読み、組んだ値が返ることを確かめる。

use proptest::prelude::*;

use super::{Fixup, Import, Library, Linking, Source, Unlinkable, Value, linking};

const BASE: u64 = 0x1_0000_0000;
const PAGE: usize = 0x1000;
/// データのセグメントの、ファイルの中の位置 (番地は `BASE` にこれを足したもの)。
const DATA: usize = 0x2000;

#[derive(Clone, Debug)]
enum Word {
    Rebase { target: u64, high: u8 },
    Bind { import: usize, addend: u8 },
}

#[derive(Clone, Debug)]
struct Plan {
    libraries: Vec<(String, bool)>,
    /// 番号 (負は `Itself` などの印)、弱いか、名前、足す数。
    imports: Vec<(i32, bool, String, i32)>,
    imports_format: u32,
    pointers: u16,
    /// ページごとの、位置 (8 で割った番号) と値。
    pages: Vec<Vec<(usize, Word)>>,
}

pub(crate) fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    out.get_mut(at..at.saturating_add(bytes.len())).unwrap().copy_from_slice(bytes);
}

pub(crate) fn command(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = id.to_le_bytes().to_vec();
    out.extend_from_slice(&u32::try_from(body.len().saturating_add(8)).unwrap().to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// セクション一つ (種類 `kind`) を持つセグメントのコマンド。
fn sectioned(address: u64, offset: u64, bytes: u64, kind: u8) -> Vec<u8> {
    let mut body = segment(address, offset, bytes).get(8..).unwrap().to_vec();
    put(&mut body, 56, &1_u32.to_le_bytes());
    let mut section = vec![0; 80];
    // (旗の下の 8 ビットが種類で、上は性質)
    put(&mut section, 64, &(0x8000_0000 | u32::from(kind)).to_le_bytes());
    body.extend_from_slice(&section);
    command(0x19, &body)
}

pub(crate) fn segment(address: u64, offset: u64, bytes: u64) -> Vec<u8> {
    let mut body = vec![0; 64];
    put(&mut body, 16, &address.to_le_bytes());
    put(&mut body, 24, &bytes.to_le_bytes());
    put(&mut body, 32, &offset.to_le_bytes());
    put(&mut body, 40, &bytes.to_le_bytes());
    command(0x19, &body)
}

fn short(value: usize) -> u32 {
    u32::try_from(value).unwrap()
}

/// 取り込む名前の表と鎖の欄。
fn table(plan: &Plan) -> Vec<u8> {
    let mut names = vec![0];
    let mut entries = Vec::new();
    for (ordinal, weak, name, addend) in &plan.imports {
        let at = names.len();
        names.extend_from_slice(name.as_bytes());
        names.push(0);
        if plan.imports_format == 3 {
            let ordinal = u64::from(ordinal.cast_unsigned() & 0xFFFF);
            let packed = ordinal | u64::from(*weak) << 16 | u64::from(short(at)) << 32;
            entries.extend_from_slice(&packed.to_le_bytes());
            entries.extend_from_slice(&i64::from(*addend).to_le_bytes());
        } else {
            let packed = (ordinal.cast_unsigned() & 0xFF) | u32::from(*weak) << 8 | short(at) << 9;
            entries.extend_from_slice(&packed.to_le_bytes());
            if plan.imports_format == 2 {
                entries.extend_from_slice(&addend.to_le_bytes());
            }
        }
    }
    let firsts: Vec<u16> = plan.pages.iter().map(|words| words.first().map_or(0xFFFF, |(slot, _)| u16::try_from(slot.saturating_mul(8)).unwrap())).collect();
    Chained { format: plan.imports_format, count: plan.imports.len(), entries: &entries, names: &names, pointers: plan.pointers, firsts: &firsts }.blob()
}

/// 鎖の欄の中身。鎖は三つのセグメントのうち二つ目 ([`DATA`] から) だけにある。
pub(crate) struct Chained<'a> {
    /// 取り込みの形の番号。
    pub(crate) format: u32,
    /// 取り込みの数。
    pub(crate) count: usize,
    pub(crate) entries: &'a [u8],
    pub(crate) names: &'a [u8],
    /// 番地の形。
    pub(crate) pointers: u16,
    /// ページごとの、最初の欄の位置。
    pub(crate) firsts: &'a [u16],
}

impl Chained<'_> {
    pub(crate) fn blob(&self) -> Vec<u8> {
        // 見出し 28 バイト、セグメントの表、データのセグメントの欄、名前の表、名前
        let starts = 28_usize;
        let fields = 16_usize;
        let size = 22_usize.saturating_add(self.firsts.len().saturating_mul(2));
        let table = starts.saturating_add(fields).saturating_add(size);
        let strings = table.saturating_add(self.entries.len());
        let mut out = vec![0; strings.saturating_add(self.names.len())];
        for (at, value) in [0, short(starts), short(table), short(strings), short(self.count), self.format, 0].into_iter().enumerate() {
            put(&mut out, at.saturating_mul(4), &value.to_le_bytes());
        }
        put(&mut out, starts, &3_u32.to_le_bytes());
        put(&mut out, starts.saturating_add(8), &short(fields).to_le_bytes());
        let at = starts.saturating_add(fields);
        put(&mut out, at, &short(size).to_le_bytes());
        put(&mut out, at.saturating_add(4), &0x1000_u16.to_le_bytes());
        put(&mut out, at.saturating_add(6), &self.pointers.to_le_bytes());
        put(&mut out, at.saturating_add(8), &u64::try_from(DATA).unwrap().to_le_bytes());
        put(&mut out, at.saturating_add(20), &u16::try_from(self.firsts.len()).unwrap().to_le_bytes());
        for (page, first) in self.firsts.iter().enumerate() {
            put(&mut out, at.saturating_add(22).saturating_add(page.saturating_mul(2)), &first.to_le_bytes());
        }
        put(&mut out, table, self.entries);
        put(&mut out, strings, self.names);
        out
    }
}

fn build(plan: &Plan) -> Vec<u8> {
    let table = table(plan);
    let data = plan.pages.len().saturating_mul(PAGE);
    let blob = DATA.saturating_add(data);
    let mut commands = segment(BASE, 0, u64::try_from(DATA).unwrap());
    commands.extend(segment(BASE.saturating_add(u64::try_from(DATA).unwrap()), u64::try_from(DATA).unwrap(), u64::try_from(data).unwrap()));
    for (name, weak) in &plan.libraries {
        let mut body = vec![0; 16];
        put(&mut body, 0, &24_u32.to_le_bytes());
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        commands.extend(command(if *weak { 0x8000_0018 } else { 0xC }, &body));
    }
    let mut body = short(blob).to_le_bytes().to_vec();
    body.extend_from_slice(&short(table.len()).to_le_bytes());
    commands.extend(command(0x8000_0034, &body));
    let count = 3_u32.saturating_add(short(plan.libraries.len()));
    let mut out = vec![0; blob.saturating_add(table.len()).next_multiple_of(PAGE)];
    for (at, value) in [0xFEED_FACF, 0x0100_0007, 3, 2, count, short(commands.len()), 4].into_iter().enumerate() {
        put(&mut out, at.saturating_mul(4), &value.to_le_bytes());
    }
    put(&mut out, 32, &commands);
    for (page, words) in plan.pages.iter().enumerate() {
        for (index, (slot, word)) in words.iter().enumerate() {
            let next = words.get(index.saturating_add(1)).map_or(0, |(later, _)| later.saturating_sub(*slot).saturating_mul(2));
            let raw = match word {
                Word::Rebase { target, high } => target | u64::from(*high) << 36,
                Word::Bind { import, addend } => 1 << 63 | u64::try_from(*import).unwrap() | u64::from(*addend) << 24,
            };
            let raw = raw | u64::try_from(next).unwrap() << 51;
            put(&mut out, DATA.saturating_add(page.saturating_mul(PAGE)).saturating_add(slot.saturating_mul(8)), &raw.to_le_bytes());
        }
    }
    put(&mut out, blob, &table);
    out
}

/// 組んだ値から、読み方の答え。
fn expected(plan: &Plan) -> Linking<'_> {
    let libraries = plan.libraries.iter().map(|(name, weak)| Library { name: name.as_bytes(), weak: *weak }).collect();
    let imports = plan.imports.iter().map(|(ordinal, weak, name, _)| {
        let source = match ordinal {
            0 => Source::Itself,
            -1 => Source::Executable,
            -2 => Source::Flat,
            -3 => Source::Weak,
            number => Source::Library(usize::try_from(*number).unwrap().saturating_sub(1)),
        };
        Import { source, weak: *weak, name: name.as_bytes() }
    }).collect();
    let mut fixups = Vec::new();
    for (page, words) in plan.pages.iter().enumerate() {
        for (slot, word) in words {
            let at = BASE.saturating_add(u64::try_from(DATA.saturating_add(page.saturating_mul(PAGE)).saturating_add(slot.saturating_mul(8))).unwrap());
            let value = match word {
                Word::Rebase { target, high } => {
                    let target = if plan.pointers == 6 { BASE.saturating_add(*target) } else { *target };
                    Value::Rebase(target | u64::from(*high) << 56)
                }
                Word::Bind { import, addend } => {
                    // (1 の形は、取り込みの足す数を持たない)
                    let own = if plan.imports_format == 1 { 0 } else { i64::from(plan.imports[*import].3).cast_unsigned() };
                    Value::Bind { import: *import, addend: own.wrapping_add(u64::from(*addend)) }
                }
            };
            fixups.push(Fixup { at, value });
        }
    }
    Linking { libraries, imports, fixups }
}

fn plan() -> impl Strategy<Value = Plan> {
    let libraries = prop::collection::vec(("/[a-z]{1,12}", any::<bool>()), 1..4);
    (libraries, 1_u32..4, prop_oneof![Just(2_u16), Just(6)])
        .prop_flat_map(|(libraries, imports_format, pointers)| {
            let count = i32::try_from(libraries.len()).unwrap();
            let import = (-3..=count, any::<bool>(), "_[a-z]{0,8}", any::<i32>());
            let imports = prop::collection::vec(import, 1..6);
            (Just(libraries), Just(imports_format), Just(pointers), imports)
        })
        .prop_flat_map(|(libraries, imports_format, pointers, imports)| {
            let count = imports.len();
            let word = prop_oneof![
                (0_u64..1 << 36, any::<u8>()).prop_map(|(target, high)| Word::Rebase { target, high }),
                (0..count, any::<u8>()).prop_map(|(import, addend)| Word::Bind { import, addend }),
            ];
            // (鎖の次までは 12 ビット (4 バイト単位) なので、離れても一ページの中)
            let page = prop::collection::btree_map(prop_oneof![0_usize..8, 505_usize..512, 0_usize..512], word, 0..6).prop_map(|words| words.into_iter().collect::<Vec<_>>());
            prop::collection::vec(page, 1..4).prop_map(move |pages| Plan { libraries: libraries.clone(), imports: imports.clone(), imports_format, pointers, pages })
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_table_reads_back_as_built(plan in plan()) {
        let file = build(&plan);
        prop_assert_eq!(linking(&file), Ok(expected(&plan)));
    }

    /// どのバイトを変えても、止まらずに答え、書き換える所はデータのセグメントの中。
    #[test]
    fn any_changed_byte_is_answered(plan in plan(), changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..4), head in any::<bool>()) {
        let mut file = build(&plan);
        for (at, value) in changes {
            // (半分は、頭と表のある所を変える)
            let range = if head { 0x200 } else { file.len() };
            let at = at.index(range);
            file[at] = value;
        }
        if let Ok(read) = linking(&file) {
            for fixup in read.fixups {
                if let Value::Bind { import, .. } = fixup.value {
                    prop_assert!(import < read.imports.len());
                }
            }
        }
    }
}

/// 一つの取り込みと一つの鎖を持つ形。
fn small() -> Plan {
    Plan {
        libraries: vec![("/usr/lib/libSystem.B.dylib".to_owned(), false)],
        imports: vec![(1, false, "_write".to_owned(), 0)],
        imports_format: 1,
        pointers: 6,
        pages: vec![vec![(0, Word::Bind { import: 0, addend: 0 }), (1, Word::Rebase { target: 16, high: 0 })]],
    }
}

/// `file` の表の中の位置 (表の始まりからの位置)。
fn blob(plan: &Plan, at: usize) -> usize {
    DATA.saturating_add(plan.pages.len().saturating_mul(PAGE)).saturating_add(at)
}

#[test]
fn a_broken_table_is_refused() {
    let plan = small();
    let whole = build(&plan);
    assert_eq!(linking(&whole), Ok(expected(&plan)));
    let cases: [(usize, &[u8], Unlinkable); 9] = [
        // 版、足す数の形の番号、圧縮した名前、番地の形
        (blob(&plan, 0), &[1], Unlinkable::Format(1)),
        (blob(&plan, 20), &[4], Unlinkable::Format(4)),
        (blob(&plan, 24), &[1], Unlinkable::Format(1)),
        (blob(&plan, 50), &[3], Unlinkable::Format(3)),
        // 無いライブラリ、無い取り込み、ページの外の鎖、ファイルの外の表
        (blob(&plan, 68), &[2], Unlinkable::Chain),
        (DATA, &[1], Unlinkable::Chain),
        (blob(&plan, 66), &[0xC0, 0xFF], Unlinkable::Chain),
        (blob(&plan, 8), &[0xFF; 4], Unlinkable::Chain),
        (0, &[0], Unlinkable::File(crate::Refusal::NotExecutable)),
    ];
    for (at, bytes, refused) in cases {
        let mut file = whole.clone();
        put(&mut file, at, bytes);
        assert_eq!(linking(&file), Err(refused), "{at}");
    }
}

#[test]
fn a_file_without_a_table_needs_nothing() {
    let mut file = build(&small());
    // 表のコマンドを、読まないコマンドにする
    let at = file.windows(4).position(|word| word == 0x8000_0034_u32.to_le_bytes()).unwrap();
    put(&mut file, at, &0x1B_u32.to_le_bytes());
    let read = linking(&file).unwrap();
    assert_eq!((read.libraries.len(), read.imports.len(), read.fixups.len()), (1, 0, 0));
}

/// 次の要素がページの外になる鎖は、次のページがあっても辿らない。
#[test]
fn a_chain_stays_in_its_page() {
    let mut plan = small();
    plan.pages = vec![vec![(511, Word::Rebase { target: 16, high: 0 })], vec![]];
    let mut file = build(&plan);
    assert_eq!(linking(&file), Ok(expected(&plan)));
    // 次まで 8 バイト: 二つ目のページの先頭
    put(&mut file, DATA.saturating_add(511 * 8), &(16_u64 | 2 << 51).to_le_bytes());
    assert_eq!(linking(&file), Err(Unlinkable::Chain));
}

/// 動的リンカが何かをするセクションは、その種類で断る。何もしない種類 (文字列の定数や遅い束縛の番地) は読む。
#[test]
fn a_section_that_needs_work_is_refused() {
    for (kind, refused) in [(0x2, false), (0x7, false), (0x9, true), (0xA, true), (0x13, true), (0x15, true), (0x16, true)] {
        let commands = sectioned(BASE, 0, u64::try_from(PAGE).unwrap(), kind);
        let mut file = vec![0; PAGE];
        for (at, value) in [0xFEED_FACF, 0x0100_0007, 3, 2, 1, short(commands.len()), 4].into_iter().enumerate() {
            put(&mut file, at.saturating_mul(4), &value.to_le_bytes());
        }
        put(&mut file, 32, &commands);
        assert_eq!(linking(&file).err(), refused.then_some(Unlinkable::Section(kind)), "{kind}");
    }
}
