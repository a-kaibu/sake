//! win32metadata から、関数の引数と構造体の幅の表 crates/sake-win64/src/types/win32.tsv を作る。
//!
//! `win32-types write` は表を書き、`win32-types check` は、置いてある表が型情報の与えるものと同じことと、構造体の並びが mingw-w64 のヘッダと同じこと
//! ([`headers`]) を確かめる。
//!
//! 表の一行:
//! - `fn` DLL 名前 答え 引数 (`,` で区切る)
//! - `struct` 名前 32 ビットの大きさ 64 ビットの大きさ 欄 (`32 ビットの位置:64 ビットの位置:種類` を `,` で区切る。片方の幅にだけある欄があれば `?`)
//!
//! 種類の字句は [`layout::Kind::code`]。引数では、4 バイトまでの整数は `w`、構造体の値は `=名前`、幅で形の変わる値を指す番地は、
//! 読むだけなら `<名前`、書くだけなら `>名前`、両方か分からなければ `*名前`。個数の引数があれば `#番号` を続ける。

mod headers;
mod layout;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use layout::{Kind, Types, Width};
use sake_guestbuild::record::difference;
use sake_guestbuild::tool::{at, made, output, read, write};
use sha2::{Digest as _, Sha256};
use windows_metadata::reader::{File, HasAttributes, Index, Item, MethodDef, MethodParam, ParamDirection};
use windows_metadata::{Type, TypeName, Value};

/// 表に載せる DLL (sake が関数を実装するもの)。
const DLLS: &str = include_str!("dlls.txt");

/// Wdk の型情報から載せる関数。Wdk の関数は sake が実装するものだけを名で挙げる (全てを載せると、sake の使わないドライバー向けの構造体が表に入る)。
const WDK: &str = include_str!("wdk.txt");

/// どの関数の引数にも現れないが、user32 がウィンドウの手続きへ中身を渡すので幅の形が要る構造体 (名前空間と名前)。
const MESSAGES: &str = include_str!("messages.txt");

/// 型情報を入れて配る crate windows-bindgen (MIT) の版と、書庫の SHA-256。
const VERSION: &str = "0.66.0";
const SUM: &str = "81b7ec123a4eadd44d1f44f76804316b477b2537abed9a2ab950b3c54afa1fcf";

/// 型情報のファイル。Win32 のものと、ドライバー向けの宣言 (ntdll の NtReadFile など) を持つ Wdk のもの。無ければ取り寄せて `place` に置く (このリポジトリには入れない)。
fn metadata(place: &Path) -> Result<[PathBuf; 2], String> {
    let files = ["Windows.Win32.winmd", "Windows.Wdk.winmd"];
    made(place, &format!("{SUM} {}", files.join(" ")), || {
        let archive = place.join("crate.tar.gz");
        output(Command::new("curl").args(["-sSfL", "--retry", "4", "-o"]).arg(&archive).arg(format!("https://static.crates.io/crates/windows-bindgen/windows-bindgen-{VERSION}.crate")))?;
        let sum = format!("{:x}", Sha256::digest(std::fs::read(&archive).map_err(at(&archive))?));
        if sum != SUM {
            return Err(format!("windows-bindgen {VERSION} の SHA-256 が違う: {sum}"));
        }
        let members = files.map(|file| format!("windows-bindgen-{VERSION}/default/{file}"));
        output(Command::new("tar").arg("-xzf").arg(&archive).arg("-C").arg(place).arg("--strip-components=2").args(members)).map(drop)
    })?;
    Ok(files.map(|file| place.join(file)))
}

/// 表を書くか、置いてある表と並びを確かめる。
fn answer(args: &[&str]) -> Result<bool, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (table, place) = (root.join("crates/sake-win64/src/types/win32.tsv"), root.join("target/win32-types"));
    let files = metadata(&place)?.map(|path| File::read(&path).ok_or_else(|| format!("{} を読めない", path.display())));
    let index = Index::new(files.into_iter().collect::<Result<Vec<_>, _>>()?);
    let mut made = Table::new(Types::new(&index));
    let text = made.fill(&index)?;
    match args {
        ["write"] => write(&table, &text).map(|()| true),
        ["check"] => {
            let kept = read(&table)?;
            if kept != text {
                println!("{} が型情報と違う (`write` で書き直す):\n{}", table.display(), difference(kept.as_bytes(), text.as_bytes()));
            }
            Ok(headers::compared(&made.checks, &place)? && kept == text)
        }
        _ => Err("使い方: win32-types write | check".to_owned()),
    }
}

fn main() -> ExitCode {
    sake_guestbuild::tool::main("win32-types", answer)
}

/// 作っている表。
struct Table<'a> {
    types: Types<'a>,
    /// 名前ごとの、まだ書いていない構造体。
    wanted: Vec<TypeName>,
    structs: BTreeMap<String, String>,
    functions: BTreeMap<(String, String), String>,
    /// 並びをヘッダと照らす C の行 ([`headers`] が使う)。
    checks: String,
}

impl<'a> Table<'a> {
    const fn new(types: Types<'a>) -> Self {
        Self { types, wanted: Vec::new(), structs: BTreeMap::new(), functions: BTreeMap::new(), checks: String::new() }
    }

