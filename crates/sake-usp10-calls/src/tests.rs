//! 一つのフォントの上の、処理の関数の列。

mod model;

use proptest::prelude::*;
use sake_winapi::args::{Bool32, Coord, Flags, LocaleNumber, Number};
use sake_winapi::guest::Va;
use sake_winapi::portable::{TabDefAt, WordOut};

use self::model::{DC, World, glyph};
use crate::cache::{script_free_cache, script_get_font_properties};
use crate::digits::script_apply_digit_substitution;
use crate::itemize::{ItemRoom, TextUnits, script_break, script_itemize};
use crate::justify::{GlyphCount, KashidaWidth, WidthChange, script_justify};
use crate::output::{Selection, script_string_out, script_text_out};
use crate::position::{CharCount, CharIndex, Offset, PartGlyphs, Trailing, script_cp_to_x, script_x_to_cp};
use crate::script::{E_INVALIDARG, S_OK, SCRIPT_COUNT, script_get_properties, script_record_digit_substitution};
use crate::shape::{GlyphRoom, ShapeChars, script_place, script_shape};
use crate::strings::{
    Charset, StringFlags, StringHandle, StringRoom, StringUnits, StringWidth, script_string_analyse, script_string_cp_to_x, script_string_free,
    script_string_get_logical_widths, script_string_log_attr, script_string_out_chars, script_string_size, script_string_x_to_cp,
};

const TEXT: u32 = 0x100;
const CACHE: u32 = 0x200;
const ANALYSIS: u32 = 0x210;
const GLYPHS: u32 = 0x300;
const CLUSTERS: u32 = 0x400;
const VISIBLE: u32 = 0x500;
const STEPS: u32 = 0x600;
const OFFSETS: u32 = 0x700;
const SIDES: u32 = 0x900;
const MADE: u32 = 0x910;
const OUT: u32 = 0xA00;
const NULL: Va = Va::new(0);

/// 書体の持つ、一種類の文字の並び。
fn text() -> impl Strategy<Value = Vec<u16>> {
    proptest::collection::vec(0x61u16..0x7B, 1..12)
}

fn count(units: &[u16]) -> i32 {
    i32::try_from(units.len()).unwrap()
}

fn at(addr: u32) -> Va {
    Va::new(addr)
}

fn slot(addr: u32) -> WordOut {
    WordOut::narrow(at(addr))
}

/// 空の SCRIPT_CACHE と、並びの種類の SCRIPT_ANALYSIS を置いて、文字をグリフにして置く。
fn placed(world: &mut World, units: &[u16]) {
    world.put_units(TEXT, units);
    world.put(CACHE, &[0; 4]);
    world.put(ANALYSIS, &[0; 4]);
    let items = (at(TEXT), TextUnits(count(units)), ItemRoom(8.max(count(units).saturating_add(1))), NULL, NULL, at(OUT), at(MADE));
    assert_eq!(world.call(script_itemize, items), Ok((S_OK, false)));
    assert_eq!(world.word(MADE), 1);
    let script = world.units(OUT.saturating_add(4), 1);
    world.put_units(ANALYSIS, &script);
    let shape = (DC, slot(CACHE), at(TEXT), ShapeChars(count(units)), GlyphRoom(count(units)), at(ANALYSIS), at(GLYPHS), at(CLUSTERS), at(VISIBLE), at(MADE));
    assert_eq!(world.call(script_shape, shape), Ok((S_OK, true)));
    let place = (DC, slot(CACHE), at(GLYPHS), GlyphCount(count(units)), at(VISIBLE), at(ANALYSIS), at(STEPS), at(OFFSETS), at(SIDES));
    assert_eq!(world.call(script_place, place), Ok((S_OK, true)));
}

