//! win32metadata から、関数の引数と構造体の幅の表と、その並びをヘッダと照らす C を作る (`win32-types <winmd> <表> <C>`)。
//!
//! 表の一行:
//! - `fn` DLL 名前 答え 引数 (`,` で区切る)
//! - `struct` 名前 32 ビットの大きさ 64 ビットの大きさ 欄 (`32 ビットの位置:64 ビットの位置:種類` を `,` で区切る。片方の幅にだけある欄があれば `?`)
//!
//! 種類の字句は [`layout::Kind::code`]。引数では、4 バイトまでの整数は `w`、構造体の値は `=名前`、幅で形の変わる値を指す番地は、
//! 読むだけなら `<名前`、書くだけなら `>名前`、両方か分からなければ `*名前`。個数の引数があれば `#番号` を続ける。

mod layout;

use std::collections::{BTreeMap, BTreeSet};

use layout::{Kind, Types, Width};
use windows_metadata::reader::{File, HasAttributes, Index, Item, MethodDef, MethodParam, ParamDirection};
use windows_metadata::{Type, TypeName, Value};

/// 表に載せる DLL (sake が関数を実装するもの)。
const DLLS: &str = include_str!("dlls.txt");

fn main() -> Result<(), String> {
    let args: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let [metadata, table, checks] = args.as_slice() else { return Err("使い方: win32-types <winmd> <表> <C>".to_owned()) };
    let file = File::read(metadata).ok_or_else(|| format!("{} を読めない", metadata.display()))?;
    let index = Index::new(vec![file]);
    let mut made = Table::new(Types::new(&index));
    let write = |path: &std::path::PathBuf, text: String| std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()));
    write(table, made.fill(&index)?)?;
    write(checks, made.checks)
}

/// 作っている表。
struct Table<'a> {
    types: Types<'a>,
    /// 名前ごとの、まだ書いていない構造体。
    wanted: Vec<TypeName>,
    structs: BTreeMap<String, String>,
    functions: BTreeMap<(String, String), String>,
    /// 並びをヘッダと照らす C の行 (headers.py が使う)。
    checks: String,
}

impl<'a> Table<'a> {
    const fn new(types: Types<'a>) -> Self {
        Self { types, wanted: Vec::new(), structs: BTreeMap::new(), functions: BTreeMap::new(), checks: String::new() }
    }

    /// 全ての関数と、その引数が使う構造体を書く。
    fn fill(&mut self, index: &'a Index) -> Result<String, String> {
        let dlls: BTreeSet<&str> = DLLS.lines().collect();
        for item in index.items() {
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
        while let Some(name) = self.wanted.pop() {
            self.layout(&name)?;
        }
        let mut text = String::from("# checks/win32-types/build.sh が win32metadata (MIT) から作る。手で直さない。\n");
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
