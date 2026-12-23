//! 規則 `flux-signed`: 製品の crate の全ての関数が篩型の注釈 (`#[flux_rs::sig(..)]` か `#[flux_rs::spec(..)]`) を持つ。
//!
//! 注釈の無い関数は docs/flux-pending.txt (「ファイル<TAB>関数の名前」、順に並べる) に載せたものだけ。台帳は
//! 減る一方で、注釈を書いた関数・消した関数の行は消さなければならない。新しく足す関数は台帳に載せられない
//! (台帳に無い注釈の無い関数は違反)。台帳が空になったら全ての関数が篩型で述べられている。
//!
//! 関数の名前は、自由な関数は `名前`、固有の impl は `型::名前`、trait の impl は `<型 as Trait>::名前`、
//! trait の宣言は `Trait::名前`、関数の中の関数は `外::名前`。試験 (`#[test]`、`cfg(test)`) と Kani の証明
//! (`cfg(kani)`) は除く。
//!
//! 台帳は篩型を書く順 ([`Priority`]、レビュー 4db864a F08) の節に分ける。行はファイルが属す節に載り、上の節から減らす。

use std::collections::BTreeSet;

use syn::visit::Visit;

use crate::{Repo, Report, Rule, contract};

mod shape;

use self::shape::{lengths, opaque, same_lengths, unqualified, written_arity};

/// 注釈の無い関数の台帳。
pub(crate) const PENDING: &str = "docs/flux-pending.txt";
/// 契約の範囲の外で Flux が確かめる製品の crate。
pub(crate) const EXTRA: [&str; 1] = ["crates/sake-meter/src/"];

/// 篩型の注釈の属性か。
fn is_flux_sig(attr: &syn::Attribute) -> bool {
    let names: Vec<String> = attr.path().segments.iter().map(|segment| segment.ident.to_string()).collect();
    matches!(names.as_slice(), [root, kind] if (root == "flux_rs" || root == "flux") && (kind == "sig" || kind == "spec"))
}

/// 整数の基本型。
const INTEGERS: [&str; 12] = ["u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize"];

/// 篩型を書く順。台帳 (docs/flux-pending.txt) はこの順の節 (見出しの行 [`Priority::heading`]) に分かれ、
/// 関数の行はファイルが最初に当てはまる節に載る。間違えたときの害が大きい順 (レビュー 4db864a F08)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Priority {
    /// ゲストのメモリの境界と番地の変換 (頁・線形メモリ・PE の配置・ホストとの境界)。
    Memory,
    /// CPU の状態と例外からの戻り (レジスタ・FPU・SSE・SEH・コールバックの出入り)。
    CpuState,
    /// GDI・COM・カーネルのオブジェクトの寿命 (ハンドルの表・参照の数)。
    Lifetimes,
    /// JIT の無効化と予算 (コードキャッシュ・鎖・段・SSA)。
    Jit,
    /// 残り。
    Rest,
}

impl Priority {
    /// 全ての節 (台帳の順)。
    pub(crate) const ALL: [Priority; 5] = [Priority::Memory, Priority::CpuState, Priority::Lifetimes, Priority::Jit, Priority::Rest];

