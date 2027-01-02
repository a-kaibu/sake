use proptest::prelude::*;
use sake_image::Size;
use sake_image::gif_write::{self, Table};

use super::{Book, Coder, Draft, fed};
use crate::refusal::Refusal;

proptest! {
    /// 見出しはファイルの最初の絵だけ、絵の前の部分は絵の最初の行だけに付き、画素は集めた番号の全て。画面は辺ごとの最大。
    /// 表の無い絵は断る。
    #[test]
    fn the_header_is_written_once(width in 1_u32..20, rows in proptest::collection::vec(0_u8..4, 1..40)) {
        let colors = vec![0xff00_0000, 0xffff_0000, 0xff00_ff00, 0xff00_00ff];
        let size = Size { width, height: 2 };
        let mut draft = Draft { size: Some(size), colors: colors.clone(), ..Draft::default() };
        let mut book = Book::default();
        prop_assert_eq!(book.screen(), None);
        let first = fed(&mut draft, &mut book, &rows).map_err(|_| TestCaseError::fail("no colors"))?;
        let head = gif_write::header(size, None).ok_or_else(|| TestCaseError::fail("header"))?;
        prop_assert!(first.starts_with(&head));
        prop_assert_eq!(first.get(head.len()).copied(), Some(0x2C));
        prop_assert!(book.headed());
        prop_assert_eq!(fed(&mut draft, &mut book, &rows), Ok(Vec::new()));
        let Some(Coder::Gif(picture)) = draft.writer.take() else { return Err(TestCaseError::fail("no picture")) };
        prop_assert_eq!(picture.finish(), gif_write::data(&rows.repeat(2), Table::new(&colors)));
        let mut tall = Draft { size: Some(Size { width: 1, height: 30 }), colors, ..Draft::default() };
        let second = fed(&mut tall, &mut book, &rows).map_err(|_| TestCaseError::fail("no colors"))?;
        prop_assert_eq!(second.first().copied(), Some(0x2C));
        prop_assert_eq!(book.screen(), gif_write::screen(Size { width, height: 30 }));
        let mut bare = Draft { size: Some(size), ..Draft::default() };
        prop_assert_eq!(fed(&mut bare, &mut Book::default(), &rows), Err(Refusal::PaletteUnavailable));
    }

    /// 透過色は、透過色を持つ表が次に現れるまで残り、色を決めない絵にも付く。
    #[test]
    fn a_transparent_colour_stays_until_another(at in 0_usize..4, rows in proptest::collection::vec(0_u8..4, 1..8)) {
        let opaque = vec![0xff00_0000; 4];
        let mut clear = opaque.clone();
        *clear.get_mut(at).ok_or_else(|| TestCaseError::fail("index"))? = 0;
        let mut book = Book::default();
        book.palette(clear);
        book.palette(opaque);
        let mut draft = Draft { size: Some(Size { width: 1, height: 1 }), ..Draft::default() };
        let out = fed(&mut draft, &mut book, &rows).map_err(|_| TestCaseError::fail("no colors"))?;
        let number = u8::try_from(at).map_err(|_| TestCaseError::fail("index"))?;
        prop_assert!(out.windows(8).any(|bytes| bytes == [0x21, 0xF9, 4, 1, 0, 0, number, 0]));
    }
}
