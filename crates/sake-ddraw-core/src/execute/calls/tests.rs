use proptest::prelude::*;

use super::*;
use crate::borrow::bench::{DATA, OUT, THIS, memory, poke, run, table, word};

proptest! {
    #[test]
    fn ddraw_execute_buffers_lock_once_and_keep_data(size in 1u32..10_000, data in any::<[u32; 12]>()) {
        let mut held = table(Kind::ExecuteBuffer(Box::new(ExecuteBuffer { memory: 0x5000, size, locked: false, data: [0; 12] })));
        let mut memory = memory();
        poke(&mut memory, DATA, &DESC_SIZE.to_le_bytes());
        prop_assert_eq!(run(&mut held, &mut memory, |s| unlock_execute_buffer(s, (THIS,))).unwrap().value, D3DERR_EXECUTE_NOT_LOCKED);
        prop_assert_eq!(run(&mut held, &mut memory, |s| lock_execute_buffer(s, (THIS, DATA))).unwrap().value, DD_OK);
        prop_assert_eq!(word(&mut memory, sake_winapi::guest::Va::new(0x20c)), size);
        prop_assert_eq!(run(&mut held, &mut memory, |s| lock_execute_buffer(s, (THIS, DATA))).unwrap().value, D3DERR_EXECUTE_LOCKED);
        prop_assert_eq!(run(&mut held, &mut memory, |s| unlock_execute_buffer(s, (THIS,))).unwrap().value, DD_OK);
        let mut given = data;
        given[0] = DATA_SIZE;
        let bytes: Vec<u8> = given.iter().flat_map(|word| word.to_le_bytes()).collect();
        poke(&mut memory, DATA, &bytes);
        prop_assert_eq!(run(&mut held, &mut memory, |s| set_execute_data(s, (THIS, DATA))).unwrap().value, DD_OK);
        poke(&mut memory, OUT, &DATA_SIZE.to_le_bytes());
        prop_assert_eq!(run(&mut held, &mut memory, |s| get_execute_data(s, (THIS, OUT))).unwrap().value, DD_OK);
        prop_assert_eq!(word(&mut memory, sake_winapi::guest::Va::new(0x42c)), given[11]);
        prop_assert!(held.execute_buffer(0).is_err());
        prop_assert!(held.execute_buffer_mut(THIS.0).is_ok());
    }
}
