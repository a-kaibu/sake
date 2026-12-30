//! 材料の変わらないオブジェクトは作り直さず、取り込んだファイルが変われば作り直す ([`sake_guestbuild::compile`])。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sake_guestbuild::compile;
use sake_harness::Scratch;

/// `one.c` のオブジェクトの、作った時刻と中身。
fn made(source: &Path, out: &Path) -> Result<(SystemTime, Vec<u8>), String> {
    let object = compile(sake_guestbuild::Machine::X86, source, out, "one", sake_guestbuild::Language::C, &[])?;
    let time = object.metadata().and_then(|about| about.modified()).map_err(|error| error.to_string())?;
    Ok((time, fs::read(object).map_err(|error| error.to_string())?))
}

/// 空の、ゲストのソースのフォルダとオブジェクトのフォルダ。
fn folders(scratch: &Scratch) -> std::io::Result<(PathBuf, PathBuf)> {
    let (source, out) = (scratch.join("guest"), scratch.join("out"));
    for dir in [&source, &out] {
        fs::create_dir(dir)?;
    }
    Ok((source, out))
}

#[test]
fn an_object_is_made_again_only_when_a_file_it_takes_in_changes() {
    let scratch = Scratch::new("kept objects").unwrap();
    let (source, out) = folders(&scratch).unwrap();
    // 取り込むものはヘッダに限らない (guest/crt は .c を取り込む)。
    fs::write(source.join("one.c"), "#include \"part.c\"\nint one(void) { return PART; }\n").unwrap();
    fs::write(source.join("part.c"), "#define PART 1\n").unwrap();
    fs::write(source.join("other.h"), "#define OTHER 1\n").unwrap();
    let first = made(&source, &out).unwrap();
    // COFF のヘッダの時刻の欄。時刻が入ると、秒をまたいで作り直した同じ材料のオブジェクトの中身が変わる。
    assert_eq!(first.1.get(4..8), Some([0u8; 4].as_slice()), "オブジェクトに作った時刻がある");
    fs::write(source.join("other.h"), "#define OTHER 2\n").unwrap();
    assert_eq!(made(&source, &out).unwrap(), first, "材料でないファイルの変更で作り直した");

    fs::write(source.join("part.c"), "#define PART 2\n").unwrap();
    let second = made(&source, &out).unwrap();
    assert_ne!(second.1, first.1, "取り込んだファイルの変更で作り直さない");

    // 取り込まなくなったファイルは消せる。
    fs::write(source.join("one.c"), "int one(void) { return 2; }\n").unwrap();
    fs::remove_file(source.join("part.c")).unwrap();
    assert_eq!(made(&source, &out).unwrap().1, second.1);

    // 途中で止まった (オブジェクトだけが残った) ビルドの続きは、作り直す。
    let object = out.join("one.obj");
    fs::write(&object, "途中").unwrap();
    fs::remove_file(out.join("one.obj.made-by")).unwrap();
    assert_eq!(made(&source, &out).unwrap().1, second.1);
}

#[test]
fn a_function_is_never_cast_to_a_type_that_does_not_fit() {
    let scratch = Scratch::new("cast functions").unwrap();
    let (source, out) = folders(&scratch).unwrap();
    let program = |cast: &str| format!("int __stdcall kind(char c);\ntypedef int(__stdcall *Same)(char);\ntypedef int(__stdcall *Other)(unsigned);\nvoid *one(void) {{ return (void *)({cast})kind; }}\n");
    fs::write(source.join("one.c"), program("Same")).unwrap();
    made(&source, &out).unwrap();
    fs::write(source.join("one.c"), program("Other")).unwrap();
    assert!(made(&source, &out).is_err(), "引数の型の違う関数の型への変換が通った");
}

/// `dialog400.rc` が `dialog.rc` を取り込み、そこからビットマップを読むのと同じ二段の取り込み。
#[test]
fn a_shared_resource_is_rebuilt_when_only_its_bytes_change() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("kept resources")?;
    let (source, out) = folders(&scratch)?;
    fs::create_dir(source.join("images"))?;
    fs::write(source.join("one.rc"), "#include \"other.rc\"\n")?;
    fs::write(source.join("other.rc"), "1 RCDATA \"images/data.bin\"\n")?;
    let asset = source.join("images/data.bin");
    let read = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let res = sake_guestbuild::resources(&source, &out, "one")?.ok_or("one.res が無い")?;
        Ok(fs::read(res)?)
    };
    fs::write(&asset, b"first")?;
    let first = read()?;
    fs::write(&asset, b"other")?;
    let next = read()?;
    assert_ne!(next, first);
    assert!(next.windows(5).any(|bytes| bytes == b"other"));
    Ok(())
}
