//! 標準のハンドルの順番 (`std_slot`) と、ReadFile・WriteFile の読み書きする先 (`channel`) の分け方。Windows 実機との照合は guest/pipe.c と
//! guest/headless.c の縦断試験。

use super::Channel;
use super::FileKey;
use super::channel;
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

