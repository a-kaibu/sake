//! 束の nib の読み込み。nib は本物の macOS の `ibtool` が建てたものの記録 (kikizake の `mac/objc/golden/appkit-nib.nib.txt`)
//! から組み直す。

use sake_host_fake::{Behavior, FakeHost};
use sake_mac::Remembering;
use sake_mac::end::End;
use sake_mac::input::Whole;
use sake_mac::run::{Options, run};
use sake_mac::stack::Contents;
use sake_files::{Access, Create, LastLink, Open, Status};
use sake_nib::{Reference, Value};

use super::screen::build;

#[path = "../../../sake-nib/src/tests/writing.rs"]
mod writing;

#[path = "../../../sake-nib/src/tests/record.rs"]
mod record;

/// `name` を、束に記録の nib を置いて動かした終わり方と出力。
fn loaded(name: &str) -> (End, String) {
    let mut host = FakeHost::new(Behavior::default());
    let mut files = crate::common::files();
    for directory in ["/private", "/private/tmp"] {
        files.make_directory(sake_files::Path::here(directory.as_bytes()), 0o777).unwrap();
    }
    let how = Open { access: Access::ReadWrite, status: Status::NONE, create: Create::New(0o644), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
    let fd = files.open(sake_files::Path::here(b"/private/tmp/appkit-nib.nib"), how).unwrap();
    files.write(fd, &record::recorded().bytes()).unwrap();
    files.close(fd).unwrap();
    let contents = Contents { path: b"/private/tmp/a", arguments: &[b"a"], environment: &[] };
    let outcome = run(&mut host, &mut Whole(b""), &mut Remembering::default(), &mut files, &build(name, false), contents, Options { step_limit: 40_000_000, ..Options::default() });
    (outcome.end, String::from_utf8_lossy(host.stdout()).into_owned())
}

/// 記録の読み込みの行。`setField:` の行は `setter` のときだけ。
fn expected(setter: bool) -> String {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-nib.stdout");
    let recorded = std::fs::read_to_string(golden).unwrap();
    let mut lines = Vec::new();
    for line in recorded.lines().take(3) {
        if setter || !line.starts_with("setField:") {
            lines.push(line.to_owned());
        }
    }
    let rest = [
        "made 1 objects 3",
        "title \"Form\" visible 1",
        "field \"hello\"",
        "subviews 4",
        "button title \"OK\" state 0",
        "check title \"Check\" state 1",
        "press: from NSButton",
        "main menu set 1",
        "menu \"Main Menu\"",
        "item \"File\" key \"\" mask 1048576",
        "  menu \"File\"",
        "  item \"Open\" key \"o\" mask 1048576",
        "missing 0",
    ];
    lines.extend(rest.map(str::to_owned));
    lines.join("\n") + "\n"
}

#[test]
fn a_bundle_nib_is_loaded_as_on_macos() {
    assert_eq!(loaded("nib"), (End::Exited(0), expected(true)));
}

#[test]
fn an_outlet_with_no_setter_goes_into_the_instance_variable() {
    assert_eq!(loaded("nibivar"), (End::Exited(0), expected(false)));
}
