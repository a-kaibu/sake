use proptest::prelude::*;

use kome::ProcessId;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::portable::{MediaTypeAt, Portable as _, WordOut};
use sake_winapi::word::Word;
use sake_winapi::step::{Halt, Operation, Step};

use super::shape::Type;
use super::{CopyMediaType, CreateMediaType, DeleteMediaType, DuplicateMediaType, FreeMediaType, InitMediaType, S_OK};

/// 番地 0 からの平らな入れ物。
struct Flat(Vec<u8>);

impl Flat {
    fn new() -> Self {
        Self(vec![0xCC; 0x1000])
    }

    fn range(&mut self, at: Va, len: usize) -> &mut [u8] {
        let start = usize::try_from(at.get()).unwrap();
        &mut self.0[start..start.saturating_add(len)]
    }

    fn word(&mut self, at: u32) -> u32 {
        Guest::sole(self).words::<1>(Va::new(at)).map(|[word]| word).unwrap()
    }
}

impl Memory for Flat {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        into.copy_from_slice(self.range(at, into.len()));
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.range(at, bytes.len()).copy_from_slice(bytes);
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

const FROM: u32 = 0x100;
const TO: u32 = 0x200;
const OUT: u32 = 0x300;
const SOURCE: u32 = 0x400;
const BLOCKS: [u32; 2] = [0x800, 0x900];

/// 頼みに、順に [`BLOCKS`] の番地を渡して最後まで進める。
fn allocate<O>(memory: &mut Flat, args: O::Args) -> u32
where
    O: for<'a> Operation<State<'a> = Guest<'a>, Ask = sake_winapi::alloc::Allocate>,
{
    let mut step = O::start(Guest::sole(memory), args).unwrap();
    loop {
        match step {
            Step::Done(answer) => return answer.value,
            Step::Ask(asked, next) => {
                let given = asked.0.iter().zip(BLOCKS).map(|(_, block)| block).collect();
                step = O::resume(Guest::sole(memory), next, Some(given)).unwrap();
            }
        }
    }
}

/// 解放の頼みに全て成功と答え、放した番地を順に返す。
fn release<O>(memory: &mut Flat, args: O::Args) -> Vec<u32>
where
    O: for<'a> Operation<State<'a> = Guest<'a>, Ask = sake_winapi::alloc::Release>,
{
    let mut step = O::start(Guest::sole(memory), args).unwrap();
    let mut freed = Vec::new();
    loop {
        match step {
            Step::Done(answer) => {
                assert_eq!(answer.value, S_OK);
                return freed;
            }
            Step::Ask(asked, next) => {
                freed.push(asked.block);
                step = O::resume(Guest::sole(memory), next, true).unwrap();
            }
        }
    }
}

fn width(wide: bool) -> Word {
    if wide { Word::Wide } else { Word::Narrow }
}

fn typed(at: u32, wide: bool) -> MediaTypeAt {
    MediaTypeAt::from_slot(u64::from(at), width(wide)).unwrap()
}

fn out(wide: bool) -> WordOut {
    WordOut::from_slot(u64::from(OUT), width(wide)).unwrap()
}

/// `at` に、持ち主より前が `head` で `format` の書式を持つ型を置く。
fn source(memory: &mut Flat, at: u32, wide: bool, head: u8, format: &[u8]) {
    let fields = Type { at, width: width(wide) }.fields();
    let mut guest = Guest::sole(memory);
    guest.write(Va::new(at), &vec![head; usize::try_from(fields.bytes).unwrap()]).unwrap();
    let size = u32::try_from(format.len()).unwrap();
    guest.write(Va::new(fields.format_size), &size.to_le_bytes()).unwrap();
    let pointer: Vec<u8> = Type { at, width: width(wide) }.pointer(SOURCE);
    guest.write(Va::new(fields.format), &pointer).unwrap();
    guest.write(Va::new(SOURCE), format).unwrap();
}

/// 型 `at` の持ち主・書式の大きさ・書式の番地。
fn tail(memory: &mut Flat, at: u32, wide: bool) -> [u32; 3] {
    let fields = Type { at, width: width(wide) }.fields();
    [memory.word(fields.owner), memory.word(fields.format_size), memory.word(fields.format)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn prop_init_points_at_a_new_format(size in 0..64_u32, wide: bool) {
        let mut memory = Flat::new();
        let value = allocate::<InitMediaType>(&mut memory, (typed(TO, wide), DataLength(size)));
        prop_assert_eq!(value, S_OK);
        prop_assert_eq!(tail(&mut memory, TO, wide), [0, size, if size == 0 { 0 } else { BLOCKS[0] }]);
    }

    #[test]
    fn prop_a_copy_has_the_same_head_and_format(head: u8, format in prop::collection::vec(any::<u8>(), 0..48), duplicate: bool, wide: bool) {
        let mut memory = Flat::new();
        source(&mut memory, FROM, wide, head, &format);
        let (made, block) = if duplicate {
            prop_assert_eq!(allocate::<DuplicateMediaType>(&mut memory, (out(wide), typed(FROM, wide))), S_OK);
            (memory.word(OUT), BLOCKS[1])
        } else {
            prop_assert_eq!(allocate::<CopyMediaType>(&mut memory, (typed(TO, wide), typed(FROM, wide))), S_OK);
            (TO, BLOCKS[0])
        };
        prop_assert_eq!(&memory.range(Va::new(made), 60).to_vec(), &vec![head; 60]);
        let size = u32::try_from(format.len()).unwrap();
        prop_assert_eq!(tail(&mut memory, made, wide), [0, size, if format.is_empty() { 0 } else { block }]);
        if !format.is_empty() {
            prop_assert_eq!(&memory.range(Va::new(block), format.len()).to_vec(), &format);
        }
    }

    #[test]
    fn prop_a_created_type_has_its_format(size in 0..64_u32, wide: bool) {
        let mut memory = Flat::new();
        prop_assert_eq!(allocate::<CreateMediaType>(&mut memory, (out(wide), DataLength(size))), S_OK);
        prop_assert_eq!(memory.word(OUT), BLOCKS[0]);
        prop_assert_eq!(tail(&mut memory, BLOCKS[0], wide), [0, size, if size == 0 { 0 } else { BLOCKS[1] }]);
    }

    #[test]
    fn prop_freeing_releases_the_format_then_the_type(size in 0..64_u32, delete: bool, wide: bool) {
        let mut memory = Flat::new();
        source(&mut memory, FROM, wide, 0, &vec![0; usize::try_from(size).unwrap()]);
        let fields = Type { at: FROM, width: width(wide) }.fields();
        if size == 0 {
            Guest::sole(&mut memory).write(Va::new(fields.format), &[0; 4]).unwrap();
        }
        let args = (typed(FROM, wide),);
        let freed = if delete { release::<DeleteMediaType>(&mut memory, args) } else { release::<FreeMediaType>(&mut memory, args) };
        let mut want: Vec<u32> = if size == 0 { vec![] } else { vec![SOURCE] };
        if delete {
            want.push(FROM);
        }
        prop_assert_eq!(freed, want);
        let [_, kept, format] = tail(&mut memory, FROM, wide);
        prop_assert_eq!((kept, format), (size, 0));
    }
}
