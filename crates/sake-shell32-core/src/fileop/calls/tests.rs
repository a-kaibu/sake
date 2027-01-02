//! 記憶域の木が一つのプロセスの上での性質。Windows との照合は guest/shfileop.c・guest/shfileop2.c の縦断試験。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::portable::FileOpAt;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;
use sake_winfiles::volume::Kind;

use super::change::Spare;
use super::{sh_file_operation_a, sh_file_operation_w, sh_free_name_mappings};
use crate::cases::Shell32Case;
use crate::shell::testing::{Alone, OUT, TEXT};

const MOVE: u32 = 1;
const COPY: u32 = 2;
const DELETE: u32 = 3;
const RENAME: u32 = 4;
/// FOF_NOCONFIRMATION・FOF_NOCONFIRMMKDIR・FOF_NOERRORUI。
const SILENT: u32 = 0x610;
/// FOF_RENAMEONCOLLISION・FOF_WANTMAPPINGHANDLE。
const AVOID: u32 = 0x28;
/// 行き先の並びを置く番地。
const TARGETS: u32 = TEXT + 0x800;
/// 32 ビットの構造体の fAnyOperationsAborted と hNameMappings の番地。
const ABORTED: u32 = OUT + 18;
const MAPPINGS: u32 = OUT + 22;

/// 一回の呼び出し。
struct Call<'a> {
    function: u32,
    from: &'a str,
    to: &'a str,
    flags: u32,
}

/// 構造体と名前の並びを置いて呼ぶ。名前は `|` で区切る。
fn call(shell: &mut Alone, wide: bool, asked: &Call<'_>) -> Result<Answer, Halt> {
    for (at, list) in [(TEXT, asked.from), (TARGETS, asked.to)] {
        let list = format!("{}\0", list.replace('|', "\0"));
        if wide {
            shell.put_wide(at, &list);
        } else {
            shell.put(at, format!("{list}\0").as_bytes());
        }
    }
    let mut block = Vec::new();
    for word in [0, asked.function, TEXT, TARGETS, asked.flags | 0xFFFF_0000, u32::MAX, u32::MAX] {
        block.extend_from_slice(&word.to_le_bytes());
    }
    let operation = (FileOpAt::narrow(shell.put(OUT, &block)),);
    if wide { sh_file_operation_w(shell, operation) } else { sh_file_operation_a(shell, operation) }
}

/// 済んだ操作の答え。
const fn done(code: u32) -> Answer {
    Answer::fail(WinError::SUCCESS, code)
}

fn kind(shell: &Alone, parts: &[&str]) -> Option<Kind> {
    shell.tree.kind(&path(parts).folded())
}

fn shell(files: &[&[&str]]) -> Alone {
    let mut shell = Alone::new(Word::Narrow);
    for file in files {
        shell.tree.place(&path(file));
    }
    shell
}

