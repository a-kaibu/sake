//! 入出力の署名と座る場所。
use super::*;

/// `cbuffer` に置く変数の位置。
///
/// # 契約
/// - 後: `cbuffer` に置く変数の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Program, usize, bool) -> BTreeMap<usize, (usize, u32)>)]
pub(super) fn seats(program: &Program, entry: usize, row: bool) -> BTreeMap<usize, (usize, u32)> {
    let mut made = BTreeMap::new();
    let mut ends: BTreeMap<usize, u32> = BTreeMap::new();
    let parameters: Vec<usize> = program.functions.get(entry).map(|own| own.parameters.clone()).absent_with(Absent::PastEnd, Vec::new);
    let fixed = |own: &Variable| own.offset.is_some() || own.register.as_ref().is_some_and(|register| matches!(register.letter, b'c' | b's' | b't' | b'u'));
    // 場所を書いた変数を先に置く。
    for turn in [true, false] {
        for (number, own) in program.variables.iter().enumerate() {
            if fixed(own) != turn {
                continue;
            }
            let Some(block) = block(own, parameters.contains(&number)) else { continue };
            let end = ends.get(&block).copied().absent(Absent::NotFound, 0);
            let start = match (own.offset, &own.register) {
                (Some(words), _) => words.saturating_mul(4),
                (None, Some(register)) if register.exact && block < WRITTEN => register.number.saturating_mul(16),
                (None, _) => layout::seat(&own.kind, end, row),
            };
            ends.insert(block, end.max(start.saturating_add(layout::extent(&own.kind, row).0)));
            made.insert(number, (block, start));
        }
    }
    made
}

/// 入力と出力の行。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 入力と出力の行 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Program, usize, Target) -> Result<[Rows; 2], Vec<Note>>)]
pub(super) fn signatures(program: &Program, entry: usize, target: Target) -> Result<[Rows; 2], Vec<Note>> {
    let Some(own) = program.functions.get(entry) else { return Err(Vec::new()) };
    let (mut inputs, mut outputs) = (Rows::default(), Rows::default());
    let name = String::from_utf8_lossy(&own.name).into_owned();
    let given = |semantic: &Option<Semantic>| semantic.as_ref().map(|own| own.number);
    if !matches!(own.result.kind, Kind::Void)
        && outputs.add(&own.result, own.semantic.as_ref().zip(given(&own.semantic)), Usage::default(), (None, 0, own.closing)).is_err()
    {
        return Err(vec![Note::wrong(own.closing, "X3503", format!("'{name}': function return value missing semantics"))]);
    }
    let mut notes = Vec::new();
    for &number in &own.parameters {
        let Some(variable) = program.variables.get(number) else { continue };
        if variable.usage.has(Word::Uniform) || layout::holds(&variable.kind) {
            continue;
        }
        let semantic = variable.semantic.as_ref().zip(given(&variable.semantic));
        let seat = (Some(number), 0, variable.place);
        let text = String::from_utf8_lossy(&variable.name).into_owned();
        let writes = variable.usage.has(Word::Out);
        if (variable.usage.has(Word::In) || !writes) && inputs.add(&variable.kind, semantic, variable.usage, seat).is_err() {
            notes.push(Note::wrong(variable.place, "X3502", format!("'{name}': input parameter '{text}' missing semantics")));
            return Err(notes);
        }
        if writes && outputs.add(&variable.kind, semantic, variable.usage, seat).is_err() {
            notes.push(Note::wrong(variable.place, "X3503", format!("'{name}': output parameter '{text}' missing semantics")));
        }
    }
    if !notes.is_empty() {
        return Err(notes);
    }
    semantic::meant(&mut inputs, target, false)?;
    semantic::meant(&mut outputs, target, true)?;
    semantic::shared(&mut inputs)?;
    semantic::single(&outputs)?;
    inputs.seat(target.stage == Stage::Pixel);
    outputs.seat(target.stage == Stage::Vertex);
    Ok([inputs, outputs])
}
