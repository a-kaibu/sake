//! 標準のハンドルの順番 (`std_slot`) と、ReadFile・WriteFile の読み書きする先 (`channel`) の分け方。Windows 実機との照合は guest/pipe.c と
//! guest/headless.c の縦断試験。

use super::{Channel, FileKey, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, channel, std_slot};
use crate::host::Stream;
use crate::win::cases::Kernel32Case;
use crate::win::handles::{Object, ThreadRef};

/// ファイルは両方の向き、標準出力と標準エラーは書く向きだけが先になる。NUL も両方の向きの先になる。他の DLL のものは断り、残りは先が無い。
#[kani::proof]
#[kani::unwind(4)]
fn transfer_targets() {
    let (value, reading): (u32, bool) = (kani::any(), kani::any());
    let key = FileKey::proof(value);
    assert_eq!(channel(Some(Object::File(key)), reading), Ok(Some(Channel::File(key))));
    for stream in [Stream::Out, Stream::Err] {
        let expected = if reading { Err(Kernel32Case::ReadConsoleOutput) } else { Ok(Some(Channel::Stream(stream))) };
        assert_eq!(channel(Some(Object::ConsoleOutput(stream)), reading), expected);
    }
    assert_eq!(channel(Some(Object::Null), reading), Ok(Some(Channel::Null)));
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(channel(Some(other), reading), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::Thread(ThreadRef { id: value, access: value })), Some(Object::Process(value))] {
        assert_eq!(channel(own, reading), Ok(None));
    }
}

/// どの番号でも、三つの番号だけが並びの中の順番を持ち、違う番号の順番は重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn standard_handles_are_kept_apart() {
    let which: u32 = kani::any();
    let other: u32 = kani::any();
    let known = which == STD_INPUT_HANDLE || which == STD_OUTPUT_HANDLE || which == STD_ERROR_HANDLE;
    match std_slot(which) {
        Some(slot) => assert!(known && slot < 3 && (which == other) == (std_slot(other) == Some(slot))),
        None => assert!(!known),
    }
}
