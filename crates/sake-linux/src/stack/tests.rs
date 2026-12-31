use super::*;
use proptest::prelude::*;

fn started() -> Start {
    Start { first: 0xF7F0_0000, entry: 0x0804_9000, headers: 0x0804_8034, header_count: 3, base: 0xF7F0_0000 }
}

fn contents<'a>(arguments: &'a [&'a CStr], environment: &'a [&'a CStr]) -> Contents<'a> {
    Contents { path: c"/bin/x", arguments, environment, identity: Identity { user: 1, group: 2, process: 3, parent: 4, process_group: 4, session: 4 } }
}

/// `at` の語と、`at` の文字列を読む道具。
fn word(abi: Abi, stack: &Stack, at: u64) -> u64 {
    let from = &stack.bytes[usize::try_from(at.strict_sub(stack.pointer)).unwrap()..];
    abi.decode(&from[..abi.word()])[0]
}

fn text(stack: &Stack, at: u64) -> &CStr {
    CStr::from_bytes_until_nul(&stack.bytes[usize::try_from(at.strict_sub(stack.pointer)).unwrap()..]).unwrap()
}

proptest! {
    #[test]
    fn the_stack_reads_back_what_was_given(arguments in proptest::collection::vec("[a-z]{0,20}", 0..6), environment in proptest::collection::vec("[A-Z]{1,9}=[a-z]{0,9}", 0..6), abi in prop::sample::select(vec![Abi::I386, Abi::Arm64, Abi::X64])) {
        let own = |texts: &[String]| texts.iter().map(|text| std::ffi::CString::new(text.as_str()).unwrap()).collect::<Vec<_>>();
        let (arguments, environment) = (own(&arguments), own(&environment));
        let arguments: Vec<&CStr> = arguments.iter().map(AsRef::as_ref).collect();
        let environment: Vec<&CStr> = environment.iter().map(AsRef::as_ref).collect();
        let stack = initial(abi, started(), contents(&arguments, &environment), 0x1234, [7; 16]).unwrap();
        prop_assert_eq!(stack.pointer % 16, 0);
        prop_assert_eq!(usize::try_from(abi.task_end().strict_sub(stack.pointer)).unwrap(), stack.bytes.len());
        let mut at = stack.pointer;
        let mut next = || { let value = word(abi, &stack, at); at = at.strict_add(if abi == Abi::I386 { 4 } else { 8 }); value };
        prop_assert_eq!(usize::try_from(next()).unwrap(), arguments.len());
        for list in [&arguments, &environment] {
            for wanted in list {
                prop_assert_eq!(text(&stack, next()), *wanted);
            }
            prop_assert_eq!(next(), 0);
        }
        let mut auxiliary = sake_ordered::BTreeMap::new();
        loop {
            let (kind, value) = (next(), next());
            if kind == 0 { break; }
            prop_assert!(auxiliary.insert(kind, value).is_none());
        }
        let value = |kind: u64| auxiliary.get(&kind).copied().unwrap_or_default();
        prop_assert_eq!(text(&stack, value(31)), c"/bin/x");
        prop_assert_eq!(text(&stack, value(15)), abi.platform());
        prop_assert_eq!((value(3), value(5), value(7), value(9), value(11), value(13), value(16)), (0x0804_8034, 3, 0xF7F0_0000, 0x0804_9000, 1, 2, 0x1234));
        prop_assert_eq!(word(abi, &stack, value(25)) & 0xFFFF_FFFF, 0x0707_0707);
        prop_assert_eq!((value(4), auxiliary.get(&51).copied()), match abi { Abi::I386 => (32, None), Abi::Arm64 => (56, Some(4720)), Abi::X64 => (56, Some(1040)) });
    }
}

#[test]
fn too_long_arguments_are_refused() {
    let longest = std::ffi::CString::new(vec![b'a'; STRING_LIMIT - 1]).unwrap();
    let longer = std::ffi::CString::new(vec![b'a'; STRING_LIMIT]).unwrap();
    assert!(Room::holds(contents(&[&longest], &[]), StackLimit::default()));
    assert!(!Room::holds(contents(&[&longer], &[]), StackLimit::default()));
    assert!(Room::holds(contents(&vec![longest.as_c_str(); 15], &[]), StackLimit::default()));
    assert!(!Room::holds(contents(&vec![longest.as_c_str(); 16], &[]), StackLimit::default()));
    // 上限ちょうどまでと、1 バイト多いとき (引数 17 個の番地は 136 バイト、名前は 7 バイト)。
    let exact = |more: usize| {
        let path = contents(&[], &[]).path.to_bytes_with_nul().len();
        let last = std::ffi::CString::new(vec![b'a'; STRING_LIMIT - 17 * 8 - path - 2 + more]).unwrap();
        let mut arguments = vec![longest.as_c_str(); 15];
        arguments.extend([last.as_c_str(), c""]);
        Room::holds(contents(&arguments, &[]), StackLimit::default())
    };
    assert_eq!([exact(0), exact(1)], [true, false]);
}