/// 文字列をまとめて測って、結果の番地を返す。
fn analysed(world: &mut World, units: &[u16], flags: u32) -> u32 {
    world.put_units(TEXT, units);
    let len = u32::try_from(units.len()).unwrap();
    let args = (DC, at(TEXT), StringUnits(len), StringRoom(len), Charset(u32::MAX), StringFlags(flags), StringWidth(0), NULL, NULL, NULL, TabDefAt::narrow(NULL), NULL, slot(OUT));
    assert_eq!(world.call(script_string_analyse, args), Ok((S_OK, true)));
    world.word(OUT)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// 並びは文字と同じ数のグリフになり、進みの和は並びの三つの幅の和。描くグリフと進みは渡したもの。二度目は DC を使わない。
    #[test]
    fn a_run_is_shaped_placed_and_drawn(units in text(), x in -50i32..50, y in -50i32..50) {
        let mut world = World::new();
        placed(&mut world, &units);
        let glyphs: Vec<u16> = units.iter().map(|unit| glyph(*unit)).collect();
        prop_assert_eq!(&world.units(GLYPHS, units.len()), &glyphs);
        prop_assert_eq!(world.units(CLUSTERS, units.len()), (0..).take(units.len()).collect::<Vec<u16>>());
        prop_assert_eq!(world.word(MADE), count(&units).cast_unsigned());
        let steps = world.longs(STEPS, units.len());
        prop_assert_eq!(steps.iter().sum::<i32>(), world.longs(SIDES, 3).iter().sum::<i32>());
        prop_assert!(steps.iter().all(|step| *step > 0));
        let uses = world.uses();
        placed(&mut world, &units);
        prop_assert_eq!(world.uses(), uses);
        let args = (DC, slot(CACHE), Coord(x), Coord(y), Flags(0), NULL, at(ANALYSIS), NULL, Number(0), at(GLYPHS), GlyphRoom(count(&units)), at(STEPS), NULL, NULL);
        prop_assert_eq!(world.call(script_text_out, args), Ok((S_OK, true)));
        prop_assert_eq!(world.drawn.len(), 1);
        prop_assert_eq!((&world.drawn[0].glyphs, &world.drawn[0].steps), (&glyphs, &steps));
        prop_assert_eq!(world.drawn[0].at, (Coord(x), Coord(y)));
    }

    /// 置いた並びの文字の番号と位置は行き来できて、幅の割り振りは進みの和をちょうど変える (一つだけのグリフはそのまま)。
    #[test]
    fn places_and_letters_go_back_and_forth(units in text(), letter: prop::sample::Index, extra in 0i32..40) {
        let mut world = World::new();
        placed(&mut world, &units);
        let letter = i32::try_from(letter.index(units.len())).unwrap();
        let (chars, glyphs) = (CharCount(count(&units)), PartGlyphs(count(&units)));
        let x = (CharIndex(letter), Trailing(0), chars, glyphs, at(CLUSTERS), at(VISIBLE), at(STEPS), at(ANALYSIS), at(OUT));
        prop_assert_eq!(world.call(script_cp_to_x, x), Ok((S_OK, true)));
        let left = world.longs(OUT, 1)[0];
        let steps = world.longs(STEPS, units.len());
        prop_assert_eq!(left, steps.iter().take(usize::try_from(letter).unwrap()).sum::<i32>());
        let back = (Offset(left), chars, glyphs, at(CLUSTERS), at(VISIBLE), at(STEPS), at(ANALYSIS), at(OUT), at(MADE));
        prop_assert_eq!(world.call(script_x_to_cp, back), Ok((S_OK, true)));
        prop_assert_eq!((world.longs(OUT, 1)[0], world.longs(MADE, 1)[0]), (letter, 0));
        let justify = (at(VISIBLE), at(STEPS), GlyphCount(count(&units)), WidthChange(extra), KashidaWidth(0), at(OUT));
        prop_assert_eq!(world.call(script_justify, justify), Ok((S_OK, true)));
        prop_assert_eq!(world.longs(OUT, units.len()).iter().sum::<i32>(), steps.iter().sum::<i32>().saturating_add(if units.len() == 1 { 0 } else { extra }));
    }

    /// 同じフォントの SCRIPT_CACHE は同じ番地を分け合い、最後の持ち主が手放して忘れ、そのときだけ最後のエラーを 0 にする。
    #[test]
    fn a_cache_lives_until_its_last_holder(holders in 1u32..6) {
        let mut world = World::new();
        world.put(OUT, &16u32.to_le_bytes());
        let slots: Vec<u32> = (0..holders).map(|at| CACHE.saturating_add(at.saturating_mul(4))).collect();
        for cache in &slots {
            world.put(*cache, &[0; 4]);
            prop_assert_eq!(world.call(script_get_font_properties, (DC, slot(*cache), at(OUT))), Ok((S_OK, true)));
        }
        prop_assert_eq!(world.units(OUT.saturating_add(4), 1)[0], glyph(0x20));
        prop_assert!(slots.iter().all(|cache| world.word(*cache) == world.word(CACHE)));
        prop_assert_eq!(world.state.caches.len(), 1);
        for (cache, left) in slots.iter().zip((0..holders).rev()) {
            prop_assert_eq!(world.call(script_free_cache, (slot(*cache),)), Ok((S_OK, left == 0)));
            prop_assert_eq!(world.word(*cache), 0);
        }
        prop_assert!(world.state.caches.is_empty());
        prop_assert_eq!(world.call(script_free_cache, (slot(CACHE),)), Ok((S_OK, false)));
        prop_assert_eq!(world.call(script_free_cache, (slot(0),)), Ok((E_INVALIDARG, false)));
    }

    /// まとめて測った文字列の幅の和は寸法で、番号と位置は行き来でき、手放すとブロックも状態も残らない。
    #[test]
    fn an_analysed_string_is_read_and_freed(units in text(), letter: prop::sample::Index) {
        let mut world = World::new();
        let string = StringHandle(analysed(&mut world, &units, 0xC0));
        prop_assert_eq!(world.call(|view, args| script_string_size(view, args), (string,)), Ok((string.0, false)));
        prop_assert_eq!(world.call(|view, args| script_string_out_chars(view, args), (string,)), Ok((string.0.saturating_add(8), false)));
        prop_assert_eq!(world.call(|view, args| script_string_log_attr(view, args), (string,)), Ok((string.0.saturating_add(12), false)));
        prop_assert_eq!(world.word(string.0.saturating_add(8)), count(&units).cast_unsigned());
        prop_assert_eq!(world.call(script_string_get_logical_widths, (string, at(STEPS))), Ok((S_OK, true)));
        let widths = world.longs(STEPS, units.len());
        prop_assert_eq!(widths.iter().sum::<i32>(), world.longs(string.0, 1)[0]);
        let letter = letter.index(units.len());
        let index = i32::try_from(letter).unwrap();
        prop_assert_eq!(world.call(script_string_cp_to_x, (string, CharIndex(index), Trailing(0), at(OUT))), Ok((S_OK, true)));
        let left = world.longs(OUT, 1)[0];
        prop_assert_eq!(left, widths.iter().take(letter).sum::<i32>());
        prop_assert_eq!(world.call(script_string_x_to_cp, (string, Offset(left), at(OUT), at(MADE))), Ok((S_OK, true)));
        prop_assert_eq!((world.longs(OUT, 1)[0], world.longs(MADE, 1)[0]), (index, 0));
        world.put(OUT, &string.0.to_le_bytes());
        prop_assert_eq!(world.call(script_string_free, (slot(OUT),)), Ok((S_OK, false)));
        prop_assert_eq!(world.word(OUT), 0);
        prop_assert!(world.heap.blocks.is_empty() && world.state.strings.is_empty());
    }

    /// 測った文字列は一度に描き、選んだ文字があれば、その幅と次の 1 画素だけに選んだ色で描き直す。
    #[test]
    fn chosen_letters_are_drawn_again(units in text(), first: prop::sample::Index, last in 0usize..12) {
        let mut world = World::new();
        let string = StringHandle(analysed(&mut world, &units, 0x80));
        let (first, last) = (first.index(units.len()), last.min(units.len()));
        prop_assert_eq!(world.call(script_string_get_logical_widths, (string, at(STEPS))), Ok((S_OK, true)));
        let widths = world.longs(STEPS, units.len());
        let chosen = (Selection(i32::try_from(first).unwrap()), Selection(i32::try_from(last).unwrap()));
        let args = (string, Coord(5), Coord(6), Flags(0), NULL, chosen.0, chosen.1, Bool32(0));
        prop_assert_eq!(world.call(script_string_out, args), Ok((S_OK, true)));
        prop_assert_eq!(world.drawn.len(), if first < last { 2 } else { 1 });
        prop_assert!(world.drawn[0].frame.ink.is_none() && world.drawn[0].frame.clip.is_none());
        if let Some(again) = world.drawn.get(1) {
            let area = again.frame.clip.unwrap();
            let between: i32 = widths[first..last].iter().sum();
            prop_assert_eq!(area.right.saturating_sub(area.left), i64::from(between).saturating_add(i64::from(last < units.len())));
            prop_assert!(again.frame.ink.is_some() && again.frame.ground.is_some());
            prop_assert_eq!(&again.glyphs, &world.drawn[0].glyphs);
        }
    }

    /// 切れ目は文字ごとに一つ。0 文字と NULL は書かない。
    #[test]
    fn breaks_are_told_for_each_letter(units in text()) {
        let mut world = World::new();
        world.put_units(TEXT, &units);
        let args = |count: i32| (at(TEXT), TextUnits(count), at(ANALYSIS), at(OUT));
        prop_assert_eq!(world.call(script_break, args(0)), Ok((0x8000_4005, true)));
        prop_assert_eq!(world.call(script_break, args(-1)), Ok((E_INVALIDARG, false)));
        prop_assert_eq!(world.heap.read(at(OUT), 1), [0xCC]);
        prop_assert_eq!(world.call(script_break, args(count(&units))), Ok((S_OK, true)));
        let told = world.heap.read(at(OUT), count(&units).cast_unsigned().saturating_add(1));
        prop_assert_eq!(told.iter().position(|byte| *byte == 0xCC), Some(units.len()));
    }

    /// 測ったロケールだけが数字の置き換えを答え、その設定は SCRIPT_CONTROL の言語になる。
    #[test]
    fn digits_follow_the_locale(locale in prop_oneof![Just(0x400u32), Just(0x409), Just(0x411), any::<u32>()]) {
        let mut world = World::new();
        prop_assert_eq!(world.call(script_record_digit_substitution, (LocaleNumber(locale), NULL)), Ok((E_INVALIDARG, false)));
        let measured = [0x400, 0x409, 0x411].contains(&locale);
        prop_assert_eq!(world.call(script_record_digit_substitution, (LocaleNumber(locale), at(OUT))), if measured { Ok((S_OK, true)) } else { Err(crate::refused(crate::cases::Usp10Case::OtherLocale)) });
        if measured {
            world.put(ANALYSIS, &[0; 8]);
            prop_assert_eq!(world.call(script_apply_digit_substitution, (at(OUT), at(ANALYSIS), at(ANALYSIS.saturating_add(4)))), Ok((S_OK, true)));
        }
        prop_assert_eq!(world.call(script_apply_digit_substitution, (at(OUT), NULL, at(ANALYSIS))), Ok((E_INVALIDARG, false)));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// 文字の種類の表は一度だけ置き、どちらの出力先も NULL なら断る。頼まれた出力先だけへ書く。
    #[test]
    fn the_script_table_is_placed_once(asked in proptest::collection::vec(any::<(bool, bool)>(), 1..6)) {
        let mut world = World::new();
        let mut table = None;
        for (wants_table, wants_count) in asked {
            world.put(OUT, &[0xCC; 4]);
            world.put(MADE, &[0xCC; 4]);
            let out = (slot(if wants_table { OUT } else { 0 }), if wants_count { at(MADE) } else { NULL });
            let answer = if wants_table || wants_count { S_OK } else { E_INVALIDARG };
            prop_assert_eq!(world.call(script_get_properties, out), Ok((answer, false)));
            prop_assert_eq!(world.word(MADE), if wants_count { SCRIPT_COUNT } else { 0xCCCC_CCCC });
            if wants_table {
                prop_assert_eq!(*table.get_or_insert(world.word(OUT)), world.word(OUT));
            } else {
                prop_assert_eq!(world.word(OUT), 0xCCCC_CCCC);
            }
        }
    }
}
