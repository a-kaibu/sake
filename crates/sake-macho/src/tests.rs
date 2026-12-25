//! `LC_MAIN` の実行ファイル: 入口はファイルの先頭からの距離で、動的リンカが要る。

use crate::linking::tests::command;
use crate::{Fault, Main, Refusal, load};

const BASE: u64 = 0x1_0000_0000;

/// 権限のあるセグメント。
fn mapped(address: u64, size: u64, bytes: u64, rights: u32) -> Vec<u8> {
    let mut body = vec![0; 16];
    for value in [address, size, 0, bytes] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    for value in [rights, rights, 0, 0] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    command(0x19, &body)
}

fn linker() -> Vec<u8> {
    let mut body = 12_u32.to_le_bytes().to_vec();
    body.extend_from_slice(b"/usr/lib/dyld\0\0\0");
    command(0xE, &body)
}

fn main_command(offset: u64, stack: u64) -> Vec<u8> {
    command(0x8000_0028, &[offset.to_le_bytes(), stack.to_le_bytes()].concat())
}

/// page zero と一ページの `__TEXT` の後に `rest` を持つ PIE。
fn file(rest: &[Vec<u8>]) -> Vec<u8> {
    let mut commands = [mapped(0, BASE, 0, 0), mapped(BASE, 0x1000, 0x1000, 5)].concat();
    commands.extend(rest.concat());
    let count = u32::try_from(rest.len()).unwrap().saturating_add(2);
    let mut out: Vec<u8> = [0xFEED_FACF, 0x0100_0007, 3, 2, count, u32::try_from(commands.len()).unwrap(), 0x20_0004, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    out.extend(commands);
    out.resize(0x1000, 0);
    out
}

#[test]
fn a_main_entry_is_counted_from_the_header() {
    for (offset, stack, slide) in [(0x530, 0, 0), (0x800, 0x80_0000, 0x5000), (0, 1, 0x1000)] {
        let file = file(&[linker(), main_command(offset, stack)]);
        let image = load(&file, slide).unwrap();
        assert_eq!(image.entry, BASE.saturating_add(slide).saturating_add(offset));
        assert_eq!(image.main, Some(Main { stack_size: stack }));
        assert_eq!((image.stack, image.linker), (None, true));
    }
}

#[test]
fn a_main_entry_needs_the_linker_and_no_other_start() {
    let thread = {
        let mut body = [4_u32.to_le_bytes(), 42_u32.to_le_bytes()].concat();
        body.resize(176, 0);
        command(5, &body)
    };
    for (rest, fault) in [
        (vec![main_command(0, 0)], Fault::Linker),
        (vec![linker(), main_command(0, 0), main_command(0, 0)], Fault::Start),
        (vec![linker(), main_command(0, 0), thread.clone()], Fault::Start),
        (vec![linker(), thread, main_command(0, 0)], Fault::Start),
        (vec![linker(), command(0x8000_0028, &[0; 15])], Fault::Commands),
    ] {
        assert_eq!(load(&file(&rest), 0), Err(Refusal::Killed(fault)));
    }
}
