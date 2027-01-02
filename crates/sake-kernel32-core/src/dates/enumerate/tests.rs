use proptest::prelude::*;
use sake_winapi::guest::Guest;

use super::super::calls::Wall;
use super::*;
use crate::testing::Bytes;

struct World {
    memory: Bytes,
    eras: bool,
}

impl DateTexts for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Japanese
    }

    fn wall(&mut self) -> Wall {
        Wall { utc: 0, bias: 0 }
    }

    fn eras_read(&mut self) -> &mut bool {
        &mut self.eras
    }
}

/// 列挙の、呼び返しごとに先に置く最後のエラー。
fn errors(world: &mut World, kind: u32) -> Result<Vec<Option<u32>>, Halt> {
    let mut seen = Vec::new();
    let mut step = EnumCalendarInfoA::start(world, (Va::new(1), LocaleNumber(JA_JP), Number(JAPANESE_CALENDAR), Number(kind)))?;
    while let Step::Ask(ask, next) = step {
        seen.push(ask.error);
        step = EnumCalendarInfoA::resume(world, next, Returned { value: 1, blocks: Vec::new() })?;
    }
    Ok(seen)
}

proptest! {
    /// 元号を初めて読む列挙だけが、初めの呼び返しの前に一度、最後のエラーを 0 にする。
    #[test]
    fn the_first_eras_clear_the_error_once(kinds in prop::collection::vec(1_u32..=0x37, 1..6)) {
        let mut world = World { memory: Bytes::default(), eras: false };
        for kind in kinds {
            let first = matches!(kind, 3 | 4) && !world.eras;
            let errors = errors(&mut world, kind)?;
            let cleared: Vec<usize> = errors.iter().enumerate().filter(|(_, error)| error.is_some()).map(|(at, _)| at).collect();
            prop_assert_eq!(cleared, if first { vec![0] } else { Vec::new() });
        }
    }
}
