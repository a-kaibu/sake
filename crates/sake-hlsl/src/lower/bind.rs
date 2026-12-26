//! 資源と `cbuffer` の置き場所の誤り。

use crate::numbers::short;
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_ordered::{BTreeMap, BTreeSet};

use crate::tree::{Block, Home, Variable};
use crate::lower::entry::Lowered;
use crate::lower::output::{held, slotted, stated};
use crate::lower::signature::Stage;
use crate::lower::storage::{GLOBALS, WRITTEN};
use crate::lower::{Note, layout};

/// `cbuffer` の番号の数。
const BLOCKS: u32 = 14;
/// `cbuffer` のレジスタの数。
const ROWS: u32 = 4096;

/// 使った `cbuffer` の番号と、読んだ所。
type Reads = BTreeMap<usize, Vec<(u32, u8, bool)>>;

/// 位置の無い誤り。
///
/// # 契約
/// - 後: 位置の無い誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&str, String) -> Note)]
const fn loose(code: &'static str, text: String) -> Note {
    Note { place: None, wrong: true, code, text }
}

/// 使った物 `keys` と `cbuffer` `reads` の、置き場所の誤り。
///
/// # 契約
/// - 後: 使った物 `keys` と `cbuffer` `reads` の、置き場所の誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &BTreeSet<(usize, u32)>, &Reads) -> Vec<Note>)]
pub(super) fn checked(own: &Lowered<'_>, keys: &BTreeSet<(usize, u32)>, reads: &Reads) -> Vec<Note> {
    if let Some(note) = spilled(own).or_else(|| heavy(own)) {
        return vec![note];
    }
    for notes in [crossed(own, reads), numbered(own, reads), things(own, keys, true), things(own, keys, false)] {
        if !notes.is_empty() {
            return notes;
        }
    }
    Vec::new()
}

/// 変数 `number` の、置いた `cbuffer` と、始めと終わり。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 変数 `number` の、置いた `cbuffer` と、始めと終わり @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, usize) -> Option<(usize, u32, u32)>)]
fn range(own: &Lowered<'_>, number: usize) -> Option<(usize, u32, u32)> {
    let &(block, start) = own.seats.get(&number)?;
    let kind = &own.program.variables.get(number)?.kind;
    Some((block, start, start.saturating_add(layout::extent(kind, own.ask.row).0)))
}

/// 入力か出力のレジスタの数が、対象の上限を越える誤り。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 入力か出力のレジスタの数が、対象の上限を越える誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered) -> Option<Note>)]
fn spilled(own: &Lowered<'_>) -> Option<Note> {
    let target = own.ask.target;
    let limit = if target.stage == Stage::Vertex && (target.major, target.minor) == (4, 0) { 16 } else { 32 };
    [(&own.inputs, "X4506", "input"), (&own.outputs, "X4571", "output")].into_iter().find_map(|(rows, code, word)| {
        let count = rows.iter().filter_map(|row| row.register).max().map(|last| last.saturating_add(1)).absent(Absent::Empty, 0);
        let text = format!("{} {word} limit ({limit}) exceeded, shader uses {count} {word}s.", target.name());
        (count > limit).then(|| loose(code, text))
    })
}

/// 大き過ぎる `cbuffer`。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 大き過ぎる `cbuffer` @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered) -> Option<Note>)]
fn heavy(own: &Lowered<'_>) -> Option<Note> {
    own.program.blocks.iter().find_map(|block| {
        let ends = block.variables.iter().filter_map(|&number| Some((number, range(own, number)?.2)));
        let (number, size) = ends.map(|(number, end)| (number, end >> 4)).find(|own| own.1 > ROWS)?;
        let name = String::from_utf8_lossy(&block.name);
        let text = format!("the size of constant buffer {name} is {size} 16-byte entries, which exceeds maximum allowed size of {ROWS} entries");
        Some(Note::wrong(own.program.variables.get(number)?.place, "X4601", text))
    })
}

