//! 作った道具が引数の通りか。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Color, Extent, Flags, Number};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::dc::Hgdi;

/// 作った道具を順に覚える表。
#[derive(Default)]
struct Kept(Vec<Tool>);

impl Tools for Kept {
    fn add(&mut self, tool: Tool) -> Option<Hgdi> {
        self.0.push(tool);
        u32::try_from(self.0.len()).ok().map(Hgdi)
    }

    fn null_brush(&self) -> Hgdi {
        Hgdi(0x0BAD)
    }
}

/// LOGPEN か LOGBRUSH を置いた番地。
const AT: Va = Va::new(0x1000);

/// LOGBRUSH を指す番地 (中身は [`AT`])。
const BRUSH: Ptr = Ptr::new(0x1000);

/// `words` を [`AT`] に置いたメモリで `call` を呼ぶ。
fn placed(words: [u32; 4], call: impl FnOnce(Making<'_>) -> Result<Answer, Halt>) -> (Vec<Tool>, Result<Answer, Halt>) {
    let mut memory: BTreeMap<u32, u8> = (AT.get()..).zip(words.into_iter().flat_map(u32::to_le_bytes)).collect();
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    let mut tools = Kept::default();
    let answer = call(Making { tools: &mut tools, guest: Guest::new(&mut memory, process) });
    (tools.0, answer)
}

proptest! {
    /// CreatePenIndirect は、LOGPEN の y を除く値で CreatePen と同じペンを作る。
    #[test]
    fn indirect_pens_match_direct_ones(style in 0_u32..10, width in -100_i32..100, y in any::<u32>(), color in any::<u32>()) {
        let (indirect, answer) = placed([style, width.cast_unsigned(), y, color], |state| create_pen_indirect(state, (AT,)));
        let mut direct = Kept::default();
        prop_assert_eq!(create_pen(&mut direct, (Flags(style), Extent(width), Color(color))), answer);
        prop_assert_eq!(indirect, direct.0);
    }

    /// CreateBrushIndirect は BS_SOLID の色で単色のブラシを作り、BS_NULL は標準のブラシを返し、他は扱わない。
    #[test]
    fn brushes_follow_the_style(style in 0_u32..4, color in any::<u32>(), hatch in any::<u32>()) {
        let (made, answer) = placed([style, color, hatch, 0], |state| create_brush_indirect(state, (BRUSH,)));
        match style {
            0 => {
                let mut direct = Kept::default();
                prop_assert_eq!(create_solid_brush(&mut direct, (Color(color),)), answer);
                prop_assert_eq!(made, direct.0);
            }
            1 => prop_assert_eq!((made, answer), (Vec::new(), Ok(Answer::new(0x0BAD)))),
            _ => prop_assert_eq!((made, answer), (Vec::new(), Err(Halt::Refused(Gdi32Case::OtherBrushStyle.into())))),
        }
    }

    /// 網かけは、形が負なら作らない。
    #[test]
    fn hatches_are_refused_when_negative(style in any::<u32>(), color in any::<u32>()) {
        let mut tools = Kept::default();
        let answer = create_hatch_brush(&mut tools, (Flags(style), Color(color)));
        let negative = style.cast_signed() < 0;
        prop_assert_eq!(answer, Ok(Answer::new(u32::from(!negative))));
        prop_assert_eq!(tools.0.len(), usize::from(!negative));
    }

    /// 化粧の実線の ExtCreatePen は太さ 1 だけを作り、単色でないブラシは扱わない。
    #[test]
    fn cosmetic_extended_pens(width in 0_i32..4, style in 0_u32..2, color in any::<u32>()) {
        let (made, answer) = placed([style, color, 0, 0], |state| ext_create_pen(state, (Flags(0), Extent(width), BRUSH, Number(0), Va::new(0))));
        if style != 0 {
            prop_assert_eq!(answer, Err(Halt::Refused(Gdi32Case::NonSolidBrush.into())));
        } else if width == 1 {
            prop_assert_eq!(answer, Ok(Answer::new(1)));
            prop_assert_eq!(made, vec![Tool::Pen(Pen { style: 0, width: 1, color: ColorRef::new(color), ext: true, user: UserRuns::NONE })]);
        } else {
            prop_assert_eq!(made, Vec::new());
        }
    }

    /// LOGPEN は種類・太さ・0・色の 4 語で、EXTLOGPEN は模様の無いとき 24 バイトで色の語が同じ位置にある。
    #[test]
    fn pens_are_told_back_word_for_word(style in 0_u32..5, width in 0_u32..100, color in any::<u32>()) {
        let pen = Pen { style, width, color: ColorRef::new(color), ext: false, user: UserRuns::NONE };
        let words: Vec<u32> = pen.logpen().as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        prop_assert_eq!(words, vec![style, width, 0, color]);
        let ext: Vec<u32> = pen.extlogpen().as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        prop_assert_eq!(ext, vec![style, width, 0, color, 0, 0]);
    }
}