    /// 台帳の節の見出しの行。
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Priority::Memory => "# 1. ゲストのメモリの境界と番地の変換",
            Priority::CpuState => "# 2. CPU の状態と例外からの戻り",
            Priority::Lifetimes => "# 3. GDI・COM・カーネルのオブジェクトの寿命",
            Priority::Jit => "# 4. JIT の無効化と予算",
            Priority::Rest => "# 5. 残り",
        }
    }

    /// 節に当たるファイルかディレクトリ (`/` で終わる)。`Rest` は他のどれにも当たらないもの。
    const fn paths(self) -> &'static [&'static str] {
        match self {
            Priority::Memory => &[
                "crates/sake/src/mem.rs",
                "crates/sake/src/mem/",
                "crates/sake/src/pe.rs",
                "crates/sake/src/pe/",
                "crates/sake/src/load.rs",
                "crates/sake/src/win/env/",
                "crates/sake/src/win/kernel32/vm.rs",
                "crates/sake/src/win/kernel32/heap.rs",
                "crates/sake/src/win/kernel32/memory.rs",
                "crates/sake/src/win/kernel32/global.rs",
                "crates/sake-wasm/src/abi.rs",
                "crates/sake-wasm/src/fast.rs",
                "crates/sake-wasmi/",
                "crates/sake-node/src/imports.rs",
                "crates/sake-node/src/exports.rs",
            ],
            Priority::CpuState => &[
                "crates/sake-cpu/",
                "crates/sake/src/win/kernel32/seh/",
                "crates/sake/src/win/kernel32/exception.rs",
                "crates/sake/src/win/callback.rs",
                "crates/sake/src/win/threads.rs",
            ],
            Priority::Lifetimes => &[
                "crates/sake/src/win/handles.rs",
                "crates/sake/src/win/kernel32/",
                "crates/sake/src/win/gdi32/",
                "crates/sake/src/win/ole32/",
                "crates/sake/src/win/oleaut32/",
                "crates/sake/src/win/ddraw/",
                "crates/sake/src/win/dsound/",
            ],
            Priority::Jit => &["crates/sake-wasm/", "crates/sake-ssa/"],
            Priority::Rest => &[],
        }
    }

    /// ファイルの節。
    pub(crate) fn of(path: &str) -> Priority {
        let hits = |prefix: &&str| if prefix.ends_with('/') { path.starts_with(prefix) } else { path == *prefix };
        Priority::ALL.into_iter().find(|priority| priority.paths().iter().any(hits)).unwrap_or(Priority::Rest)
    }
}

/// 関数の注釈の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signed {
    /// 整数も切れ端・配列も受けず返さない (篩型で絞る値が無いので注釈を求めない)。
    Exempt,
    /// 注釈が無い。
    No,
    /// 整数を受けるか返すのに、注釈が何も絞らない (`{..}`・`[..]`・`requires`・`ensures`・篩型の別名が無く、文書に「篩型で絞らない: 理由」も無い)。
    Bare,
    /// 注釈に寿命 (`'static` など) を書いた。Flux の注釈の文法は寿命を読めず、構文の誤りで crate 全体を確かめられなくなる。
    Lifetime,
    /// 関数が `a::B` と道で書いた型を、注釈が最後の名前 `B` だけで書いた (`B` が使われていなければ Flux は E0999 「cannot find type」で止まる)。
    Unqualified,
    /// 注釈が型を `super::super::` と二段以上の親から辿って書いた。Flux はその道を解けず「not found in this scope」で止まる
    /// (`use` で入れた名前で書く)。
    Ancestor,
    /// 注釈の配列の長さ (`[u32; 15]`) が、関数の書いた長さ (`[u32; FIELDS]`) と字面で違う。Flux は同じ値でも構造が違うと
    /// E0999 「incompatible refinement annotation」で止まる。
    Length,
    /// 注釈が定数の総称引数 (`fn<const N: usize>`) を書いた。Flux の注釈の文法は型の総称引数しか読めず、構文の誤りで止まる
    /// (長さの決まらない列は `&[T]` か `&mut [T]` で受ける)。
    ConstGeneric,
    /// 注釈のある関数の `impl Fn(..)` のような名前の無い総称の引数を、注釈が `_` でない型で書いた (Flux は E0999 「incompatible refinement
    /// annotation」で止まる) か、字面の同じ `impl` の引数が二つある (E0999 「defined multiple times」で止まる)。
    Opaque,
    /// 注釈がある。
    Yes,
    /// 注釈の引数の数 (前) が関数の引数の数 (後) と違う (組の引数は組の型一つで書く)。Flux は E0999 で止まる。
    Arity(usize, usize),
}