/// 使った `cbuffer` の中で、書かれた位置が重なる変数。
///
/// # 契約
/// - 後: 使った `cbuffer` の中で、書かれた位置が重なる変数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &Reads) -> Vec<Note>)]
fn crossed(own: &Lowered<'_>, reads: &Reads) -> Vec<Note> {
    let program = own.program;
    let mut notes = Vec::new();
    for &block in reads.keys() {
        let mut all: Vec<(u32, Option<(u32, u32)>, &Variable)> = program
            .variables
            .iter()
            .enumerate()
            .filter_map(|(number, variable)| {
                if let Some((home, start, end)) = range(own, number) {
                    let written = variable.offset.is_some() || (block < WRITTEN && stated(variable));
                    return (home == block && written).then_some((end.div_ceil(16), Some((start, end)), variable));
                }
                let register = variable.register.as_ref().filter(|_| block == GLOBALS && variable.home == Home::Global(None))?;
                Some((register.number.saturating_add(1), None, variable))
            })
            .collect();
        for last in (1..all.len()).rev() {
            let most = (0..=last).max_by_key(|&at| all.get(at).map(|own| own.0));
            all.swap(last, most.absent(Absent::Omitted, last));
        }
        for (first, second) in all.iter().zip(all.iter().skip(1)).rev() {
            if let (Some(left), Some(right)) = (first.1, second.1)
                && left.0 < right.1
                && right.0 < left.1
            {
                let text = "multiple variables found with the same user-specified location".to_owned();
                notes.push(Note::wrong(first.2.place, "X4019", text));
            }
        }
    }
    notes
}

/// `cbuffer` の番号の誤り。
///
/// # 契約
/// - 後: `cbuffer` の番号の誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &Reads) -> Vec<Note>)]
fn numbered(own: &Lowered<'_>, reads: &Reads) -> Vec<Note> {
    let number = |block: &Block| block.register.as_ref().filter(|_| !block.texture).map(|register| register.number);
    let asks: Vec<(Option<u32>, u32)> =
        reads.keys().map(|&block| (block.checked_sub(WRITTEN).and_then(|at| own.program.blocks.get(at)).and_then(number), 1)).collect();
    let mut notes = Vec::new();
    let mut taken = BTreeSet::new();
    for bank in asks.iter().filter_map(|ask| ask.0) {
        if !taken.insert(bank) {
            notes.push(loose("X4578", format!("cbuffer bank {bank} used more than once")));
        }
    }
    let full = format!("maximum cbuffer exceeded. target has {BLOCKS} slots");
    for bank in own.program.blocks.iter().filter_map(number).filter(|&bank| bank >= BLOCKS) {
        notes.push(loose("X4567", format!("{full}, manual bind to slot {bank} failed")));
    }
    if notes.is_empty() && slotted(&asks, &held(own.program)).into_iter().any(|slot| slot >= BLOCKS) {
        notes.push(loose("X4567", full));
    }
    notes
}

