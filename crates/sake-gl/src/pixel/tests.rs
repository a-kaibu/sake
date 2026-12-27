//! 決まった入力と性質で確かめる。

use super::{Alignment, Store, StoreValue, Transfer, TransferValue, Amount};
use crate::error::GlError;

#[test]
fn stores_are_checked() {
    let mut store = Store::START;
    for which in [StoreValue::RowLength, StoreValue::SkipRows, StoreValue::SkipPixels, StoreValue::Alignment] {
        assert_eq!(store.set(which, Amount::integer(-1)), Err(GlError::InvalidValue));
    }
    assert_eq!((store.set(StoreValue::Alignment, Amount::integer(3)), store), (Err(GlError::InvalidValue), Store::START));
    for (which, value) in [(StoreValue::SwapBytes, -1), (StoreValue::LsbFirst, 5), (StoreValue::RowLength, 7), (StoreValue::SkipRows, 8), (StoreValue::SkipPixels, 9), (StoreValue::Alignment, 1)] {
        store.set(which, Amount::integer(value)).unwrap();
    }
    assert_eq!(store, Store { swap: true, lsb_first: true, row_length: 7, skip_rows: 8, skip_pixels: 9, alignment: Alignment::One });
    assert_eq!([1, 2, 4, 8].map(|bytes| Alignment::new(bytes).unwrap().bytes()), [1, 2, 4, 8]);
    // 2.5 は 3、-0.5 と 0.25 は 0 (other-calls-3)。
    assert_eq!([2.5, -0.5, 0.25, 1e20].map(|value| Amount::single(value).size), [3, -1, 0, i32::MIN]);
    assert_eq!([2.5, -0.5, 0.25, 1.0].map(|value| Amount::single(value).truth), [true, false, false, true]);
}

#[test]
fn bits_run_from_the_chosen_end() {
    assert_eq!([0, 1, 7, 8].map(|at| Store::START.bit(at)), [0x80, 0x40, 1, 0x80]);
    assert_eq!([0, 9].map(|at| Store { lsb_first: true, ..Store::START }.bit(at)), [1, 2]);
}

#[test]
fn transfers_change_one_value() {
    let mut states = TransferValue::ALL.iter().map(|which| {
        let mut transfer = Transfer::START;
        transfer.set(*which, 3.5);
        transfer
    }).collect::<Vec<_>>();
    assert_eq!((states[2].index_shift, states[3].index_offset), (4, 4));
    states.push(Transfer::START);
    // どの値も、違う一つの欄だけを変える。
    assert!(states.iter().enumerate().all(|(at, state)| states[..at].iter().all(|other| other != state)));
}
