use proptest::prelude::*;
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::palette::model::{Bytes, process, put};

const AT: u32 = 0x1000;
const NAME: u32 = 0x3000;

/// 足したフォントを覚えるだけの表。`room` 個まで足せる。
struct Shelf {
    fonts: Vec<Font>,
    room: usize,
}

impl Fonts for Shelf {
    fn bind(&self, _: &Font, _: CodePage) -> Bound {
        Bound::Raster
    }

    fn add_font(&mut self, font: Font) -> Option<Hgdi> {
        if self.fonts.len() == self.room {
            return None;
        }
        self.fonts.push(font);
        Some(Hgdi(u32::try_from(self.fonts.len()).expect("数")))
    }
}

fn shelf() -> Shelf {
    Shelf { fonts: Vec::new(), room: 4 }
}

fn making<'a>(shelf: &'a mut Shelf, memory: &'a mut Bytes) -> Making<'a> {
    Making { table: shelf, guest: Guest::new(memory, process()), code_page: CodePage::Western }
}

fn named_arguments(height: i32, name: u32) -> Arguments {
    let zero = Number(0);
    (Extent(height), Extent(0), zero, zero, Number(700), Bool32(1), Bool32(0), Bool32(0), Number(1), zero, zero, zero, zero, Va::new(name))
}

proptest! {
    /// CreateFontA と CreateFontW は同じ ASCII の名前から同じ名前と 7 語のフォントを作り、実体に結ぶ。
    #[test]
    fn both_widths_make_the_same_font(height in any::<i32>(), name in proptest::collection::vec(b'a'..=b'z', 0..FACE_LEN)) {
        let (mut made, mut memory) = (shelf(), Bytes::default());
        put(&mut memory, AT, &[name.clone(), vec![0]].concat());
        put(&mut memory, NAME, &[name.iter().flat_map(|byte| [*byte, 0]).collect::<Vec<u8>>(), vec![0, 0]].concat());
        create_font_a(making(&mut made, &mut memory), named_arguments(height, AT)).expect("A");
        create_font_w(making(&mut made, &mut memory), named_arguments(height, NAME)).expect("W");
        let [a, w] = made.fonts.as_slice() else { return Err(TestCaseError::fail("二つ")) };
        prop_assert_eq!(a.name(), name.as_slice());
        prop_assert_eq!(w.name(), name.as_slice());
        prop_assert_eq!(a.header(), w.header());
        prop_assert_eq!(a.bound, Bound::Raster);
        prop_assert!(a.written().is_none() && w.written().is_some());
    }

    /// CreateFontIndirectA と CreateFontIndirectW と CreateFontIndirectExW は、NULL なら何も作らず、他は 7 語を写す。
    #[test]
    fn indirect_fonts_copy_the_header(words in any::<[u32; 7]>(), axes in 0u32..20) {
        let (mut made, mut memory) = (shelf(), Bytes::default());
        for handler in [create_font_indirect_a, create_font_indirect_w, create_font_indirect_ex_w] {
            let null = handler(making(&mut made, &mut memory), (Va::new(0),));
            if let Ok(answer) = null {
                prop_assert_eq!(answer.value, 0);
            }
        }
        let mut record = vec![0u8; RECORD_LEN];
        for (slot, byte) in record.iter_mut().zip(words.into_iter().flat_map(u32::to_le_bytes)) {
            *slot = byte;
        }
        put(&mut memory, AT, &record);
        create_font_indirect_a(making(&mut made, &mut memory), (Va::new(AT),)).expect("A");
        create_font_indirect_w(making(&mut made, &mut memory), (Va::new(AT),)).expect("W");
        put(&mut memory, AT + AXES_AT, &axes.to_le_bytes());
        let ex = create_font_indirect_ex_w(making(&mut made, &mut memory), (Va::new(AT),)).expect("Ex");
        prop_assert_eq!(ex.value != 0, axes <= MOST_AXES);
        for font in &made.fonts {
            prop_assert_eq!(*font.header(), words);
        }
    }

    /// wide_font は 28 バイトより短い並びを断り、add はハンドルが尽きれば止まる。
    #[test]
    fn short_records_and_full_tables_stop(length in 0usize..HEADER_LEN) {
        prop_assert!(wide_font(&vec![0; length], DESIGN_STAMP, CodePage::Western).is_err());
        let (mut full, mut memory) = (Shelf { fonts: Vec::new(), room: 0 }, Bytes::default());
        prop_assert!(create_font_a(making(&mut full, &mut memory), named_arguments(1, 0)).is_err());
    }
}
