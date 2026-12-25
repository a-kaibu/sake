//! 命令の列を自分で組んだファイルを読み、組んだ所が返ることを確かめる。

use proptest::prelude::*;

use super::super::tests::{command, put, segment};
use super::super::{Fixup, Import, Library, Linking, Source, Unlinkable, Value, linking};

const BASE: u64 = 0x1_0000_0000;
const PAGE: usize = 0x1000;
/// データのセグメントの、ファイルの中の位置 (番地は `BASE` にこれを足したもの)。
const DATA: usize = 0x1000;
/// 表の始まり。
const TABLES: usize = 0x2000;

/// 続けて書き換える所: 始まりの欄、数、間を空ける欄の数。
#[derive(Clone, Copy, Debug)]
struct Run {
    start: u64,
    count: u64,
    gap: u64,
    form: u8,
}

#[derive(Clone, Debug)]
struct Bound {
    run: Run,
    /// ライブラリの番号 (0 は自身、負は特別な所)。
    ordinal: i8,
    weak: bool,
    name: &'static str,
    addend: i64,
}

#[derive(Clone, Debug)]
struct Plan {
    rebases: Vec<Run>,
    /// 束ねる表、弱い束縛の表、遅い束縛の表。
    binds: [Vec<Bound>; 3],
}

fn run() -> impl Strategy<Value = Run> {
    (0..400_u64, 1..6_u64, 0..4_u64, 0..5_u8).prop_map(|(start, count, gap, form)| Run { start, count, gap, form })
}

fn bound() -> impl Strategy<Value = Bound> {
    let ordinal = prop_oneof![6 => Just(1_i8), 3 => Just(2_i8), 1 => -3..=0_i8];
    let name = prop::sample::select(vec!["_write", "_read", "_exit"]);
    let addend = prop_oneof![Just(0_i64), -200..200_i64, any::<i64>()];
    (run(), ordinal, any::<bool>(), name, addend).prop_map(|(run, ordinal, weak, name, addend)| Bound { run, ordinal, weak, name, addend })
}

fn plan() -> impl Strategy<Value = Plan> {
    let binds = || prop::collection::vec(bound(), 0..4);
    (prop::collection::vec(run(), 0..5), binds(), binds(), binds()).prop_map(|(rebases, plain, weak, lazy)| Plan { rebases, binds: [plain, weak, lazy] })
}

fn uleb(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let [low, ..] = value.to_le_bytes();
        value >>= 7;
        if value == 0 {
            out.push(low & 0x7F);
            return;
        }
        out.push(low | 0x80);
    }
}

