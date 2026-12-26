//! 生成したコードとホストの約束の性質: 番号・欄・範囲・段の印と、バイト列から切り出すブロック。

use proptest::prelude::*;

use sake_cpu::alu::DivideError;
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::Trap;
use sake_harness::Code as Fetched;
use sake_wasm::abi::{Code, Import, LINK_SLOTS, Span, Sync, fills, link_partner, link_slot, trap_code, trap_from};
use sake_wasm::adapter::{fields, pack};
use sake_wasm::batch::export_name;
use sake_wasm::compiler::{BlockLimit, Compiler, Gate, Shape};
use sake_wasm::head::{Head, Imports};
use sake_wasm::translate::translate;
use sake_wasm::TargetProfile;

fn trap() -> impl Strategy<Value = Trap> {
    prop_oneof![
        prop_oneof![Just(DivideError::ByZero), Just(DivideError::Overflow)].prop_map(Trap::DivideError),
        Just(Trap::InvalidOpcode),
        Just(Trap::Privileged),
        Just(Trap::TooLong),
        Just(Trap::Breakpoint),
        Just(Trap::Overflow),
        any::<u8>().prop_map(Trap::Interrupt),
        Just(Trap::SingleStep),
        any::<u8>().prop_map(|bits| Trap::FloatError(FloatPending::from_bits(bits))),
        any::<u16>().prop_map(|bits| Trap::SimdError(Exceptions::from_bits(bits))),
        Just(Trap::Protection),
    ]
}

/// 番号と、番号の境の辺り。
fn number() -> impl Strategy<Value = i32> {
    prop_oneof![4 => -2i32..14, 2 => 0i32..0x200, 1 => any::<i32>()]
}

/// 一つの命令: バイト列と、ブロックを終えるか。
fn piece() -> impl Strategy<Value = (Vec<u8>, bool)> {
    prop_oneof![
        8 => (0u8..8).prop_map(|reg| (vec![0x40 | reg], false)),
        4 => (0u8..8, any::<[u8; 4]>()).prop_map(|(reg, [a, b, c, d])| (vec![0xB8 | reg, a, b, c, d], false)),
        4 => any::<u8>().prop_map(|value| (vec![0x83, 0xC0, value], false)),
        1 => any::<u8>().prop_map(|to| (vec![0xEB, to], true)),
        1 => Just((vec![0xC3], true)),
    ]
}