    /// 全ての関数と、その引数が使う構造体を書く。
    fn fill(&mut self, index: &'a Index) -> Result<String, String> {
        let dlls: BTreeSet<&str> = DLLS.lines().collect();
        let wdk: BTreeSet<&str> = WDK.lines().collect();
        for (namespace, (name, item)) in index.namespaces().flat_map(|namespace| index.namespace_items(namespace).map(move |item| (namespace, item))) {
            if namespace.starts_with("Windows.Wdk") && !wdk.contains(name) {
                continue;
            }
            let Item::Fn(method) = item else { continue };
            let Some(map) = method.impl_map() else { continue };
            let module = map.import_scope().name().to_ascii_lowercase();
            let module = module.strip_suffix(".dll").unwrap_or(&module);
            // 片方の幅にだけある関数は、もう片方の関数を呼んで答えられないので載せない。
            if !dlls.contains(module) || method.arches() != 0 && method.arches() & 3 != 3 {
                continue;
            }
            let name = map.import_name().to_owned();
            let line = self.function(method).map_err(|why| format!("{module}!{name}: {why}"))?;
            self.functions.insert((module.to_owned(), name), line);
        }
        for line in MESSAGES.lines() {
            let (namespace, name) = line.split_once(' ').ok_or_else(|| format!("messages.txt の行: {line}"))?;
            self.wanted.push(TypeName::named(namespace, name));
        }
        while let Some(name) = self.wanted.pop() {
            self.layout(&name)?;
        }
        let mut text = String::from("# checks/win32-types が win32metadata (MIT) から作る。手で直さない。\n");
        for ((module, name), line) in &self.functions {
            text.push_str(&format!("fn\t{module}\t{name}\t{line}\n"));
        }
        for (name, line) in &self.structs {
            text.push_str(&format!("struct\t{name}\t{line}\n"));
        }
        Ok(text)
    }

    /// 構造体 `name` の行を足し、中の番地が指す構造体も書く先に加える。
    fn layout(&mut self, name: &TypeName) -> Result<(), String> {
        let short = name.name.clone();
        let ty = Type::ValueName(name.clone());
        let narrow = self.types.size(&ty, Width::Narrow, None)?;
        let wide = self.types.size(&ty, Width::Wide, None)?;
        let fields = self.types.joined(&ty, None)?.map_or_else(
            || "?".to_owned(),
            |fields| fields.iter().map(|field| format!("{}:{}:{}", field.narrow, field.wide, field.kind.code())).collect::<Vec<String>>().join(","),
        );
        let line = format!("{}\t{}\t{fields}", narrow.bytes, wide.bytes);
        match self.structs.insert(short.clone(), line.clone()) {
            Some(old) if old != line => return Err(format!("{name:?} と同じ名前の違う構造体がある")),
            Some(_) => return Ok(()),
            None => {}
        }
        self.checks.push_str(&format!("SIZE({short}, {}, {})\n", narrow.bytes, wide.bytes));
        for (member, narrow, wide) in self.types.members(name)? {
            self.checks.push_str(&format!("AT({short}, {member}, {narrow}, {wide})\n"));
        }
        Ok(())
    }

    /// 関数 `method` の答えと引数。
    fn function(&mut self, method: MethodDef<'a>) -> Result<String, String> {
        let signature = method.signature(&[]);
        let answer = if signature.return_type == Type::Void { "-".to_owned() } else { self.value(&signature.return_type)? };
        let mut params: Vec<MethodParam<'a>> = method.params().filter(|param| param.sequence() > 0).collect();
        params.sort_by_key(MethodParam::sequence);
        if params.len() != signature.types.len() {
            return Err("引数の数".to_owned());
        }
        let params: Result<Vec<String>, String> = signature.types.iter().zip(&params).map(|(ty, param)| self.param(ty, *param)).collect();
        Ok(format!("{answer}\t{}", params?.join(",")))
    }

    /// 値で渡す `ty`。
    fn value(&mut self, ty: &Type) -> Result<String, String> {
        match self.types.kind(ty, Width::Wide, None)? {
            Some(Kind::Same(_)) if matches!(ty, Type::F32) => Ok("f".to_owned()),
            Some(Kind::Same(_)) if matches!(ty, Type::F64) => Ok("d".to_owned()),
            Some(Kind::Same(1..=4)) => Ok("w".to_owned()),
            Some(Kind::PointerTo(_)) => self.pointer(ty, '*'),
            Some(kind) => Ok(kind.code()),
            None => {
                let Type::ValueName(name) = ty else { return Err(format!("{ty:?} を値で渡す")) };
                self.wanted.push(name.clone());
                Ok(format!("={}", name.name))
            }
        }
    }

    /// 幅で形の変わる値を指す番地 `ty`。
    fn pointer(&mut self, ty: &Type, direction: char) -> Result<String, String> {
        let Some(Kind::PointerTo(name)) = self.types.kind(ty, Width::Wide, None)? else { return Err("番地でない".to_owned()) };
        if let Type::PtrMut(to, 1) | Type::PtrConst(to, 1) = ty
            && let Type::ValueName(target) = &**to
            && target.name == name
        {
            self.wanted.push(target.clone());
        }
        Ok(format!("{direction}{name}"))
    }

    /// 引数 `param`。
    fn param(&mut self, ty: &Type, param: MethodParam<'a>) -> Result<String, String> {
        if !matches!(self.types.kind(ty, Width::Wide, None)?, Some(Kind::PointerTo(_))) {
            return self.value(ty);
        }
        let direction = match param.direction() {
            ParamDirection::Input => '<',
            ParamDirection::Output => '>',
            ParamDirection::InputOutput | ParamDirection::Unspecified => '*',
        };
        let mut text = self.pointer(ty, direction)?;
        for attribute in param.attributes() {
            for (name, value) in attribute.value() {
                match (name.as_str(), value) {
                    ("CountParamIndex", Value::I16(at)) => text.push_str(&format!("#{at}")),
                    ("CountConst", Value::I32(_)) => return Err(format!("{} は決まった数の並び (表に書く形を決める)", param.name())),
                    ("BytesParamIndex", Value::I16(at)) => text.push_str(&format!("%{at}")),
                    _ => {}
                }
            }
        }
        Ok(text)
    }
}