/// 関数の注釈の状態を読む。
fn signed(sig: &syn::Signature, attrs: &[syn::Attribute], aliases: &BTreeSet<String>) -> Signed {
    if let Some(attr) = attrs.iter().find(|attr| is_flux_sig(attr)) {
        let written = attr.meta.require_list().map_or_default(|list| list.tokens.to_string());
        if written.contains('\'') {
            return Signed::Lifetime;
        }
        let compact = written.replace(' ', "");
        if compact.contains("<const") || compact.contains(",const") {
            return Signed::ConstGeneric;
        }
        if compact.contains("super::super::") {
            return Signed::Ancestor;
        }
        if opaque(sig, &compact) {
            return Signed::Opaque;
        }
        if unqualified(sig, &written) {
            return Signed::Unqualified;
        }
        if !same_lengths(&lengths(&written), &lengths(&quote::ToTokens::to_token_stream(sig).to_string())) {
            return Signed::Length;
        }
    }
    let types = quote::ToTokens::to_token_stream(sig).to_string();
    let integer = types.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|word| INTEGERS.contains(&word));
    if !integer && !types.contains('[') {
        return Signed::Exempt;
    }
    let Some(attr) = attrs.iter().find(|attr| is_flux_sig(attr)) else { return Signed::No };
    // 属性の括弧 (`#[..]`) は数えず、中身だけを読む。
    let written = attr.meta.require_list().map_or_default(|list| list.tokens.to_string());
    // 篩型の別名 (`#[flux_rs::alias(type RegBits = u8{v: v < 8})]` の `RegBits`) を引数や戻り値に書けば、
    // その値は別名の範囲に絞られる — 中身の `{..}` をここに写さなくても絞っている。
    let aliased = written.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|word| aliases.contains(word));
    let real = sig.inputs.len();
    if let Some(count) = written_arity(&written)
        && count != real
    {
        return Signed::Arity(count, real);
    }
    let refines = aliased || written.contains('{') || written.contains('[') || written.contains("requires") || written.contains("ensures");
    if integer && !refines && !explains_bare(attrs) { Signed::Bare } else { Signed::Yes }
}

/// 範囲のファイルで定義される篩型の別名の名前 (`#[flux_rs::alias(type RegBits = ..)]` の `RegBits`)。
fn aliases(files: &[(&str, &str)]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (_, text) in files {
        let mut rest = *text;
        while let Some((_, after)) = rest.split_once("alias(type") {
            rest = after.trim_start();
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                names.insert(name);
            }
        }
    }
    names
}

/// 整数を絞らない理由を文書に書いたか (`篩型で絞らない: 理由` の行)。
fn explains_bare(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().filter(|attr| attr.path().is_ident("doc")).any(|attr| {
        let syn::Meta::NameValue(pair) = &attr.meta else { return false };
        let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }) = &pair.value else { return false };
        text.value().trim_start().strip_prefix(BARE_REASON).is_some_and(|reason| !reason.trim().is_empty())
    })
}

/// 整数を絞らない理由の行の始まり。
const BARE_REASON: &str = "篩型で絞らない:";

/// 試験か証明だけのものか (`#[test]`・`#[cfg(test)]`・`#[cfg(kani)]`・`#[kani::proof]`)。
fn is_test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let path = attr.path();
        if path.is_ident("test") || path.segments.iter().any(|segment| segment.ident == "kani") {
            return true;
        }
        path.is_ident("cfg") && attr.parse_args::<syn::Meta>().is_ok_and(|meta| meta.path().is_ident("test") || meta.path().is_ident("kani"))
    })
}

/// 道筋の最後の部分を、型の引数ごと空白なしで (`a::B<C>` なら `B<C>`)。
fn last_segment(path: &syn::Path) -> String {
    path.segments.last().map_or_default(|segment| quote::ToTokens::to_token_stream(segment).to_string().replace(' ', ""))
}

