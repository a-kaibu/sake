//! 面への読み込みの性質。

use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Color, ComObject, D3dFormat, DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Operation, Step};

use super::surface::Locked;
use super::*;
use crate::calls::outside::{Ansi, INVALIDCALL, INVALIDDATA};

/// 二つの面と装置と、その仮想関数の表。
const TARGET: u32 = 0x100;
const SOURCE: u32 = 0x200;
const DEVICE: u32 = 0x300;
const SURFACE_METHODS: u32 = 0x400;
const DEVICE_METHODS: u32 = 0x600;
/// 方法の番地の先頭。
const SURFACE_CODE: u32 = 0xA000;
const DEVICE_CODE: u32 = 0xD000;
/// 読む画素と、ロックした面。
const PIXELS: u32 = 0x1000;
const LOCKED: u32 = 0x2000;
const LOCKED_BYTES: u32 = 0x400;
/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;
/// D3DX_FILTER_NONE。
const NONE: u32 = 1;

struct World {
    memory: BTreeMap<u32, u8>,
    cpu: Cpu,
    /// 呼んだ方法: (面なら true、番号)。
    calls: Vec<(bool, u32)>,
    /// 置いた最後のエラー。
    errors: Vec<u32>,
    /// 面の大きさ。
    size: (u32, u32),
    /// ロックした面の行の間。
    pitch: u32,
    /// 面の置き場。
    pool: u32,
}

impl World {
    fn new(size: (u32, u32), pitch: u32, pool: u32) -> World {
        let mut memory: BTreeMap<u32, u8> = (PIXELS..LOCKED.saturating_add(LOCKED_BYTES)).map(|at| (at, 0)).collect();
        for (object, table) in [(TARGET, SURFACE_METHODS), (SOURCE, SURFACE_METHODS), (DEVICE, DEVICE_METHODS)] {
            memory.extend((object..).zip(table.to_le_bytes()));
        }
        for (table, code) in [(SURFACE_METHODS, SURFACE_CODE), (DEVICE_METHODS, DEVICE_CODE)] {
            for number in 0..40u32 {
                let at = table.saturating_add(number.saturating_mul(4));
                memory.extend((at..).zip(code.saturating_add(number).to_le_bytes()));
            }
        }
        World { memory, cpu: Cpu::new(0), calls: Vec::new(), errors: Vec::new(), size, pitch, pool }
    }

