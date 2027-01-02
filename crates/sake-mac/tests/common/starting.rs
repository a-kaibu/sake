//! 起動の形: `+load` と、`LC_UNIXTHREAD` の動的リンクの実行ファイル。

use sake_mac::end::End;

use crate::runs;
use crate::screen::build;

const LC_MAIN: u32 = 0x8000_0028;
const LC_UNIXTHREAD: u32 = 0x5;
/// `x86_THREAD_STATE64` とその語の数 (32 ビット)。
const THREAD_STATE: [u32; 2] = [4, 42];
/// `__TEXT` を置くずらす前の番地。
const TEXT: u64 = 0x1_0000_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// `LC_MAIN` の実行ファイルを、同じ入口の `LC_UNIXTHREAD` の実行ファイルにする。コマンドの後ろの隙間を使う。
fn as_thread_start(mut file: Vec<u8>) -> Vec<u8> {
    let (count, size) = (word(&file, 16), word(&file, 20) as usize);
    let mut commands = Vec::new();
    let mut entry = None;
    let mut at = 32;
    for _ in 0..count {
        let length = word(&file, at + 4) as usize;
        if word(&file, at) == LC_MAIN {
            entry = Some(u64::from_le_bytes(file[at + 8..at + 16].try_into().unwrap()));
        } else {
            commands.extend_from_slice(&file[at..at + length]);
        }
        at += length;
    }
    let mut registers = [0_u64; 21];
    registers[16] = TEXT + entry.unwrap();
    for value in [LC_UNIXTHREAD, 184, THREAD_STATE[0], THREAD_STATE[1]] {
        commands.extend_from_slice(&value.to_le_bytes());
    }
    for value in registers {
        commands.extend_from_slice(&value.to_le_bytes());
    }
    assert!(file[32 + size..32 + commands.len()].iter().all(|byte| *byte == 0), "コマンドの後ろに隙間が無い");
    file[32..32 + commands.len()].copy_from_slice(&commands);
    file[20..24].copy_from_slice(&u32::try_from(commands.len()).unwrap().to_le_bytes());
    file
}

/// `+load` は上のクラスから呼ばれ、カテゴリはクラスの後 (kikizake の `mac/objc/appkit-load.m` と同じ源)。
#[test]
fn load_methods_run_before_main_in_the_order_of_the_runtime() {
    let (end, out) = runs::execute(&build("appkit-load", false), b"/private/tmp/a", &[b"a"], &[]);
    let golden = include_str!("../../../../guest/mac/golden/appkit-load.stdout");
    assert_eq!((end, String::from_utf8(out).unwrap()), (End::Exited(0), golden.to_owned()));
}

/// `start` から始まる実行ファイルは、引数の数を RSP の先頭から読み、`+load` の後で始まる。
#[test]
fn a_thread_start_program_reads_its_arguments_from_the_stack() {
    let (end, out) = runs::execute(&as_thread_start(build("thread-start", false)), b"/private/tmp/a", &[b"a", b"b"], &[]);
    assert_eq!((end, String::from_utf8(out).unwrap()), (End::Exited(7), "load\nstart 2 b\n".to_owned()));
}
