use super::*;
use crate::testing::{Bytes, process};
use kome::ProcessId;
use proptest::prelude::*;

/// 書式の番地。
const FORMAT: u32 = 0x1_0000;
/// SYSTEMTIME の番地。
const WHEN: u32 = 0x2_0000;
/// 入れ物の番地。
const OUT: u32 = 0x3_0000;

struct World {
    memory: Bytes,
    process: ProcessId,
    page: CodePage,
    eras: bool,
}

impl World {
    fn new(page: CodePage) -> Self {
        Self { memory: Bytes::default(), process: process().1, page, eras: false }
    }

    fn moment(&mut self, fields: [u16; 8]) {
        let bytes: Vec<u8> = fields.into_iter().flat_map(u16::to_le_bytes).collect();
        self.memory.put(WHEN, &bytes);
    }
}

impl DateTexts for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn code_page(&self) -> CodePage {
        self.page
    }

    fn wall(&mut self) -> Wall {
        Wall { utc: 0, bias: 0 }
    }

    fn eras_read(&mut self) -> &mut bool {
        &mut self.eras
    }
}

fn args(locale: u32, flags: u32, format: u32, size: u32) -> Args {
    (LocaleNumber(locale), Flags(flags), Va::new(WHEN), Va::new(format), Va::new(OUT), DataLength(size))
}

type Function = fn(&mut dyn DateTexts, Args) -> Result<Answer, Halt>;

const FUNCTIONS: [(Function, bool); 4] = [(get_date_format_a, false), (get_date_format_w, true), (get_time_format_a, false), (get_time_format_w, true)];

proptest! {
    /// 大きさ 0 は書かずに必要な長さを返し、その大きさなら同じ長さを書き、一つ小さいと ERROR_INSUFFICIENT_BUFFER。
    #[test]
    fn the_answered_length_is_what_a_buffer_of_that_size_takes(
        which in 0_usize..4, year in 1601_u16..3000, month in 1_u16..13, day in 1_u16..29,
        hour in 0_u16..24, minute in 0_u16..60, second in 0_u16..60, locale in prop::sample::select(vec![0x409_u32, 0x411, 0x7F]),
    ) {
        let (function, wide_text) = FUNCTIONS[which];
        let mut world = World::new(CodePage::Japanese);
        world.moment([year, month, 0, day, hour, minute, second, 0]);
        let measured = function(&mut world, args(locale, 0, 0, 0)).unwrap();
        prop_assert!(measured.error.is_none() && measured.value > 1);
        prop_assert_eq!(world.memory.byte(OUT), None);
        let needed = measured.value;
        let filled = function(&mut world, args(locale, 0, 0, needed)).unwrap();
        prop_assert_eq!(filled.value, needed);
        let unit = if wide_text { 2 } else { 1 };
        let end = needed.checked_sub(1).and_then(|last| last.checked_mul(unit)).and_then(|at| OUT.checked_add(at)).unwrap();
        prop_assert_eq!(world.memory.byte(end), Some(0));
        let short = function(&mut world, args(locale, 0, 0, needed.checked_sub(1).unwrap())).unwrap();
        prop_assert_eq!((short.value, short.error), (0, Some(WinError::INSUFFICIENT_BUFFER)));
    }

    /// 日付の欄が暦に無ければ日付の関数だけが、時刻の欄が範囲の外なら時刻の関数だけが断る。
    #[test]
    fn each_function_checks_only_its_own_fields(month in 13_u16.., hour in 24_u16..) {
        let mut world = World::new(CodePage::Western);
        world.moment([2000, month, 0, 1, 1, 1, 1, 0]);
        prop_assert_eq!(get_date_format_w(&mut world, args(0x409, 0, 0, 0)).unwrap().error, Some(WinError::INVALID_PARAMETER));
        prop_assert_eq!(get_time_format_w(&mut world, args(0x409, 0, 0, 0)).unwrap().error, None);
        world.moment([2000, 1, 0, 1, hour, 1, 1, 0]);
        prop_assert_eq!(get_time_format_a(&mut world, args(0x409, 0, 0, 0)).unwrap().error, Some(WinError::INVALID_PARAMETER));
        prop_assert_eq!(get_date_format_a(&mut world, args(0x409, 0, 0, 0)).unwrap().error, None);
    }

    /// 予約のビットのある地域は ERROR_INVALID_PARAMETER、測っていない地域は扱わない使い方。
    #[test]
    fn other_locales_are_not_answered(low in 0x500_u32..0xFFFF, high in 1_u32..0x1000) {
        let mut world = World::new(CodePage::Western);
        let reserved = get_date_format_w(&mut world, args(high << 20 | low, 0, 0, 0)).unwrap();
        prop_assert_eq!(reserved.error, Some(WinError::INVALID_PARAMETER));
        prop_assume!(low != 0x800 && low != 0xFFFF);
        let unknown = get_date_format_w(&mut world, args(0x1_0000 | low, 0, 0, 0));
        prop_assert_eq!(unknown, Err(refused(Kernel32Case::DateLocaleUnmeasured)));
    }

    /// 書式の文字列は、256 単位から ERROR_INVALID_PARAMETER。A 版の 128 文字からの答えは最後のエラーを 0 にする。
    #[test]
    fn long_patterns_are_refused_and_long_ansi_answers_clear_the_error(length in 1_usize..300) {
        let mut world = World::new(CodePage::Western);
        world.moment([2000, 1, 0, 1, 1, 1, 1, 0]);
        let mut pattern = vec![b'-'; length];
        pattern.push(0);
        world.memory.put(FORMAT, &pattern);
        let answer = get_date_format_a(&mut world, args(0x409, 0, FORMAT, 0)).unwrap();
        if length >= TEXT_LIMIT {
            prop_assert_eq!(answer.error, Some(WinError::INVALID_PARAMETER));
        } else {
            prop_assert_eq!(usize::try_from(answer.value).ok(), length.checked_add(1));
            prop_assert_eq!(answer.error, (length >= HEAP_ANSWER).then_some(WinError::SUCCESS));
        }
    }
}

proptest! {
    /// 名前が NULL の `GetDateFormatEx`・`GetTimeFormatEx` は、既定の地域の W 版と同じ答え。空の名前の暦は受け取らない。
    #[test]
    fn a_null_name_is_the_default_locale(year in 1601_u16..3000, month in 1_u16..13, day in 1_u16..29, japanese in any::<bool>()) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let answers = |named_form: bool, time: bool| {
            let mut world = World::new(page);
            world.moment([year, month, 0, day, 1, 2, 3, 0]);
            let (locale, flags, when, format, out, size) = args(0, 0, 0, 64);
            let answer = match (named_form, time) {
                (true, false) => named::get_date_format_ex(&mut world, (Va::new(0), flags, when, format, out, size, Va::new(0))),
                (true, true) => named::get_time_format_ex(&mut world, (Va::new(0), flags, when, format, out, size)),
                (false, false) => get_date_format_w(&mut world, (locale, flags, when, format, out, size)),
                (false, true) => get_time_format_w(&mut world, (locale, flags, when, format, out, size)),
            };
            (answer.unwrap(), world.memory.byte(OUT))
        };
        for time in [false, true] {
            prop_assert_eq!(answers(true, time), answers(false, time));
        }
        let mut world = World::new(page);
        world.memory.put(FORMAT, &[0, 0]);
        let calendar = (Va::new(0), Flags(0), Va::new(WHEN), Va::new(0), Va::new(OUT), DataLength(64), Va::new(FORMAT));
        prop_assert_eq!(named::get_date_format_ex(&mut world, calendar).unwrap(), Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
}
