use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;
use crate::colorref::ColorRef;
use crate::logfont::Plain;
use crate::palette::model::{Bytes, process, put};
use crate::tools::brush::Brush;

const OUT: u32 = 0x2000;

/// 一つのオブジェクトの形を返すだけの表。
struct One {
    shape: fn() -> Shape,
    gone: Option<Family>,
    named: bool,
}

impl Objects for One {
    fn shape(&self, _: Hgdi) -> Shape {
        (self.shape)()
    }

    fn gone_family(&self, _: Hgdi) -> Option<Family> {
        self.gone
    }

    fn deleted_dc(&self, _: Hgdi) -> bool {
        true
    }

    fn first_profile_name(&mut self) -> bool {
        !std::mem::replace(&mut self.named, true)
    }
}

fn one(shape: fn() -> Shape) -> One {
    One { shape, gone: None, named: false }
}

fn ask(table: &mut One, memory: &mut Bytes, wide: bool, size: u32, out: u32) -> Option<Answer> {
    let lent = Describing { table, guest: Guest::new(memory, process()), code_page: CodePage::Western };
    let call = if wide { get_object_w } else { get_object_a };
    call(lent, (Hdc(1), DataLength(size), Va::new(out))).ok()
}

/// `OUT` から 512 バイトを 0xCC で埋めた出力先。
fn room() -> Bytes {
    let mut memory = Bytes::default();
    put(&mut memory, OUT, &[0xCC; 1024]);
    memory
}

fn font() -> Shape {
    Shape::Font(Box::new(Font::named(Plain { height: 12, weight: 400, charset: 0, quality: 0, face: [0; 32] })))
}

proptest! {
    /// 書いたバイトの数は、返す値と頼んだ大きさを超えず、出力先が NULL なら何も書かない。
    #[test]
    fn writes_stay_within_the_asked_size(size in 0u32..400, wide in any::<bool>(), null in any::<bool>()) {
        let shapes: [fn() -> Shape; 6] = [
            || Shape::Device([1; 6]),
            || Shape::Dib([2; 6], Some([3; 15])),
            || Shape::Brush(Brush::Solid(ColorRef::new(0x0012_3456)), None),
            || Shape::Palette(vec![0; 3]),
            || Shape::GoneFont,
            font,
        ];
        for shape in shapes {
            let mut memory = room();
            let answer = ask(&mut one(shape), &mut memory, wide, size, if null { 0 } else { OUT });
            let written: Vec<u32> = memory.iter().filter(|(_, byte)| **byte != 0xCC).map(|(at, _)| *at).collect();
            if null {
                prop_assert!(written.is_empty());
                prop_assert!(answer.is_none_or(|answer| answer.value > 0));
            } else {
                prop_assert!(written.iter().all(|at| (OUT..OUT.saturating_add(size)).contains(at)));
                if let Some(answer) = answer {
                    prop_assert!(size != 0 || written.is_empty(), "{answer:?}");
                }
            }
        }
    }

    /// 領域と DC は ERROR_INVALID_HANDLE、表に無い値は消したものの種類の大きさを答える。
    #[test]
    fn handles_and_gone_objects_answer_by_kind(size in 1u32..100) {
        let mut memory = room();
        let refused = Answer::fail(WinError::INVALID_HANDLE, 0);
        prop_assert_eq!(ask(&mut one(|| Shape::Handle), &mut memory, false, size, OUT), Some(refused));
        let missing = || Shape::Missing;
        prop_assert_eq!(ask(&mut one(missing), &mut memory, false, size, OUT), Some(Answer::new(0)));
        let mut brush = One { gone: Some(Family::Brush), ..one(missing) };
        prop_assert_eq!(ask(&mut brush, &mut memory, false, 0, 0), Some(Answer::new(LOGBRUSH_LEN)));
        prop_assert_eq!(ask(&mut brush, &mut memory, false, size, OUT), Some(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(ask(&mut brush, &mut memory, false, size, 0), None);
        prop_assert_eq!(ask(&mut one(|| Shape::Metafile), &mut memory, false, size, OUT), None);
        prop_assert_eq!(&memory, &room());
    }

    /// 色空間のプロファイルの名前を求めて最後のエラーを変えるのは、初めての一度だけ。
    #[test]
    fn the_profile_is_named_once(_seed in any::<u8>()) {
        let mut memory = room();
        let mut table = one(|| Shape::ColorSpace(ColorSpace::STANDARD));
        let first = ask(&mut table, &mut memory, true, crate::colorspace::LENGTH_W, OUT);
        let second = ask(&mut table, &mut memory, true, crate::colorspace::LENGTH_W, OUT);
        prop_assert_eq!(second, Some(Answer::new(crate::colorspace::LENGTH_W)));
        prop_assert_eq!(first, Some(Answer::fail(WinError::FILE_NOT_FOUND, crate::colorspace::LENGTH_W)));
    }
}