/// impl の型の名前 (`a::B<C>` なら `B<C>`)。
fn type_name(ty: &syn::Type) -> String {
    if let syn::Type::Path(path) = ty {
        return last_segment(&path.path);
    }
    if let syn::Type::Reference(reference) = ty {
        return type_name(&reference.elem);
    }
    quote::ToTokens::to_token_stream(ty).to_string().replace(' ', "")
}

/// ファイルの関数と、篩型の注釈を持つか。
#[derive(Default)]
struct Functions {
    /// 今いる impl・trait・関数の名前。
    scope: Vec<String>,
    /// (名前、行、注釈の状態)。
    found: Vec<(String, usize, Signed)>,
    /// 範囲にある篩型の別名の名前。
    aliases: BTreeSet<String>,
}

impl Functions {
    /// 関数を一つ覚え、中の関数を調べる。
    fn function(&mut self, sig: &syn::Signature, attrs: &[syn::Attribute], visit: impl FnOnce(&mut Self)) {
        if is_test_only(attrs) {
            return;
        }
        let name = &sig.ident;
        let qualified = self.scope.iter().cloned().chain([name.to_string()]).collect::<Vec<_>>().join("::");
        self.found.push((qualified, name.span().start().line, signed(sig, attrs, &self.aliases)));
        self.scope.push(name.to_string());
        visit(self);
        self.scope.pop();
    }
}

impl<'ast> Visit<'ast> for Functions {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if !is_test_only(&node.attrs) {
            syn::visit::visit_item_mod(self, node);
        }
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.function(&node.sig, &node.attrs, |this| syn::visit::visit_block(this, &node.block));
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if is_test_only(&node.attrs) {
            return;
        }
        let ty = type_name(&node.self_ty);
        let name = match &node.trait_ {
            Some((_, path, _)) => format!("<{ty} as {}>", last_segment(path)),
            None => ty,
        };
        self.scope.push(name);
        syn::visit::visit_item_impl(self, node);
        self.scope.pop();
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.function(&node.sig, &node.attrs, |this| syn::visit::visit_block(this, &node.block));
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if is_test_only(&node.attrs) {
            return;
        }
        self.scope.push(node.ident.to_string());
        syn::visit::visit_item_trait(self, node);
        self.scope.pop();
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.function(&node.sig, &node.attrs, |this| {
            if let Some(block) = &node.default {
                syn::visit::visit_block(this, block);
            }
        });
    }
}

/// 篩型で確かめる製品のファイル。
pub(crate) fn files(repo: &Repo) -> Vec<(&str, &str)> {
    let mut files = contract::scope(repo);
    files.extend(EXTRA.iter().flat_map(|prefix| repo.under(prefix, ".rs")).filter(|(path, _)| !path.ends_with("/tests.rs") && !path.ends_with("/proofs.rs") && !path.contains("/proofs/")));
    files
}

/// 範囲の関数 (ファイル、名前、行、注釈を持つか)。
pub(crate) fn functions<'a>(repo: &'a Repo, report: &mut Report) -> Vec<(&'a str, String, usize, Signed)> {
    let mut all = Vec::new();
    let files = files(repo);
    let aliases = aliases(&files);
    for (path, text) in files {
        let Ok(file) = report.parsed(text) else {
            report.add(path, 1, "Rust として読めない");
            continue;
        };
        let mut functions = Functions { aliases: aliases.clone(), ..Functions::default() };
        functions.visit_file(&file);
        all.extend(functions.found.into_iter().map(|(name, line, signed)| (path, name, line, signed)));
    }
    all
}