proptest! {
    /// トラップは番号の組へ書いて戻せ、戻せる組はどれも同じトラップになる。
    #[test]
    fn traps_go_through_their_numbers(trap in trap(), kind in number(), value in number()) {
        let (written, attached) = trap_code(trap);
        prop_assert_eq!(trap_from(written, attached), Some(trap));
        if let Some(read) = trap_from(kind, value) {
            let (again, attached) = trap_code(read);
            prop_assert_eq!(again, kind);
            prop_assert_eq!(trap_from(again, attached), Some(read));
        }
        prop_assert_eq!(trap_from(kind.saturating_abs().saturating_add(11), value), None);
    }

    /// 止まった理由の番号は、0 から並ぶ理由の位置だけ。
    #[test]
    fn a_code_is_its_place(number in number()) {
        let place = usize::try_from(number).ok();
        prop_assert_eq!(Code::from_number(number), place.and_then(|at| Code::ALL.get(at)).copied());
    }

    /// つなぎの表の欄は表の中で、相方は同じ組のもう一つ。上の 12 ビットだけが欄を決める。
    #[test]
    fn a_link_slot_has_one_partner(eip in any::<u32>(), slot in any::<u32>()) {
        let place = link_slot(eip);
        prop_assert!(place < LINK_SLOTS && link_partner(place) < LINK_SLOTS);
        prop_assert_eq!(link_partner(link_partner(slot)), slot);
        prop_assert_eq!(link_partner(slot).abs_diff(slot), 1);
        prop_assert_eq!(link_partner(slot) >> 1, slot >> 1);
        // 乗算のハッシュを 16 ビットずつの筆算で。
        let (low, high) = (u64::from(eip & 0xFFFF), u64::from(eip >> 16));
        let product = low.saturating_mul(0x9E37_79B1).saturating_add((high.saturating_mul(0x79B1) & 0xFFFF) << 16) & 0xFFFF_FFFF;
        prop_assert_eq!(u64::from(place), product >> 20);
    }

    /// 重なるのは、同じ番地が両方にあるときだけ (空の範囲はどれとも重ならない。番地は 32 ビットで回る)。
    #[test]
    fn spans_overlap_when_they_share_an_address(base in prop_oneof![Just(u32::MAX - 6), any::<u32>()], start in 0u32..16, bytes in 0u32..8, at in 0u32..16, len in 0u32..8) {
        let span = Span { start: base.wrapping_add(start), bytes };
        let shared = (start..start.saturating_add(bytes)).any(|own| (at..at.saturating_add(len)).contains(&own));
        prop_assert_eq!(span.overlaps(base.wrapping_add(at), len), shared || (len == 0 && (start..start.saturating_add(bytes)).contains(&at)));
    }

    /// 運ぶ状態は両方の要るものを合わせる。
    #[test]
    fn a_sync_carries_what_either_needs(a in any::<(bool, bool)>(), b in any::<(bool, bool)>()) {
        let of = |(simd, x87): (bool, bool)| Sync { simd, x87 };
        let both = of(a).with(of(b));
        prop_assert_eq!(both, of((a.0 || b.0, a.1 || b.1)));
        prop_assert_eq!(both.with(Sync::INTEGER), both);
    }

    /// 表に載る長さは、2 の冪で 32 まで、または拡張倍精度の 10。
    #[test]
    fn whole_accesses_fill_the_table(len in 0usize..80) {
        prop_assert_eq!(fills(len), len == 10 || (len.is_power_of_two() && len <= 32));
    }

    /// 詰めた結果は、置き場の表の通りに元の結果へ戻る。幅に収まらない結果と、数の違う結果は詰めない。
    #[test]
    fn packed_results_come_back(which in 0usize..Import::ALL.len(), results in prop::collection::vec(prop_oneof![0i32..2, 0i32..0x1000, any::<i32>()], 0..6), word in 0u32..3) {
        let import = Import::ALL[which];
        let layout = fields(import);
        let fits = |field: &sake_wasm::adapter::Field, value: i32| field.bits >= 32 || value.cast_unsigned() >> field.bits == 0;
        match pack(import, &results, word) {
            Some(packed) => {
                prop_assert_eq!(layout.len(), results.len());
                prop_assert!(packed >= 0);
                let mut left = packed.cast_unsigned();
                for (field, value) in layout.iter().zip(&results) {
                    prop_assert!(fits(field, *value));
                    if field.word == word {
                        let mask = u64::MAX >> 64u32.saturating_sub(field.bits);
                        let wide = u64::from(value.cast_unsigned());
                        prop_assert_eq!(packed.cast_unsigned() >> field.shift & mask, wide);
                        left &= !(mask << field.shift);
                    }
                }
                prop_assert_eq!(left, 0);
            }
            None => prop_assert!(layout.len() != results.len() || layout.iter().zip(&results).any(|(field, value)| !fits(field, *value))),
        }
    }

    /// まとめた関数の名前は、番号ごとに違い、番号へ戻せる。
    #[test]
    fn exported_names_tell_their_index(index in prop_oneof![0usize..20, any::<usize>()]) {
        let name = export_name(index);
        let number = if index == 0 { String::new() } else { index.to_string() };
        prop_assert_eq!(name.strip_prefix("run"), Some(number.as_str()));
    }

    /// 翻訳したブロックは、終わる命令・境界の前・上限・読めない命令のうち最初に来たところまで。
    #[test]
    fn a_block_ends_at_the_first_reason(
        start in prop_oneof![Just(0x1000u32), 0u32..0x7FFF_0000],
        pieces in prop::collection::vec(piece(), 0..40),
        gate in prop::option::of((0u32..60, 0u32..8)),
        limit in 1usize..24,
    ) {
        let bytes: Vec<u8> = pieces.iter().flat_map(|(bytes, _)| bytes.clone()).collect();
        let gate = gate.map(|(from, len)| Gate { first: start.saturating_add(from), last: start.saturating_add(from).saturating_add(len) });
        let block_limit = BlockLimit::new(limit).unwrap_or(BlockLimit::MAX);
        let profile = TargetProfile { block_limit, ..TargetProfile::BASELINE };
        let (mut at, mut insts) = (start, 0usize);
        for (piece, ends) in &pieces {
            if insts >= limit || (insts > 0 && gate.is_some_and(|gate| gate.first <= at && at <= gate.last)) {
                break;
            }
            at = at.saturating_add(u32::try_from(piece.len()).unwrap_or(u32::MAX));
            insts = insts.saturating_add(1);
            if *ends {
                break;
            }
        }
        let mut code = Fetched { base: start, bytes: &bytes };
        if let Some(block) = translate(&mut code, start, gate, profile, &Head::new(Imports::All)) {
            prop_assert_eq!((block.start, block.end, block.insts, block.bytes), (start, at, insts, at.saturating_sub(start)));
            prop_assert!(wasmparser::Validator::new().validate_all(&block.wasm).is_ok());
        } else {
            prop_assert_eq!(insts, 0);
        }
    }

    /// 形は、x87 の計算の精度と、拡張倍精度の import だけを変える: x87 の無いブロックの命令は倍精度と単精度で同じ。
    #[test]
    fn shapes_change_only_x87(pieces in prop::collection::vec(piece(), 1..12)) {
        let bytes: Vec<u8> = pieces.iter().flat_map(|(bytes, _)| bytes.clone()).collect();
        let [double, single, extended] = [Shape::Double, Shape::Single, Shape::Extended].map(|shape| Compiler::shaped(shape).compile(0x1000, &bytes, None));
        prop_assert_eq!(&double, &Compiler::default().compile(0x1000, &bytes, None));
        prop_assert_eq!(&double, &single);
        if let (Ok(double), Ok(extended)) = (double, extended) {
            prop_assert_eq!((double.stop, double.nodes, double.effects, double.block.insts, double.block.end), (extended.stop, extended.nodes, extended.effects, extended.block.insts, extended.block.end));
            prop_assert_ne!(double.block.wasm, extended.block.wasm);
        }
    }

    /// x87 の足し算は、形ごとに違う命令になる。
    #[test]
    fn shapes_differ_on_x87(reg in 1u8..8) {
        // fadd st0, st(i); jmp +0
        let bytes = [0xD8, 0xC0 | reg, 0xEB, 0];
        let [double, single, extended] = [Shape::Double, Shape::Single, Shape::Extended].map(|shape| Compiler::shaped(shape).compile(0x1000, &bytes, None).map(|compiled| compiled.block.wasm));
        prop_assert!(double.is_ok() && single.is_ok() && extended.is_ok());
        prop_assert!(double != single && single != extended && double != extended);
    }
}
