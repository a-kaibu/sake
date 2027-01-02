//! 記憶域の木が一つのプロセスの上での性質。Windows との照合は guest/shellrun.c・guest/shellmask.c・guest/runas.c の縦断試験。

use proptest::prelude::*;
use sake_kernel32_core::launch::Answer as Reporting;
use sake_winapi::args::{Ansi, Handle, Number, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::ShellExecuteAt;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;

use super::{Caller, Launch, ShellExecute, ShellExecuteEx};
use crate::cases::Shell32Case;
use crate::shell::testing::{Alone, OUT, TEXT};

/// SEE_MASK_FLAG_NO_UI。
const QUIET: u32 = 0x400;
/// 引数を置く番地。ディレクトリと動詞はその後ろ。
const PARAMETERS: u32 = TEXT + 0x200;
const DIRECTORY: u32 = TEXT + 0x400;
const VERB: u32 = TEXT + 0x600;

/// 一回の呼び出し。
struct Call<'a> {
    file: &'a str,
    directory: &'a str,
    verb: &'a str,
}

fn put(shell: &mut Alone, wide: bool, asked: &Call<'_>) {
    for (at, text) in [(TEXT, asked.file), (PARAMETERS, "-a \"b c\""), (DIRECTORY, asked.directory), (VERB, asked.verb)] {
        if wide {
            shell.put_wide(at, text);
        } else {
            shell.put(at, format!("{text}\0").as_bytes());
        }
    }
}

/// `ShellExecute` を呼ぶ。
fn plain(shell: &mut Alone, wide: bool, asked: &Call<'_>) -> Result<Step<Launch, Caller>, Halt> {
    put(shell, wide, asked);
    let args = (Handle(0), Va::new(VERB), Va::new(TEXT), Va::new(PARAMETERS), Va::new(DIRECTORY), Number(0xABCD_0005));
    if wide { ShellExecute::<Wide>::start(shell, args) } else { ShellExecute::<Ansi>::start(shell, args) }
}

/// `ShellExecuteEx` を、大きさ `size` の構造体で呼ぶ。
fn extended(shell: &mut Alone, asked: &Call<'_>, size: u32, mask: u32) -> Result<Step<Launch, Caller>, Halt> {
    put(shell, true, asked);
    let words = [size, mask, 0, VERB, TEXT, PARAMETERS, DIRECTORY, 5, u32::MAX, 0, 0, 0, 0, 0, u32::MAX];
    let mut block = Vec::new();
    for word in words {
        block.extend_from_slice(&word.to_le_bytes());
    }
    let info = ShellExecuteAt::narrow(shell.put(OUT, &block));
    ShellExecuteEx::<Wide>::start(shell, (info,))
}

/// 構造体の hInstApp と hProcess。
fn written(shell: &mut Alone) -> [u32; 2] {
    [OUT + 32, OUT + 56].map(|at| shell.number(at))
}

fn asked(step: Result<Step<Launch, Caller>, Halt>) -> Result<Launch, TestCaseError> {
    match step? {
        Step::Ask(launch, _) => Ok(launch),
        Step::Done(answer) => Err(TestCaseError::fail(format!("起こさない {answer:?}"))),
    }
}