/// 台帳の行 (ファイル、名前、行番号)。節の見出しが順に並び、行はファイルの節の中で順に並ぶ。
fn pending(repo: &Repo, report: &mut Report) -> Vec<(String, String, usize)> {
    let mut rows = Vec::new();
    let mut last = String::new();
    let mut headings = Priority::ALL.into_iter().peekable();
    let mut section: Option<Priority> = None;
    for (at, line) in (1..).zip(repo.text(PENDING).lines()) {
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            match headings.peek() {
                Some(next) if next.heading() == line => {
                    section = headings.next();
                    last.clear();
                }
                _ => report.add(PENDING, at, format!("`{line}` は次の節の見出し ({:?}) でない", headings.peek().map(|next| next.heading()))),
            }
            continue;
        }
        let Some((file, name)) = line.split_once('\t') else {
            report.add(PENDING, at, format!("`{line}` は「ファイル<TAB>関数の名前」でない"));
            continue;
        };
        let wanted = Priority::of(file);
        if section != Some(wanted) {
            report.add(PENDING, at, format!("`{file}` は節「{}」に載せる (篩型を書く順)", wanted.heading()));
        }
        if line <= last.as_str() {
            report.add(PENDING, at, format!("`{line}` が節の中で順でないか重なる (LC_ALL=C sort)"));
        }
        line.clone_into(&mut last);
        rows.push((file.to_owned(), name.to_owned(), at));
    }
    if let Some(missing) = headings.next() {
        report.add(PENDING, 1, format!("台帳に節の見出し `{}` が無い", missing.heading()));
    }
    rows
}

/// 節に書いたファイルとディレクトリが在る (名前を誤ると全ての行が「残り」へ落ちる)。
fn priority_paths(repo: &Repo, report: &mut Report) {
    for priority in Priority::ALL {
        for path in priority.paths() {
            let found = if path.ends_with('/') { repo.under(path, ".rs").next().is_some() } else { repo.has(path) };
            if !found {
                report.add(PENDING, 1, format!("篩型を書く順の「{}」の `{path}` が無い", priority.heading()));
            }
        }
    }
}

/// 全ての関数が篩型の注釈を持つか、減る一方の台帳に載る。
pub fn flux_signed(repo: &Repo, report: &mut Report) {
    if !repo.has(PENDING) {
        report.add(PENDING, 1, "篩型の注釈の無い関数の台帳が無い");
    }
    priority_paths(repo, report);
    let rows = pending(repo, report);
    let listed: BTreeSet<(&str, &str)> = rows.iter().map(|(file, name, _)| (file.as_str(), name.as_str())).collect();
    let all = functions(repo, report);
    let mut unsigned: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (path, name, line, signed) in &all {
        match signed {
            Signed::Yes | Signed::Exempt => continue,
            Signed::Arity(written, real) => {
                report.add(path, *line, format!("`{name}` の篩型の注釈の引数が {written} 個で、関数の引数は {real} 個 (組の引数は `(u32, u32)` の組一つで書く。Flux は E0999 で止まる)"));
                continue;
            }
            Signed::Bare => {
                report.add(path, *line, format!("`{name}` の篩型の注釈が整数を何も絞らない (値の範囲・関係を {{v: ..}} や requires で書くか、どの値もありうるなら文書に「{BARE_REASON} 理由」の行を書く)"));
                continue;
            }
            Signed::Unqualified => {
                report.add(path, *line, format!("`{name}` の篩型の注釈が、関数が道 (`kome::Instant` など) で書いた型を最後の名前だけで書いた (Flux は E0999 「cannot find type」で止まる。関数と同じ道で書く)"));
                continue;
            }
            Signed::Length => {
                report.add(path, *line, format!("`{name}` の篩型の注釈の配列の長さが関数の書いた長さと字面で違う (Flux は E0999 で止まる。関数が定数の名前で書いたなら `_`、数で書いたなら同じ値で書く)"));
                continue;
            }
            Signed::Opaque => {
                report.add(path, *line, format!("`{name}` の `impl Trait` の引数を篩型の注釈が `_` でない型で書いたか、同じ `impl Trait` の引数が二つある (Flux は E0999 で止まる。`<F: Fn(..) -> ..>` と名前を付け、注釈にも F と書く)"));
                continue;
            }
            Signed::Ancestor => {
                report.add(path, *line, format!("`{name}` の篩型の注釈が型を `super::super::` から辿って書いた (Flux は解けず「not found in this scope」で止まる。`use` で入れた名前で書く)"));
                continue;
            }
            Signed::ConstGeneric => {
                report.add(path, *line, format!("`{name}` の篩型の注釈に定数の総称引数 (`fn<const N: usize>`) がある (Flux は読めず構文の誤りになる。関数を `&[T]` か `&mut [T]` で受ける形にする)"));
                continue;
            }
            Signed::Lifetime => {
                report.add(path, *line, format!("`{name}` の篩型の注釈に寿命 ('static など) がある (Flux は読めず構文の誤りになる。`&[u8]` のように寿命を書かない)"));
                continue;
            }
            Signed::No => {}
        }
        if !unsigned.insert((path, name.as_str())) {
            report.add(path, *line, format!("`{name}` という名前の関数が同じファイルに二つある (台帳で区別できない。名前を変える)"));
        }
        if !listed.contains(&(*path, name.as_str())) {
            report.add(path, *line, format!("`{name}` に篩型の注釈 (#[flux_rs::sig(..)] か #[flux_rs::spec(..)]) が無い"));
        }
    }
    for (file, name, at) in &rows {
        if !unsigned.contains(&(file.as_str(), name.as_str())) {
            report.add(PENDING, *at, format!("`{file}` の `{name}` は注釈を持つか、もう無い (台帳から消す)"));
        }
    }
}