proptest! {
    #[test]
    fn an_unknown_function_only_clears_the_answers(function in 5_u32.., wide in any::<bool>()) {
        let mut shell = shell(&[&["a"]]);
        prop_assert_eq!(call(&mut shell, wide, &Call { function, from: "C:\\a", to: "", flags: SILENT })?, Answer::new(0x57));
        prop_assert_eq!([shell.number(ABORTED), shell.number(MAPPINGS)], [0, 0]);
        prop_assert_eq!(kind(&shell, &["a"]), Some(Kind::File));
    }

    #[test]
    fn a_tree_is_deleted_whole_and_alone(depth in 1_usize..4, wide in any::<bool>()) {
        let mut names = vec!["d"; depth];
        names.push("f");
        let mut shell = shell(&[&names, &["kept", "f"]]);
        prop_assert_eq!(call(&mut shell, wide, &Call { function: DELETE, from: "C:\\d", to: "", flags: SILENT })?, done(0));
        prop_assert_eq!(kind(&shell, &["d"]), None);
        prop_assert_eq!(kind(&shell, &["kept", "f"]), Some(Kind::File));
        prop_assert_eq!(call(&mut shell, wide, &Call { function: DELETE, from: "C:\\kept|C:\\d", to: "", flags: SILENT })?, done(2));
        prop_assert_eq!(kind(&shell, &["kept"]), Some(Kind::Directory));
    }

    #[test]
    fn a_tree_goes_into_the_directory(moved in any::<bool>(), there in any::<bool>(), wide in any::<bool>()) {
        let mut shell = shell(&[&["s", "d", "f"], &["s", "g"]]);
        if there {
            shell.tree.place(&path(&["t", "s", "old"]));
        } else {
            shell.tree.place(&path(&["t", "other"]));
        }
        let function = if moved { MOVE } else { COPY };
        prop_assert_eq!(call(&mut shell, wide, &Call { function, from: "C:\\s", to: "C:\\t", flags: SILENT })?, done(0));
        prop_assert_eq!(kind(&shell, &["t", "s", "d", "f"]), Some(Kind::File));
        prop_assert_eq!(kind(&shell, &["t", "s", "g"]), Some(Kind::File));
        prop_assert_eq!(kind(&shell, &["t", "s", "old"]).is_some(), there);
        prop_assert_eq!(kind(&shell, &["s"]).is_none(), moved);
    }

    #[test]
    fn a_tree_never_goes_into_itself(moved in any::<bool>(), avoided in any::<bool>()) {
        let mut shell = shell(&[&["s", "f"]]);
        let flags = if avoided { SILENT | AVOID } else { SILENT };
        let function = if moved { MOVE } else { COPY };
        let code = match (moved, avoided) {
            (_, false) => 0x76,
            (true, true) => 0x85,
            (false, true) => 0,
        };
        prop_assert_eq!(call(&mut shell, true, &Call { function, from: "C:\\s", to: "C:\\s\\in", flags })?, done(code));
        prop_assert_eq!(kind(&shell, &["s", "in", "f"]).is_some(), code == 0);
        prop_assert_eq!(kind(&shell, &["s", "f"]), Some(Kind::File));
    }

    #[test]
    fn avoided_names_are_answered_in_a_table(taken in 1_u32..5, renames in any::<bool>()) {
        let mut shell = shell(&[&["s", "a.txt"], &["s", "b.txt"]]);
        let (spare, asked) = if renames {
            (Spare::Numbered, Call { function: RENAME, from: "C:\\s\\a.txt", to: "C:\\s\\b.txt", flags: SILENT | AVOID })
        } else {
            (Spare::Copy { again: false }, Call { function: COPY, from: "C:\\s\\a.txt", to: "C:\\s\\b.txt", flags: SILENT | AVOID })
        };
        let named = |attempt| path(&["s"]).child(sake_text::Wtf8::from_units(&spare.name(&"b.txt".encode_utf16().collect::<Vec<u16>>(), attempt)));
        for attempt in 1..taken {
            shell.tree.place(&named(attempt));
        }
        prop_assert_eq!(call(&mut shell, true, &asked)?, done(0));
        let made: HostPath = named(taken);
        prop_assert_eq!(shell.tree.kind(&made.folded()), Some(Kind::File));
        prop_assert_eq!(kind(&shell, &["s", "a.txt"]).is_none(), renames);
        let table = shell.number(MAPPINGS);
        let entries = shell.number(table.wrapping_add(4));
        prop_assert_eq!(shell.number(table), 1);
        let (old, new) = (shell.number(entries), shell.number(entries.wrapping_add(4)));
        prop_assert_eq!(shell.wide(old), "C:\\s\\b.txt");
        prop_assert!(shell.wide(new).starts_with("C:\\s\\b"));
        prop_assert_eq!(sh_free_name_mappings(&mut shell, (Handle(table),))?, Answer::new(0));
        prop_assert_eq!(shell.held(), 0);
        prop_assert!(sh_free_name_mappings(&mut shell, (Handle(table),)).is_err());
    }

    #[test]
    fn a_question_without_an_answer_stops(function in prop_oneof![Just(MOVE), Just(COPY), Just(DELETE), Just(RENAME)], avoid in any::<bool>()) {
        let mut shell = shell(&[&["s", "a"], &["s", "b"]]);
        let flags = if avoid && function != DELETE { AVOID } else { 0 };
        let answer = call(&mut shell, true, &Call { function, from: "C:\\s\\a", to: "C:\\s\\b", flags });
        if flags == 0 {
            prop_assert_eq!(answer, Err(Halt::Refused(Shell32Case::FileOperationDialog.into())));
            prop_assert_eq!(kind(&shell, &["s", "a"]), Some(Kind::File));
        } else {
            prop_assert_eq!(answer?, done(0));
        }
        prop_assert_eq!(kind(&shell, &["s", "b"]), Some(Kind::File));
    }

    #[test]
    fn names_that_cannot_be_used_are_refused_in_order(both in any::<bool>()) {
        let mut shell = shell(&[&["s", "a"], &["s", "b"]]);
        let from = if both { "C:\\s\\a|C:\\s\\b" } else { "C:\\s\\a" };
        for (function, to, code) in [
            (COPY, "C:\\t\\*", 0x7B),
            (COPY, "C:\\*\\x", 0x7B),
            (RENAME, "C:\\s\\*", 0x7B),
            (RENAME, "C:\\t\\c", if both { 0x72 } else { 0x73 }),
            (COPY, "C:\\new\\", 0x10B),
        ] {
            prop_assert_eq!(call(&mut shell, true, &Call { function, from, to, flags: SILENT })?, done(code), "{}", to);
        }
        prop_assert_eq!([kind(&shell, &["s", "a"]), kind(&shell, &["s", "b"])], [Some(Kind::File); 2]);
    }
}
