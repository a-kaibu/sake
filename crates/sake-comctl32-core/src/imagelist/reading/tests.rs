//! ImageList_Read を、目印の違う流れと失敗する流れの模型に当てる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{ImageListRead, Reader, Request, Told, strip_shape};
use crate::stream::{HEAD_LEN, Head, Kind, MAGIC, Strip, VERSION};

const STREAM: u32 = 0x100;
const TABLE: u32 = 0x200;
const READ: u32 = 0x300;

fn memory() -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for at in 0..0x400 {
        memory.insert(at, 0);
    }
    for (at, word) in [(STREAM, TABLE), (TABLE.saturating_add(12), READ)] {
        for (at, byte) in (at..).zip(word.to_le_bytes()) {
            memory.insert(at, byte);
        }
    }
    memory
}

/// Read が `value` と `bytes` を返す流れを読み切った答え。呼んだ読みの大きさも返す。
fn read(value: u32, bytes: &[u8]) -> Result<(Step<Request, super::Next>, Vec<u32>), Halt> {
    let mut memory = memory();
    let mut listed = false;
    let mut step = ImageListRead::start(Reader { guest: Guest::sole(&mut memory), listed: &mut listed }, (Va::new(STREAM),))?;
    let mut asked = Vec::new();
    while let Step::Ask(Request::Read(invoke), next) = step {
        asked.push(invoke.args.len().try_into().unwrap());
        let told = Told::Returned(Returned { value, blocks: vec![bytes.to_vec()] });
        step = ImageListRead::resume(Reader { guest: Guest::sole(&mut memory), listed: &mut listed }, next, told)?;
    }
    Ok((step, asked))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_band_header_of_another_size_is_null(size in any::<u32>().prop_filter("40 の他", |size| *size != 40)) {
        let head = Head { count: 0, capacity: 1, grow: 4, size: [16, 16], background: 0, kind: Kind::Section };
        let mut header = vec![0; 40];
        header[..4].copy_from_slice(&size.to_le_bytes());
        prop_assert_eq!(strip_shape(&header, &head, Strip::Color), Ok(None));
    }

    #[test]
    fn a_failing_read_answers_null(value in 0x8000_0000u32..) {
        let (step, asked) = read(value, &[]).unwrap();
        prop_assert!(matches!(step, Step::Done(done) if done == Answer::new(0)));
        prop_assert_eq!(asked.len(), 1);
    }

    #[test]
    fn a_head_without_its_marks_answers_null(magic in any::<u16>(), version in any::<u16>()) {
        prop_assume!(u32::from(magic) != MAGIC || u32::from(version) != VERSION);
        let mut head = vec![0; HEAD_LEN.try_into().unwrap()];
        head[..2].copy_from_slice(&magic.to_le_bytes());
        head[2..4].copy_from_slice(&version.to_le_bytes());
        let (step, _) = read(0, &head).unwrap();
        prop_assert!(matches!(step, Step::Done(done) if done == Answer::new(0)));
    }
}