/// 自己試験: 注釈の無い関数を足す。
fn unsigned_function(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\npub const fn added_without_signature(a: u32) -> u32 {\n    a\n}\n");
}

/// 自己試験: 台帳に無い関数の行を足す。
fn stale_row(repo: &mut Repo) {
    repo.append(PENDING, "zzz/none.rs\tnone\n");
}

/// 自己試験: 台帳の一行を消す (注釈を書かずに)。
fn dropped_row(repo: &mut Repo) {
    repo.edit(PENDING, |text| {
        let mut lines = text.lines().filter(|line| !line.starts_with('#') && !line.is_empty());
        let first = lines.next().map_or_default(str::to_owned);
        text.replacen(&format!("{first}\n"), "", 1)
    });
}

/// 自己試験: 注釈の無い CPU の状態の関数を足し、その行を残りの節に書く。
fn misplaced_row(repo: &mut Repo) {
    repo.append("crates/sake-cpu/src/fpu.rs", "\n/// 足した関数。\npub const fn added_in_the_wrong_section(a: u32) -> u32 {\n    a\n}\n");
    repo.append(PENDING, "crates/sake-cpu/src/fpu.rs\tadded_in_the_wrong_section\n");
}

/// 自己試験: 節に書いたファイルが無くなる (台帳の行も一緒に消す)。
fn missing_priority_path(repo: &mut Repo) {
    const FILE: &str = "crates/sake/src/win/kernel32/exception.rs";
    repo.remove(FILE);
    repo.edit(PENDING, |text| text.lines().filter(|line| !line.starts_with(&format!("{FILE}\t"))).flat_map(|line| [line, "
"]).collect());
}

/// 自己試験: 整数を何も絞らない注釈を書く。
fn bare_signature(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\n#[flux_rs::sig(fn(u32) -> u32)]\npub const fn added_with_bare_signature(a: u32) -> u32 {\n    a\n}\n");
}

/// 自己試験: 注釈に寿命を書く (crates/sake/src/win/user32/control/mod.rs の `SystemClass::name` で Flux の構文の誤りになった形)。
fn lifetime_in_signature(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\n///\n/// 篩型で絞らない: 定まった綴り\n#[flux_rs::spec(fn(u32) -> &'static [u8])]\npub const fn added_with_lifetime(_: u32) -> &'static [u8] {\n    b\"a\"\n}\n");
}

/// 自己試験: 組の引数を開いて書いた注釈 (fileversion.rs の query_value で Flux が E0999 で止まった形)。
fn tuple_spread(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\n///\n/// 篩型で絞らない: 足した関数\n#[flux_rs::spec(fn(u32, u32, u32) -> u32)]\npub const fn added_with_spread_pair(a: u32, (b, _c): (u32, u32)) -> u32 {\n    a ^ b\n}\n");
}

/// 自己試験: 関数が道で書いた型を、注釈が最後の名前だけで書く。
fn unqualified_type(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\n///\n/// 篩型で絞らない: 足した関数\n#[flux_rs::spec(fn(Duration) -> u64)]\npub const fn added_with_unqualified_type(a: core::time::Duration) -> u64 {\n    a.as_secs()\n}\n");
}

/// 二段上の親から辿った型の注釈を足す。
fn ancestor_path(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\nmod added_outer {\n    pub struct Held(pub u64);\n    mod added_inner {\n        /// 足した関数。\n        ///\n        /// 篩型で絞らない: 足した関数\n        #[flux_rs::spec(fn(&super::super::added_outer::Held) -> u64)]\n        pub const fn added_with_ancestor_path(held: &super::super::added_outer::Held) -> u64 {\n            held.0\n        }\n    }\n}\n");
}

/// 関数が定数名で書いた配列の長さを、注釈が数で書く。
fn literal_length(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\nconst ADDED_WIDTH: usize = 4;\n/// 足した関数。\n///\n/// 篩型で絞らない: 足した関数\n#[flux_rs::spec(fn(&[u32; 4]) -> bool)]\npub const fn added_with_literal_length(fields: &[u32; ADDED_WIDTH]) -> bool {\n    fields[0] == 0\n}\n");
}

/// 自己試験: 注釈に定数の総称引数を書く (user32/seq/outgoing.rs の `local` で Flux の構文の誤りになった形)。
fn const_generic(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\n///\n/// 篩型で絞らない: 足した関数\n#[flux_rs::spec(fn<const N: usize>([u32; N]) -> [u32; N])]\npub const fn added_with_const_generic<const N: usize>(a: [u32; N]) -> [u32; N] {\n    a\n}\n");
}

/// 自己試験: 注釈のある関数が閉包を `impl Fn` で受ける (sake-image の cmyk.rs の `curved` で Flux が止まった形)。
fn opaque_argument(repo: &mut Repo) {
    repo.append("crates/sake-guestmem/src/lib.rs", "\n/// 足した関数。\n///\n/// 篩型で絞らない: 足した関数\n#[flux_rs::spec(fn(fn(u64) -> u64, u16) -> u64)]\npub fn added_with_opaque_argument(curve: impl Fn(u64) -> u64, value: u16) -> u64 {\n    curve(u64::from(value))\n}\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 13] = [unsigned_function, stale_row, dropped_row, bare_signature, misplaced_row, missing_priority_path, lifetime_in_signature, tuple_spread, unqualified_type, ancestor_path, literal_length, const_generic, opaque_argument];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-signed",
    kind: crate::Kind::Ledger,
    about: "製品の crate の、整数か切れ端・配列を受けるか返す全ての関数が篩型の注釈 (flux_rs::sig・spec) を持ち、無いものは減る一方の docs/flux-pending.txt に載るものだけ",
    check: flux_signed,
    breaks: &BREAKS,
};

#[cfg(test)]
mod tests {
    use super::{Functions, Signed, Visit};

    #[test]
    fn functions_are_named_by_their_place_and_tests_are_left_out() {
        let file = syn::parse_file(r"
#[flux_rs::sig(fn(u32{v: v > 0}) -> u32)]
fn free(a: u32) -> u32 { fn inner() {} a }
impl A { fn new() {} }
impl core::fmt::Display for A { fn fmt(&self) {} }
impl From<u8> for A<u8> { fn from(_: u8) -> Self { A } }
trait T { fn need(&self); }
fn slots(table: &[Slot]) -> Option<&Slot> { table.first() }
#[cfg(test)]
mod tests { fn helper() {} }
#[test] fn checks() {}
#[flux_rs::sig(fn(u8) -> u8)]
fn bare(a: u8) -> u8 { a }
/// 篩型で絞らない: どのバイトも写すだけ。
#[flux_rs::sig(fn(u8) -> u8)]
fn explained(a: u8) -> u8 { a }
#[flux_rs::sig(fn(RegBits) -> u8)]
fn aliased(index: RegBits) -> u8 { index }
/// 篩型で絞らない: 時刻のまま。
#[flux_rs::spec(fn(Instant) -> u64)]
fn short(now: kome::Instant) -> u64 { 0 }
/// 篩型で絞らない: 時刻のまま。
#[flux_rs::spec(fn(kome::Instant) -> u64)]
fn spelled(now: kome::Instant) -> u64 { 0 }
/// 篩型で絞らない: 時刻のまま。
#[flux_rs::spec(fn(super::super::Clock) -> u64)]
fn climbed(now: super::super::Clock) -> u64 { 0 }
/// 篩型で絞らない: 写すだけ。
#[flux_rs::spec(fn(&[u32; 15]) -> bool)]
fn literal(fields: &[u32; FIELDS]) -> bool { true }
/// 篩型で絞らない: 写すだけ。
#[flux_rs::spec(fn(&[u32; _]) -> bool)]
fn wildcard(fields: &[u32; FIELDS]) -> bool { true }
/// 篩型で絞らない: 写すだけ。
#[flux_rs::spec(fn<T, const N: usize>([T; N]) -> [T; N])]
fn generic<T, const N: usize>(rows: [T; N]) -> [T; N] { rows }
/// 篩型で絞らない: 指すだけ。
#[flux_rs::spec(fn(*const u8) -> usize)]
fn pointer(at: *const u8) -> usize { 0 }
/// 篩型で絞らない: 渡すだけ。
#[flux_rs::spec(fn(fn(u64) -> u64) -> u64)]
fn opaque(curve: impl Fn(u64) -> u64) -> u64 { curve(0) }
/// 篩型で絞らない: 渡すだけ。
#[flux_rs::spec(fn(_, [u8; _]) -> u64)]
fn hidden(curve: impl Fn(u64) -> u64, row: [u8; 2]) -> u64 { curve(0) }
/// 篩型で絞らない: 渡すだけ。
#[flux_rs::spec(fn(_, _) -> u64)]
fn twice(enter: impl Fn(u64) -> u64, leave: impl Fn(u64) -> u64) -> u64 { leave(enter(0)) }
/// 篩型で絞らない: 渡すだけ。
#[flux_rs::spec(fn(F) -> u64)]
fn named<F: Fn(u64) -> u64>(curve: F) -> u64 { curve(0) }
").unwrap();
        let mut functions = Functions::default();
        functions.aliases.insert("RegBits".to_owned());
        functions.visit_file(&file);
        let names: Vec<(&str, Signed)> = functions.found.iter().map(|(name, _, signed)| (name.as_str(), *signed)).collect();
        assert_eq!(names, [("free", Signed::Yes), ("free::inner", Signed::Exempt), ("A::new", Signed::Exempt), ("<A as Display>::fmt", Signed::Exempt), ("<A<u8> as From<u8>>::from", Signed::No), ("T::need", Signed::Exempt), ("slots", Signed::No), ("bare", Signed::Bare), ("explained", Signed::Yes), ("aliased", Signed::Yes), ("short", Signed::Unqualified), ("spelled", Signed::Yes), ("climbed", Signed::Ancestor), ("literal", Signed::Length), ("wildcard", Signed::Yes), ("generic", Signed::ConstGeneric), ("pointer", Signed::Yes), ("opaque", Signed::Opaque), ("hidden", Signed::Yes), ("twice", Signed::Opaque), ("named", Signed::Yes)]);
    }
}
