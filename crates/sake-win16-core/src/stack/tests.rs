//! 二つの幅のスタックの並べ方の試験。

use proptest::prelude::*;

use super::*;

fn arg() -> impl Strategy<Value = Arg> {
    let bytes = || prop::collection::vec(any::<u8>(), 0..40);
    prop_oneof![any::<u32>().prop_map(Arg::Value), bytes().prop_map(Arg::Bytes), (bytes(), bytes()).prop_map(|(bytes, then)| Arg::Linked { bytes, then })]
}

/// 書いたものの、頭と終わりの番地。
fn range(write: &Write) -> (u32, u32) {
    (write.at.get(), write.at.get().checked_add(u32::try_from(write.bytes.len()).unwrap()).unwrap())
}

/// `writes` が `at` から書いた `len` バイト。
fn written(writes: &[Write], at: u32, len: usize) -> &[u8] {
    let write = writes.iter().find(|write| write.at.get() == at && write.bytes.len() >= len).unwrap();
    &write.bytes[..len]
}

proptest! {
    /// 写しは ESP の下に、低い方へ重ならずに並び、引数の語はその頭を指し、繋いだ写しは後ろの番地が先の写しを指す。
    #[test]
    fn copies_never_overlap_on_the_flat_stack(esp in 0x1000_u32..0x7FFF_0000, args in prop::collection::vec(arg(), 0..8)) {
        let flat = Flat::new(esp, args.clone()).unwrap();
        let mut ceiling = esp;
        for write in &flat.writes {
            let (at, end) = range(write);
            prop_assert!(end <= ceiling);
            prop_assert_eq!(at % 8, 0);
            ceiling = at;
        }
        prop_assert_eq!(flat.top, ceiling);
        prop_assert_eq!(flat.words.len(), args.len());
        let mut scratch = flat.scratch.iter();
        for (word, arg) in flat.words.iter().zip(&args) {
            match arg {
                Arg::Value(value) => prop_assert_eq!(word, value),
                Arg::Bytes(bytes) => {
                    prop_assert_eq!(scratch.next().unwrap().get(), *word);
                    prop_assert_eq!(written(&flat.writes, *word, bytes.len()), &bytes[..]);
                }
                Arg::Linked { bytes, then } => {
                    prop_assert_eq!(scratch.next().unwrap().get(), *word);
                    let all = written(&flat.writes, *word, bytes.len().checked_add(4).unwrap());
                    let (body, link) = all.split_at(bytes.len());
                    prop_assert_eq!(body, &bytes[..]);
                    let link = u32::from_le_bytes(*link.first_chunk().unwrap());
                    prop_assert_eq!(written(&flat.writes, link, then.len()), &then[..]);
                }
            }
        }
        prop_assert!(scratch.next().is_none());
        // 底を割るスタックは断る。
        prop_assert_eq!(Flat::new(7, vec![Arg::Bytes(vec![0; 8])]), None);
    }

    /// 書いた順に積んだ引数は、書いた順に戻る。
    #[test]
    fn arguments_come_back_in_order(ret: u32, sp in 0_u32..0x8000, args in prop::collection::vec((any::<u32>(), any::<bool>()), 0..8)) {
        let widths: Vec<usize> = args.iter().map(|(_, long)| if *long { 4 } else { 2 }).collect();
        let expected: Vec<u32> = args.iter().map(|(value, long)| if *long { *value } else { far::low_word(*value) }).collect();
        // 後に積んだものほど低い番地で、最後に戻り先を積む。
        let mut frame = ret.to_le_bytes().to_vec();
        for (value, width) in expected.iter().zip(&widths).rev() {
            frame.extend(value.to_le_bytes().iter().take(*width));
        }
        prop_assert_eq!(Called::room(&widths), frame.len());
        let called = Called::read(sp, &frame, &widths).unwrap();
        prop_assert_eq!(called.ret.to_u32(), ret);
        prop_assert_eq!(called.args, expected);
        prop_assert_eq!(called.sp, sp.checked_add(u32::try_from(frame.len()).unwrap()).unwrap());
        frame.pop();
        prop_assert_eq!(Called::read(sp, &frame, &widths), None);
    }

    /// 手続きが far の約束で読む引数は渡したもので、最後の引数の写しの欄は先に置いた写しを指す。
    #[test]
    fn a_procedure_reads_its_arguments_and_copies(sp in 0x1000_u32..0xFFFF, selector: u16, back: u32, hwnd: u16, message: u16, word: u16, value: u32, named in prop::collection::vec(any::<u8>(), 1..20), body in prop::collection::vec(any::<u8>(), 4..20), copied: bool) {
        let base = 0x20_0000;
        let copies = if copied { vec![Copy16 { bytes: named.clone(), links: Vec::new() }, Copy16 { bytes: body.clone(), links: vec![Link { at: 0, to: 0 }] }] } else { Vec::new() };
        let last = if copied { Last::Copy } else { Last::Value(value) };
        let sent = Message16 { hwnd, message, word, last };
        let entered = Entered::new(Stack16 { selector, base, sp }, copies, &sent, FarPointer::from_u32(back)).unwrap();
        let mut ceiling = base.checked_add(sp).unwrap();
        for write in &entered.writes {
            let (at, end) = range(write);
            prop_assert!(end <= ceiling);
            ceiling = at;
        }
        prop_assert_eq!(ceiling, base.checked_add(entered.sp).unwrap());
        // 手続きは引数を、書いた順 (hwnd, message, wParam, lParam) に積んだものとして読む。
        let called = Called::read(entered.sp, &entered.writes.last().unwrap().bytes, &[2, 2, 2, 4]).unwrap();
        prop_assert_eq!(called.ret.to_u32(), back);
        prop_assert_eq!(&called.args[..3], &[u32::from(hwnd), u32::from(message), u32::from(word)][..]);
        let linear = |pointer: u32| {
            let pointer = FarPointer::from_u32(pointer);
            assert_eq!(pointer.selector, selector);
            base.checked_add(u32::from(pointer.offset)).unwrap()
        };
        if copied {
            prop_assert_eq!(entered.scratch.len(), 2);
            let place = linear(called.args[3]);
            prop_assert_eq!(place, entered.scratch[1].get());
            let copy = written(&entered.writes, place, body.len());
            prop_assert_eq!(&copy[4..], &body[4..]);
            let link = linear(u32::from_le_bytes(*copy.first_chunk().unwrap()));
            prop_assert_eq!(link, entered.scratch[0].get());
            prop_assert_eq!(written(&entered.writes, link, named.len()), &named[..]);
            prop_assert!(entered.scratch.iter().all(|at| at.get() % 2 == 0));
        } else {
            prop_assert_eq!(called.args[3], value);
        }
        // 後の写しか、中身の外を指す欄と、無い写しは断る。
        let refuses = |copies: Vec<Copy16>, last| Entered::new(Stack16 { selector, base, sp }, copies, &Message16 { hwnd, message, word, last }, FarPointer::from_u32(back)).is_none();
        let forward = refuses(vec![Copy16 { bytes: body.clone(), links: vec![Link { at: 0, to: 0 }] }], Last::Copy);
        let outside = refuses(vec![Copy16 { bytes: named, links: Vec::new() }, Copy16 { links: vec![Link { at: body.len(), to: 0 }], bytes: body }], Last::Copy);
        let missing = refuses(Vec::new(), Last::Copy);
        prop_assert!(forward && outside && missing);
    }
}