fn sleb(out: &mut Vec<u8>, mut value: i64) {
    loop {
        let [low, ..] = value.to_le_bytes();
        let low = low & 0x7F;
        value >>= 7;
        if (value == 0 && low & 0x40 == 0) || (value == -1 && low & 0x40 != 0) {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

fn slots(run: Run) -> impl Iterator<Item = u64> {
    (0..run.count).map(move |number| run.start.saturating_add(number.saturating_mul(run.gap.saturating_add(1))))
}

/// 欄の位置へ動く命令。`set` は位置を決め、`add` は足し、`scaled` は欄の数を足す。
fn seek(out: &mut Vec<u8>, set: u8, add: u8, run: Run, scaled: Option<u8>) {
    out.push(set | 1);
    match (run.form, scaled) {
        (1, _) => {
            uleb(out, 0);
            out.push(add);
            uleb(out, run.start.saturating_mul(8));
        }
        (2, Some(scaled)) if run.start < 16 => {
            uleb(out, 0);
            out.push(scaled | u8::try_from(run.start).unwrap());
        }
        _ => uleb(out, run.start.saturating_mul(8)),
    }
}

fn rebase_table(runs: &[Run]) -> Vec<u8> {
    let mut out = vec![0x11];
    for &run in runs {
        seek(&mut out, 0x20, 0x30, run, Some(0x40));
        let skip = run.gap.saturating_mul(8);
        if run.gap == 0 && run.form < 2 {
            out.push(0x50 | u8::try_from(run.count).unwrap());
        } else if run.gap == 0 && run.form == 2 {
            out.push(0x60);
            uleb(&mut out, run.count);
        } else if run.form == 3 {
            for _ in 0..run.count {
                out.push(0x70);
                uleb(&mut out, skip);
            }
        } else {
            out.push(0x80);
            uleb(&mut out, run.count);
            uleb(&mut out, skip);
        }
    }
    out.push(0);
    out
}

fn bind_table(binds: &[Bound], lazy: bool) -> Vec<u8> {
    let mut out = vec![0x51];
    for bind in binds {
        if bind.ordinal < 0 {
            out.push(0x30 | (bind.ordinal.cast_unsigned() & 0xF));
        } else if bind.run.form == 4 {
            out.push(0x20);
            uleb(&mut out, u64::from(bind.ordinal.cast_unsigned()));
        } else {
            out.push(0x10 | bind.ordinal.cast_unsigned());
        }
        out.push(0x40 | u8::from(bind.weak));
        out.extend_from_slice(bind.name.as_bytes());
        out.push(0);
        out.push(0x60);
        sleb(&mut out, bind.addend);
        seek(&mut out, 0x70, 0x80, bind.run, None);
        let skip = bind.run.gap.saturating_mul(8);
        if bind.run.gap == 0 && bind.run.form == 0 {
            out.extend((0..bind.run.count).map(|_| 0x90));
        } else if bind.run.form == 1 {
            for _ in 0..bind.run.count {
                out.push(0xA0);
                uleb(&mut out, skip);
            }
        } else if bind.run.form == 2 && bind.run.gap < 16 {
            out.extend((0..bind.run.count).map(|_| 0xB0 | u8::try_from(bind.run.gap).unwrap()));
        } else {
            out.push(0xC0);
            uleb(&mut out, bind.run.count);
            uleb(&mut out, skip);
        }
        // (遅い束縛は一件ごとに区切る)
        if lazy {
            out.push(0);
        }
    }
    out.push(0);
    out
}

/// 欄 `slot` に書いておく値。
fn written(slot: u64) -> u64 {
    BASE.saturating_add(slot.saturating_mul(3))
}

/// 表を持つファイル。ライブラリは二つ。
fn build(tables: &[Vec<u8>; 4]) -> Vec<u8> {
    let page = u64::try_from(PAGE).unwrap();
    let mut commands = segment(BASE, 0, page);
    commands.extend(segment(BASE.saturating_add(page), page, page));
    for name in ["/a", "/b"] {
        let mut body = vec![0; 16];
        put(&mut body, 0, &24_u32.to_le_bytes());
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        commands.extend(command(0xC, &body));
    }
    let mut info = vec![0; 40];
    let mut at = TABLES;
    for (number, table) in tables.iter().enumerate() {
        put(&mut info, number.saturating_mul(8), &u32::try_from(at).unwrap().to_le_bytes());
        put(&mut info, number.saturating_mul(8).saturating_add(4), &u32::try_from(table.len()).unwrap().to_le_bytes());
        at = at.saturating_add(table.len());
    }
    commands.extend(command(0x8000_0022, &info));
    let mut file = vec![0; at.next_multiple_of(PAGE)];
    for (number, value) in [0xFEED_FACF, 0x0100_0007, 3, 2, 5, u32::try_from(commands.len()).unwrap(), 4].into_iter().enumerate() {
        put(&mut file, number.saturating_mul(4), &u32::to_le_bytes(value));
    }
    put(&mut file, 32, &commands);
    for slot in 0..PAGE / 8 {
        put(&mut file, DATA.saturating_add(slot.saturating_mul(8)), &written(u64::try_from(slot).unwrap()).to_le_bytes());
    }
    let mut at = TABLES;
    for table in tables {
        put(&mut file, at, table);
        at = at.saturating_add(table.len());
    }
    file
}

fn expected(plan: &Plan) -> Linking<'static> {
    let address = |slot: u64| BASE.saturating_add(u64::try_from(DATA).unwrap()).saturating_add(slot.saturating_mul(8));
    let mut fixups: Vec<Fixup> = plan.rebases.iter().flat_map(|&run| slots(run)).map(|slot| Fixup { at: address(slot), value: Value::Rebase(written(slot)) }).collect();
    let mut keys: Vec<(&str, i8, bool)> = Vec::new();
    let mut imports = Vec::new();
    for bind in plan.binds.iter().flatten() {
        let key = (bind.name, bind.ordinal, bind.weak);
        let number = keys.iter().position(|known| *known == key).unwrap_or_else(|| {
            keys.push(key);
            let source = match bind.ordinal {
                0 => Source::Itself,
                -1 => Source::Executable,
                -2 => Source::Flat,
                -3 => Source::Weak,
                number => Source::Library(usize::try_from(number).unwrap().saturating_sub(1)),
            };
            imports.push(Import { source, weak: bind.weak, name: bind.name.as_bytes() });
            imports.len().saturating_sub(1)
        });
        let value = Value::Bind { import: number, addend: bind.addend.cast_unsigned() };
        fixups.extend(slots(bind.run).map(|slot| Fixup { at: address(slot), value }));
    }
    Linking { libraries: vec![Library { name: b"/a", weak: false }, Library { name: b"/b", weak: false }], imports, fixups }
}

fn tables(plan: &Plan) -> [Vec<u8>; 4] {
    let [plain, weak, lazy] = &plan.binds;
    [rebase_table(&plan.rebases), bind_table(plain, false), bind_table(weak, false), bind_table(lazy, true)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn tables_read_back_as_built(plan in plan()) {
        let file = build(&tables(&plan));
        prop_assert_eq!(linking(&file), Ok(expected(&plan)));
    }

    /// どんなバイトの表でも、読むか断るかで終わる。
    #[test]
    fn any_bytes_end(rebase in prop::collection::vec(any::<u8>(), 0..40), bind in prop::collection::vec(any::<u8>(), 0..40)) {
        let file = build(&[rebase, bind.clone(), Vec::new(), bind]);
        let read = linking(&file);
        prop_assert!(matches!(read, Ok(_) | Err(Unlinkable::Chain)), "{:?}", read);
    }
}

#[test]
fn a_broken_stream_is_refused() {
    let cases: [(&[u8], &[u8]); 9] = [
        // 知らない命令、番地でない種類、無いセグメント、セグメントの外、終わらない繰り返し
        (&[0xF0], &[]),
        (&[0x12], &[]),
        (&[0x25, 0, 0x51], &[]),
        (&[0x21, 0xF9, 0x1F, 0x51], &[]),
        (&[0x21, 0, 0x80, 0xFF, 0xFF, 0x7F, 0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01], &[]),
        // 名前の無い束縛、無いライブラリ、知らない特別な所、知らない束縛の命令
        (&[], &[0x71, 0, 0x90]),
        (&[], &[0x13]),
        (&[], &[0x3C]),
        (&[], &[0xD0]),
    ];
    for (rebase, bind) in cases {
        let file = build(&[rebase.to_vec(), bind.to_vec(), Vec::new(), Vec::new()]);
        assert_eq!(linking(&file), Err(Unlinkable::Chain), "{rebase:?} {bind:?}");
    }
}

/// セグメントの終わりの欄は書けて、はみ出す欄は断る。同じ所に留まる繰り返しは、ファイルの大きさの四分の一までで打ち切る。
#[test]
fn a_stream_stays_in_its_segment_and_ends() {
    let read = |rebase: Vec<u8>| {
        let file = build(&[rebase, Vec::new(), Vec::new(), Vec::new()]);
        linking(&file).map(|read| read.fixups.len())
    };
    let at = |offset: u64| {
        let mut table = vec![0x11, 0x21];
        uleb(&mut table, offset);
        table.push(0x51);
        table
    };
    assert_eq!(read(at(0xFF8)), Ok(1));
    assert_eq!(read(at(0xFF9)), Err(Unlinkable::Chain));
    // 束ねる所はファイルの中身を読まないので、大きさだけが止める
    let bound = |offset: u64| {
        let mut table = vec![0x51, 0x11, 0x40, b'a', 0, 0x71];
        uleb(&mut table, offset);
        table.push(0x90);
        let file = build(&[Vec::new(), table, Vec::new(), Vec::new()]);
        linking(&file).map(|read| read.fixups.len())
    };
    assert_eq!(bound(0xFF8), Ok(1));
    assert_eq!(bound(0xFF9), Err(Unlinkable::Chain));
    // 間を -8 にすると、番地は進まない
    let staying = |times: u64| {
        let mut table = vec![0x11, 0x21, 0, 0x80];
        uleb(&mut table, times);
        uleb(&mut table, 8_u64.wrapping_neg());
        table
    };
    let most = 0x3000 / 4;
    assert_eq!(read(staying(most)), Ok(usize::try_from(most).unwrap()));
    assert_eq!(read(staying(most.saturating_add(1))), Err(Unlinkable::Chain));
}
