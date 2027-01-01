// x64 のゲストとしてビルドするソースのうち、shell32 の関数を呼ぶもの。決まりは x64sources.rs と同じ。
const X64_SHELL_SOURCES: &[&str] = &[
    include_str!("../../../../guest/shellrun.c"),
    include_str!("../../../../guest/shellmask.c"),
    include_str!("../../../../guest/shinfo.c"),
    include_str!("../../../../guest/shexe.c"),
    include_str!("../../../../guest/folderflags.c"),
    include_str!("../../../../guest/dragbad.c"),
    include_str!("../../../../guest/shattr.c"),
    include_str!("../../../../guest/shfileop.c"),
    include_str!("../../../../guest/shfileop2.c"),
    include_str!("../../../../guest/x64shellwide.c"),
    include_str!("../../../../guest/shchange.c"),
    include_str!("../../../../guest/shchange2.c"),
    include_str!("../../../../guest/x64shell.c"),
    include_str!("../../../../guest/dragdrop.c"),
    include_str!("../../../../guest/shellwin.c"),
];