proptest! {
    #[test]
    fn a_program_is_launched_from_the_first_place(here in any::<bool>(), wide in any::<bool>(), suffixed in any::<bool>()) {
        let mut shell = Alone::new(Word::Narrow);
        shell.tree.place(&path(&["work", "keep"]));
        shell.tree.place(&path(&["Windows", "SYSTEM32", "tool.exe"]));
        if here {
            shell.tree.place(&path(&["work", "tool.exe"]));
        }
        let call = Call { file: if suffixed { "tool.exe" } else { "\"tool\"" }, directory: "C:\\work", verb: "Open" };
        let launch = asked(plain(&mut shell, wide, &call))?;
        let (place, name) = if here { (path(&["work", "tool.exe"]), "C:\\work\\tool.exe") } else { (path(&["Windows", "SYSTEM32", "tool.exe"]), "C:\\Windows\\SYSTEM32\\tool.exe") };
        prop_assert_eq!(launch, Launch {
            path: place,
            command: format!("\"{name}\" -a \"b c\"").encode_utf16().collect(),
            answer: if wide { Reporting::InstanceWide } else { Reporting::Instance },
            elevated: false,
            directory: path(&["work"]),
            show: 5,
        });
    }

    #[test]
    fn a_missing_file_is_reported_by_each_caller(unregistered in any::<bool>(), vanished in any::<bool>()) {
        let mut shell = Alone::new(Word::Narrow);
        let present = unregistered || vanished;
        if present {
            shell.tree.place(&path(&["tool.exe"]));
        }
        let call = Call { file: "C:\\tool.exe", directory: "", verb: if unregistered { "nothing" } else { "" } };
        let (code, error) = if unregistered { (31, WinError::NO_ASSOCIATION) } else { (2, WinError::FILE_NOT_FOUND) };
        let answer = match plain(&mut shell, true, &call)? {
            Step::Done(answer) => answer,
            Step::Ask(_, caller) => match ShellExecute::<Wide>::resume(&mut shell, caller, ())? {
                Step::Done(answer) => answer,
                Step::Ask(..) => return Err(TestCaseError::fail("二度起こす")),
            },
        };
        prop_assert_eq!(answer, Answer::fail(error, code));
        let answer = match extended(&mut shell, &call, 60, QUIET)? {
            Step::Done(answer) => answer,
            Step::Ask(_, caller) => match ShellExecuteEx::<Wide>::resume(&mut shell, caller, ())? {
                Step::Done(answer) => answer,
                Step::Ask(..) => return Err(TestCaseError::fail("二度起こす")),
            },
        };
        prop_assert_eq!(answer, Answer::fail(error, 0));
        prop_assert_eq!(written(&mut shell), [code, 0]);
    }

    #[test]
    fn a_structure_of_another_size_is_denied(size in any::<u32>().prop_filter("構造体の大きさ", |size| *size != 60)) {
        let mut shell = Alone::new(Word::Narrow);
        let call = Call { file: "C:\\tool.exe", directory: "", verb: "" };
        prop_assert!(matches!(extended(&mut shell, &call, size, QUIET)?, Step::Done(answer) if answer == Answer::fail(WinError::ACCESS_DENIED, 0)));
        prop_assert_eq!(written(&mut shell), [5, u32::MAX]);
    }

    #[test]
    fn only_the_extended_call_raises(mask in prop_oneof![Just(QUIET), Just(QUIET | 0x40)]) {
        let mut shell = Alone::new(Word::Narrow);
        shell.tree.place(&path(&["tool.exe"]));
        let call = Call { file: "C:\\tool.exe", directory: "", verb: "runas" };
        prop_assert!(asked(extended(&mut shell, &call, 60, mask))?.elevated);
        prop_assert!(matches!(plain(&mut shell, true, &call), Err(Halt::Refused(case)) if case == Shell32Case::UnmeasuredVerb.into()));
    }

    #[test]
    fn what_windows_opens_with_a_window_stops(kind in 0_usize..3) {
        let mut shell = Alone::new(Word::Narrow);
        shell.tree.place(&path(&["d", "note.txt"]));
        shell.tree.place(&path(&["d", "bare"]));
        let file = ["C:\\d\\note.txt", "C:\\d\\bare", "http://example.invalid/"][kind];
        let call = Call { file, directory: "", verb: "" };
        prop_assert!(matches!(plain(&mut shell, true, &call), Err(Halt::Refused(case)) if case == Shell32Case::UnmeasuredFile.into()));
        let missing = Call { file: "C:\\none.exe", directory: "", verb: "" };
        prop_assert!(matches!(extended(&mut shell, &missing, 60, 0), Err(Halt::Refused(case)) if case == Shell32Case::UnmeasuredExecuteDialog.into()));
    }
}
