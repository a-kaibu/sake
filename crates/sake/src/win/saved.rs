//! 本体の DLL の状態の保存。

use sake_save::{Save, read_with, write};

use super::gdi32::Gdi;
use super::leaf::Shelf;
use super::ole32::Ole32;
use super::user32::User;

/// 書いて読んだ状態は、書き直すと同じバイト列になる。
fn returns<T: Save + Default>() {
    let bytes = write(&T::default());
    let state: T = read_with(&bytes, &[&Shelf::BASE]).unwrap();
    assert_eq!(write(&state), bytes);
}

/// プロセスを始めたときの状態は、そのまま戻る。
#[test]
fn the_first_states_return() {
    returns::<User>();
    returns::<Gdi>();
    returns::<Ole32>();
}
