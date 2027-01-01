//! ファイルの読み込みの性質: kernel32 の答えがどうでも、開いたファイルは閉じ、取ったブロックは返し、読めた中身か最後のエラーで終わる。

use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Operation, Step};

use super::files::ReadFileToBlob;
use super::{Got, Work};

/// ファイルのハンドル。
const FILE: u32 = 0x44;
/// ブロックの番地。
const BLOCK: u32 = 0x1000;
/// ID3DBlob のポインタ。
const BLOB: u32 = 0x2000;
/// 出力先。
const OUT: u32 = 0x3000;

proptest! {
    #[test]
    fn a_read_closes_and_frees_whatever_kernel32_answers(
        text in proptest::collection::vec(any::<u8>(), 1..64),
        opens in any::<bool>(),
        fits in any::<bool>(),
        reads in any::<bool>(),
        error in 1u32..100,
    ) {
        let size = u32::try_from(text.len()).unwrap();
        let mut held: sake_ordered::BTreeMap<u32, u8> = (BLOCK..).zip(text.iter().copied()).collect();
        held.extend((OUT..OUT.wrapping_add(4)).map(|at| (at, 0)));
        let (mut open, mut blocks, mut made) = (false, 0_i32, None);
        let mut step = ReadFileToBlob::start(Guest::sole(&mut held), (Va::new(0x10), WordOut::narrow(Va::new(OUT)))).unwrap();
        let answer = loop {
            let (work, job) = match step {
                Step::Ask(work, job) => (work, job),
                Step::Done(Answer { value, .. }) => break value,
            };
            let returned = |value, blocks| Got::Returned(Returned { value, blocks });
            let got = match work {
                Work::Kernel("CreateFileW", _) => {
                    open = opens;
                    returned(if opens { FILE } else { u32::MAX }, Vec::new())
                }
                Work::Kernel("GetFileSize", _) => returned(size, Vec::new()),
                Work::Alloc(_) => {
                    blocks = blocks.wrapping_add(i32::from(fits));
                    Got::Word(fits.then_some(BLOCK))
                }
                Work::Kernel("ReadFile", _) => returned(u32::from(reads), vec![size.to_le_bytes().to_vec()]),
                Work::Kernel("CloseHandle", _) => {
                    open = false;
                    returned(1, Vec::new())
                }
                Work::Free(_) => {
                    blocks = blocks.wrapping_sub(1);
                    Got::Done
                }
                Work::LastError => Got::Word(Some(error)),
                Work::Blob(bytes) => {
                    made = Some(bytes);
                    Got::Word(Some(BLOB))
                }
                other @ (Work::Kernel(..) | Work::At(..) | Work::ClearError) => return Err(proptest::test_runner::TestCaseError::fail(format!("頼まれない: {other:?}"))),
            };
            step = ReadFileToBlob::resume(Guest::sole(&mut held), job, got).unwrap();
        };
        prop_assert!(!open);
        prop_assert_eq!(blocks, 0);
        let out = u32::from_le_bytes(Guest::sole(&mut held).read(Va::new(OUT)).unwrap());
        if opens && fits && reads {
            prop_assert_eq!((answer, out, made), (0, BLOB, Some(text)));
        } else {
            prop_assert_eq!(answer >> 16, 0x8007);
            prop_assert_eq!((out, made), (0, None));
        }
    }
}
