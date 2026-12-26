//! シェーダーのコードの読み方の性質。

use proptest::collection::vec;
use proptest::prelude::{Just, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{CONSTANT_TABLE, Refusal, Side, comment, gather, items, sampler_names, samplers, semantics};

/// 終わりの語。
const END: u32 = 0x0000_FFFF;
/// 2.0 の頂点シェーダーの版。
const VS20: u32 = 0xFFFE_0200;
/// 2.0 の画素シェーダーの版。
const PS20: u32 = 0xFFFF_0200;

/// 版と命令 (初めの語と後ろの語) の列。1.x の命令の後ろは引数の語。
fn code() -> impl Strategy<Value = (u32, Vec<(u32, Vec<u32>)>)> {
    prop_oneof![Just(0xFFFE_0101u32), Just(VS20), Just(0xFFFF_0104), Just(0xFFFF_0300)].prop_flat_map(|version| {
        let operands = vec(any::<u32>().prop_map(|word| word | 0x8000_0000), 0..5);
        let instruction = (1u32..80, operands).prop_map(move |(code, tail)| {
            let length = u32::try_from(tail.len()).expect("収まる");
            let token = if version & 0xFF00 == 0x0100 { code } else { code | length << 24 };
            (token, tail)
        });
        let note = vec(any::<u32>(), 0..5).prop_map(|body| (0xFFFE | u32::try_from(body.len()).expect("収まる") << 16, body));
        (Just(version), vec(prop_oneof![instruction, note], 0..8))
    })
}

/// 版と命令の列を語の列にしたもの。
fn words(version: u32, listed: &[(u32, Vec<u32>)]) -> Vec<u32> {
    let mut made = vec![version];
    for (token, tail) in listed {
        made.push(*token);
        made.extend_from_slice(tail);
    }
    made.push(END);
    made
}

/// 引数の語: 種類と番号。
const fn operand(kind: u32, number: u32) -> u32 {
    0x8000_0000 | (kind & 7) << 28 | (kind & 0x18) << 8 | number
}

proptest! {
    /// 集めた列は終わりの語までで、分けた命令は組んだ命令と同じ。
    #[test]
    fn every_instruction_is_walked((version, listed) in code()) {
        let made = words(version, &listed);
        let mut memory = made.clone();
        memory.extend_from_slice(&[0x1234_5678; 4]);
        let read = |at: u32| memory.get(usize::try_from(at).map_err(|_| ())?).copied().ok_or(());
        let gathered = gather(read).expect("終わりがある");
        prop_assert_eq!(&gathered, &made);
        let walked: Vec<(u32, Vec<u32>)> = items(&gathered).into_iter().map(|item| (item.token, item.tail.to_vec())).collect();
        prop_assert_eq!(walked, listed);
    }

    /// 目印の後ろに本体のある初めの注釈だけが見つかる。
    #[test]
    fn comments_with_a_body_are_found(before in vec(any::<u32>(), 0..3), body in vec(any::<u32>(), 0..4)) {
        let mut note = vec![CONSTANT_TABLE];
        note.extend_from_slice(&body);
        let token = |len: usize| 0xFFFE | u32::try_from(len).expect("収まる") << 16;
        let listed = [(token(before.len()), before.clone()), (token(note.len()), note)];
        let made = words(PS20, &listed);
        let found = comment(&made, CONSTANT_TABLE).expect("シェーダー");
        if before.first() == Some(&CONSTANT_TABLE) && before.len() > 1 {
            prop_assert!(found.is_some());
        } else {
            let offset = u32::try_from(before.len().saturating_add(4).saturating_mul(4)).expect("収まる");
            let size = u32::try_from(body.len().saturating_mul(4)).expect("収まる");
            prop_assert_eq!(found, (!body.is_empty()).then_some((offset, size)));
        }
        prop_assert_eq!(comment(&[0x1234_5678, END], CONSTANT_TABLE), Err(Refusal::NotShader));
    }

    /// 2.0 の頂点シェーダーの出力は、書いたレジスターがテクスチャ座標・色の番号順に一度ずつ並ぶ。
    #[test]
    fn written_registers_are_listed_once_in_order(written in vec((5u32..7, 0u32..4), 0..10)) {
        let listed: Vec<(u32, Vec<u32>)> = written.iter().map(|(kind, number)| (1 | 2 << 24, vec![operand(*kind, *number), operand(1, 0)])).collect();
        let made = words(VS20, &listed);
        let mut wanted: Vec<(u32, u32)> = written.iter().map(|(kind, number)| (if *kind == 6 { 5 } else { 10 }, *number)).collect();
        wanted.sort_unstable();
        wanted.dedup();
        prop_assert_eq!(semantics(&made, Side::Output), Ok(wanted));
    }

    /// 定数の表のサンプラーの定数の名前だけが、表の順に並ぶ。
    #[test]
    fn only_the_samplers_are_named(sets in vec(0u32..4, 0..5)) {
        let count = u32::try_from(sets.len()).expect("収まる");
        let mut table = vec![28, 0, 0, count, 28, 0, 0];
        for (name, set) in (0u32..).zip(&sets) {
            table.extend([name, *set, 0, 0, 0]);
        }
        let wanted: Vec<u32> = (0u32..).zip(&sets).filter(|(_, set)| **set == 3).map(|(name, _)| name).collect();
        prop_assert_eq!(sampler_names(&table), Some(wanted));
        prop_assert_eq!(sampler_names(table.get(..4).expect("表の初め")), None);
    }

    /// サンプラーの名前の位置は、表の中の位置に、注釈の本体の位置を足したもの。表の無い画素シェーダーと頂点シェーダーは空。
    #[test]
    fn samplers_are_placed_from_the_start_of_the_code(before in vec(vec(0u32..9, 0..4), 0..3), sets in vec(0u32..5, 0..6), cut in 0usize..12, version in prop_oneof![4 => Just(PS20), 1 => Just(VS20), 1 => any::<u32>()]) {
        let count = u32::try_from(sets.len()).expect("収まる");
        let mut table = vec![28, 0, 0, count, 28, 0, 0];
        for (name, set) in (0u32..).zip(&sets) {
            table.extend([name, *set, 0, 0, 0]);
        }
        let short = cut < 3;
        table.truncate(if short { table.len().saturating_sub(cut).saturating_sub(1) } else { table.len() });
        let note = |body: &[u32]| (0xFFFE | u32::try_from(body.len()).expect("収まる") << 16, body.to_vec());
        let mut listed: Vec<(u32, Vec<u32>)> = before.iter().map(|body| note(body)).collect();
        let start = before.iter().fold(3u32, |sum, body| sum.saturating_add(1).saturating_add(u32::try_from(body.len()).expect("収まる")));
        let bare = words(version, &listed);
        let mut body = vec![CONSTANT_TABLE];
        body.extend(table);
        listed.push(note(&body));
        let wanted: Vec<u32> = (0u32..).zip(&sets).filter(|(_, set)| **set == 3).map(|(name, _)| start.saturating_mul(4).saturating_add(name)).collect();
        let (named, unnamed) = match version >> 16 {
            0xFFFF => (if short { Err(Refusal::Unmeasured) } else { Ok(wanted) }, Ok(Vec::new())),
            0xFFFE => (Ok(Vec::new()), Ok(Vec::new())),
            _ => (Err(Refusal::NotShader), Err(Refusal::NotShader)),
        };
        prop_assert_eq!(samplers(&words(version, &listed)), named);
        prop_assert_eq!(samplers(&bare), unnamed);
        prop_assert_eq!(samplers(&[]), Err(Refusal::NotShader));
    }
}