    fn math(&mut self) -> Math<'_> {
        Math { guest: Guest::sole(&mut self.memory), cpu: Some(&mut self.cpu) }
    }

    fn method(&mut self, invoke: &Invoke) -> Returned {
        let is_device = invoke.target >= DEVICE_CODE;
        let number = invoke.target.saturating_sub(if is_device { DEVICE_CODE } else { SURFACE_CODE });
        self.calls.push((!is_device, number));
        let mut blocks: Vec<Vec<u8>> = invoke.args.iter().filter_map(|arg| if let Argument::Block(block) = arg { Some(block.clone()) } else { None }).collect();
        let words: Vec<u32> = match (is_device, number) {
            (false, 12) => vec![A8R8G8B8, 1, 0, self.pool, 0, 0, self.size.0, self.size.1],
            (false, 13) => vec![self.pitch, LOCKED],
            (false, 3) => vec![DEVICE],
            _ => Vec::new(),
        };
        if let Some(first) = blocks.first_mut().filter(|_| !words.is_empty()) {
            *first = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        }
        Returned { value: 0, blocks }
    }

    /// 操作 `O` を終わりまで進める。
    fn run<O: for<'a> Operation<State<'a> = Math<'a>, Ask = Need, Next = Loading>>(&mut self, args: O::Args) -> Result<Answer, TestCaseError> {
        let failed = |halt| TestCaseError::fail(format!("{halt:?}"));
        let mut step = O::start(self.math(), args).map_err(failed)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(need, next) => {
                    let reply = match need {
                        Need::Call(invoke) => self.method(&invoke),
                        Need::Report(reporting) => {
                            self.errors.extend(reporting.error);
                            self.method(&reporting.invoke)
                        }
                        Need::Note(error) => {
                            self.errors.push(error.number());
                            Returned { value: 0, blocks: Vec::new() }
                        }
                        Need::Take(_) | Need::Return(_) | Need::Face(_) | Need::Discard(_) | Need::Blob(_) | Need::Fill { .. } | Need::Read(_) | Need::Resource { .. } => return Err(TestCaseError::fail("面への読み込みに要らない頼み")),
                    };
                    step = O::resume(self.math(), next, reply).map_err(failed)?;
                }
            }
        }
    }

    fn byte(&self, at: u32) -> u8 {
        self.memory.get(&at).copied().unwrap_or(0)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn the_surface_is_locked_written_and_released(width in 1u32..5, height in 1u32..5, pad in 0u32..3, seed in any::<u8>()) {
        let line = width.saturating_mul(4);
        let pitch = line.saturating_add(pad.saturating_mul(4));
        let mut world = World::new((width, height), pitch, 1);
        let bytes: Vec<u8> = (0..line.saturating_mul(height)).map(|at| seed.wrapping_add(at.to_le_bytes()[0])).collect();
        world.memory.extend((PIXELS..).zip(bytes.iter().copied()));
        let rect = PIXELS.saturating_add(0x100);
        world.memory.extend((rect..).zip([0, 0, width, height].iter().flat_map(|side: &u32| side.to_le_bytes())));
        let args = (ComObject(TARGET), Va::new(0), Va::new(0), Va::new(PIXELS), D3dFormat(A8R8G8B8), DataLength(line), Va::new(0), Va::new(rect), Flags(NONE), Color(0));
        prop_assert_eq!(world.run::<LoadFromMemory>(args)?, Answer::new(0));
        prop_assert_eq!(&world.calls, &[(true, 12), (true, 13), (true, 1), (true, 14), (true, 2)]);
        prop_assert_eq!(&world.errors, &[WinError::MOD_NOT_FOUND.number()]);
        for row in 0..height {
            for at in 0..line {
                let written = world.byte(LOCKED.saturating_add(row.saturating_mul(pitch)).saturating_add(at));
                let given = world.byte(PIXELS.saturating_add(row.saturating_mul(line)).saturating_add(at));
                prop_assert_eq!(written, given);
            }
        }
        world.calls.clear();
        let none = (ComObject(0), Va::new(0), Va::new(0), Va::new(PIXELS), D3dFormat(A8R8G8B8), DataLength(line), Va::new(0), Va::new(rect), Flags(NONE), Color(0));
        prop_assert_eq!(world.run::<LoadFromMemory>(none)?, Answer::new(INVALIDCALL));
        prop_assert!(world.calls.is_empty());
    }

    #[test]
    fn a_picture_is_checked_before_the_surface(junk in 1u8.., size in 4u32..16) {
        let mut world = World::new((2, 2), 8, 1);
        world.memory.extend((PIXELS..).zip([junk, 0, 0, 0]));
        let args = (ComObject(TARGET), Va::new(0), Va::new(0), Va::new(PIXELS), sake_winapi::args::Capacity(size), Va::new(0), Flags(NONE), Color(0), Va::new(0));
        prop_assert_eq!(world.run::<LoadFromFileInMemory>(args)?, Answer::new(INVALIDDATA));
        prop_assert!(world.calls.is_empty());
        let nameless = (ComObject(TARGET), Va::new(0), Va::new(0), Va::new(0), Va::new(0), Flags(NONE), Color(0), Va::new(0));
        prop_assert_eq!(world.run::<LoadFromFile<Ansi>>(nameless)?, Answer::new(INVALIDCALL));
        let looked = LoadFromResource::<Ansi>::start(world.math(), (ComObject(TARGET), Va::new(0), Va::new(0), sake_winapi::args::Hinstance(0), Va::new(PIXELS), Va::new(0), Flags(NONE), Color(0), Va::new(0)));
        let Ok(Step::Ask(Need::Resource { .. }, next)) = looked else { return Err(TestCaseError::fail("資源を引かない")) };
        let missing = LoadFromResource::<Ansi>::resume(world.math(), next, Returned { value: 0, blocks: Vec::new() });
        prop_assert!(matches!(missing, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDDATA)));
    }

    #[test]
    fn surfaces_in_the_default_pool_are_stretched(width in 1u32..64, height in 1u32..64) {
        let mut world = World::new((width, height), 0, 0);
        let args = (ComObject(TARGET), Va::new(0), Va::new(0), ComObject(SOURCE), Va::new(0), Va::new(0), Flags(NONE), Color(0));
        prop_assert_eq!(world.run::<LoadFromSurface>(args)?, Answer::new(0));
        prop_assert_eq!(&world.calls, &[(true, 12), (true, 12), (true, 3), (false, 34), (false, 2)]);
        prop_assert_eq!(&world.errors, &[WinError::MOD_NOT_FOUND.number()]);
    }

    #[test]
    fn rows_are_written_a_pitch_apart(line in 1usize..8, rows in 1u32..5, pad in 0u32..4) {
        let mut memory: BTreeMap<u32, u8> = (LOCKED..LOCKED.saturating_add(0x100)).map(|at| (at, 0)).collect();
        let pitch = u32::try_from(line).unwrap_or(0).saturating_add(pad);
        let made: Vec<u8> = (1..=rows).flat_map(|row| vec![row.to_le_bytes()[0]; line]).collect();
        prop_assert_eq!(write_rows(&mut Guest::sole(&mut memory), &made, line, Locked { pitch, bits: LOCKED }), Ok(()));
        for row in 0..rows {
            let at = LOCKED.saturating_add(row.saturating_mul(pitch));
            prop_assert_eq!(memory.get(&at).copied(), Some(row.saturating_add(1).to_le_bytes()[0]));
        }
        prop_assert_eq!(write_rows(&mut Guest::sole(&mut memory), &made, 0, Locked { pitch, bits: 0 }), Ok(()));
    }

    #[test]
    fn blocks_of_the_same_form_are_copied(bytes in proptest::collection::vec(any::<u8>(), 8), dither in any::<bool>()) {
        let size = sake_geom::Size { width: 4, height: 4 };
        let made = blocks_made(0x027F, (crate::dxt::Codec::Dxt1, dither), size, (Some(crate::dxt::Codec::Dxt1), crate::load::Format::A8R8G8B8, &bytes));
        prop_assert_eq!(made, Ok(bytes));
    }
}