/// 使った標本の取り方 (`sampler`) か、使ったテクスチャの、番号の誤り。
///
/// # 契約
/// - 後: 使った標本の取り方 (`sampler`) か、使ったテクスチャの、番号の誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &BTreeSet<(usize, u32)>, bool) -> Vec<Note>)]
fn things(own: &Lowered<'_>, keys: &BTreeSet<(usize, u32)>, sampler: bool) -> Vec<Note> {
    let (letter, word, limit) = if sampler { (b's', "sampler", 16) } else { (b't', "texture", 128) };
    let mut used: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for &(number, at) in keys {
        let class = own.program.variables.get(number).and_then(|variable| variable.kind.innermost().as_object()).map(|object| object.class);
        if class.is_some_and(|class| class.samples() == sampler) {
            used.entry(number).or_default().push(at);
        }
    }
    let found: Vec<(&Variable, Vec<u32>)> =
        used.into_iter().filter_map(|(number, all)| Some((own.program.variables.get(number)?, all))).collect();
    let mut asks = Vec::new();
    for (variable, _) in &found {
        if let Some((place, text)) = own.program.doubled.iter().find(|own| sampler && own.0 == variable.place) {
            let bank = format!("invalid register semantic '{text}', or variable must be bound to multiple register banks (s register binding required)");
            let first = "cannot bind the same variable to multiple constants in the same constant bank".to_owned();
            return vec![Note::wrong(*place, "X4017", first), Note::wrong(*place, "X4509", bank)];
        }
        let written = variable.register.as_ref().filter(|register| register.letter == letter);
        if let (true, Some(register), None) = (sampler, &variable.register, written) {
            let text = "or variable must be bound to multiple register banks (s register binding required)";
            return vec![Note::wrong(variable.place, "X4509", format!("invalid register semantic '{register}', {text}"))];
        }
        if let Some(register) = written.filter(|register| register.number >= limit) {
            let text = format!("maximum {word} register index exceeded, target has {limit} slots, manual bind to slot {register} failed");
            return vec![Note::wrong(variable.place, "X4509", text)];
        }
        asks.push((written.map(|register| register.number), short(layout::count(&variable.kind))));
    }
    let slots = slotted(&asks, &[]);
    let mut notes = Vec::new();
    let mut taken = BTreeSet::new();
    for (((variable, all), slot), (written, count)) in found.iter().zip(slots).zip(asks) {
        let last = all.iter().max().map(|at| at.saturating_add(1)).absent(Absent::Empty, 0);
        let reach = if sampler || written.is_some() { last } else { count };
        if slot.saturating_add(reach) > limit {
            let code = if sampler { "X4510" } else { "X4565" };
            let text = format!("maximum {} {word} register index ({limit}) exceeded", own.ask.target.name());
            return vec![Note::wrong(variable.place, code, text)];
        }
        let mut again = None;
        for at in all.iter().map(|at| slot.saturating_add(*at)) {
            if !taken.insert(at) && again.is_none() {
                again = Some(at);
            }
        }
        if let Some(at) = again {
            let text = format!("overlapping register semantics not yet implemented '{}{at}'", char::from(letter));
            notes.push(Note::wrong(variable.place, "X4500", text));
        }
    }
    notes
}

/// 大き過ぎて検査を通らない `cbuffer` の宣言の誤り。`sizes` は宣言の順の大きさ、`before` は前に並ぶ命令の数。
///
/// # 契約
/// - 後: 大き過ぎて検査を通らない `cbuffer` の宣言の誤り。`sizes` は宣言の順の大きさ、`before` は前に並ぶ命令の数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(_, usize) -> Vec<Note>)]
pub(super) fn oversized(sizes: impl Iterator<Item = u32>, before: usize) -> Vec<Note> {
    let Some((at, size)) = sizes.enumerate().find(|own| own.1 > ROWS) else { return Vec::new() };
    let head = "D3D11 Internal Compiler Error: Invalid Bytecode:";
    let count = before.saturating_add(at).saturating_add(1);
    let text = format!(
        "{head} Index Dimension 2 out of range ({size} specified, max allowed is {ROWS}) for operand #1 of opcode #{count} (counts are 1-based). Aborting."
    );
    vec![loose("X8000", text), loose("X8000", format!("{head} Can't continue validation - aborting."))]
}

/// 命令の語 `words` の中の、`skip` 個目の入力を補間し直す命令が、補間しない入力を読む誤り。
///
/// # 契約
/// - 後: 命令の語 `words` の中の、`skip` 個目の入力を補間し直す命令が、補間しない入力を読む誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[u32], usize) -> Note)]
pub(super) fn uneven(words: &[u32], skip: usize) -> Note {
    let (mut at, mut count, mut left) = (0, 0_usize, skip);
    while let Some(&word) = words.get(at) {
        count = count.saturating_add(1);
        let op = word & 0x7ff;
        if (203..=205).contains(&op) {
            if left == 0 {
                break;
            }
            left = left.saturating_sub(1);
        }
        let length = if op == 53 { words.get(at.saturating_add(1)).copied().absent(Absent::PastEnd, 1) } else { (word >> 24) & 0x7f };
        at = at.saturating_add(host_len(length.max(1)));
    }
    let modes = "linear, linear_centroid, linear_noperspective, linear_noperspective_centroid, linear_sample or linear_noperspective_sample";
    let text = format!(
        "D3D11 Internal Compiler Error: Invalid Bytecode: Interpolation mode on input v# register used with eval_* instruction must be {modes}. Opcode #{count} (count is 1-based). "
    );
    loose("X8000", text)
}
