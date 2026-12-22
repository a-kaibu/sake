//! 逆アセンブルの見出し: 作り手・要る機能・定数バッファ・割り当て・署名・テッセレーションの注釈。

use std::mem;

use super::super::body::{Body, Place};
use super::super::container::Container;
use super::super::reflection::{PATCHES, Reflection};
use super::super::resources::{Binding, Buffer, Resources, Type, Variable};
use super::super::signature::Parameter;
use super::bindings;
use super::labels::{self, Side};
use super::text::{LITERAL, Text};
use super::{Look, Stop, Style};

/// 反映の情報の無いシェーダーの作り手。
const CREATOR: &[u8] = b"Microsoft (R) D3D Shader Disassembler";
/// 変数の宣言から、位置の注釈までの字数。
const COLUMN: usize = 40;
/// ドメインシェーダーの段の番号。
const DOMAIN: u32 = 4;

/// 注釈の行の並び。
#[derive(Debug, Default)]
pub(super) struct Notes(Vec<u8>);

impl Notes {
    /// `text` を続けて書く。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 終わりに `text` が付く
    ///
    /// 篩型で絞らない: 文字はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    fn push(&mut self, text: &[u8]) {
        self.0.extend_from_slice(text);
    }

    /// 注釈の一行 `text` を書く。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: `//` と `text` と改行が付く
    ///
    /// 篩型で絞らない: 文はどの値でも
    #[flux_rs::spec(fn(&mut Self, &str))]
    pub(super) fn line(&mut self, text: &str) {
        self.push(b"//");
        self.push(text.as_bytes());
        self.push(b"\n");
    }

    /// 名前 `name` を `width` 字に左寄せし、`rest` を続けた一行を書く。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: `// `・`head`・名前・足りない分の空白・`rest`・改行が付く。長い名前は切らない
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(&mut Self, &str, &[u8], usize, &str))]
    pub(super) fn row(&mut self, head: &str, name: &[u8], width: usize, rest: &str) {
        self.push(b"// ");
        self.push(head.as_bytes());
        self.push(name);
        self.push(" ".repeat(width.saturating_sub(name.len())).as_bytes());
        self.push(rest.as_bytes());
        self.push(b"\n");
    }
}

/// `depth` 段の字下げ。
///
/// # 契約
/// - 後: 3 字と、一段ごとに 4 字の空白
///
/// 篩型で絞らない: 段はどの値でも
#[flux_rs::spec(fn(usize) -> String)]
fn indent(depth: usize) -> String {
    ["   ".to_owned(), "    ".repeat(depth)].concat()
}

/// 定数バッファの中身を書くもの。
struct Members<'a> {
    /// 書く先。
    notes: &'a mut Notes,
    /// 型。
    types: &'a [Type],
    /// 構造体の中括弧を開いたばかりで、次の変数の前に空の行が要る。
    opened: bool,
}

impl Members<'_> {
    /// 型 `kind` の宣言の一行を、名前 `label` と位置の注釈 `place` で終える。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: `//`・`head`・名前・配列の長さ・`;`・決まった桁までの空白・位置の注釈の一行 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さも名前もどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], &[u8], u32, &str))]
    fn finish(&mut self, head: &[u8], label: &[u8], elements: u32, place: &str) {
        let mut line = [b"//", head, label].concat();
        if elements > 1 {
            line.extend_from_slice(format!("[{elements}]").as_bytes());
        }
        line.push(b';');
        line.resize(line.len().max(COLUMN), b' ');
        self.notes.push(&line);
        self.notes.push(format!("// Offset: {place}\n").as_bytes());
    }

    /// 番号 `kind` の型の、`depth` 段の変数 `label` を書く。`start` は位置、`note` は変数の位置の注釈 (構造体の中なら `None` で、位置だけを書く)。
    ///
    /// # 契約
    /// - 変える: self
    /// - 拒む: 無い型の番号なら [`Stop::Strange`]
    /// - 後: 構造体なら持つ変数を一段下げて並べ、他は型の名前と変数の名前。`first` でない構造体と、中括弧を開いたばかりの構造体の次の変数 (空の構造体なら、その構造体の次の変数) の前には空の行 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで書く
    ///
    /// 篩型で絞らない: 型はどの値でも。構造体の深さは読むときの型の数の上限で限る
    #[flux_rs::spec(fn(&mut Self, usize, &[u8], (usize, bool, u32, Option<&str>)) -> Result<(), Stop>)]
    fn member(&mut self, kind: usize, label: &[u8], (depth, first, start, note): (usize, bool, u32, Option<&str>)) -> Result<(), Stop> {
        let types = self.types;
        let found = types.get(kind).ok_or(Stop::Strange)?;
        let [class, base, rows, columns, elements, _] = found.shape;
        let indent = indent(depth);
        let place = note.map_or_else(|| format!("{start:>4}"), str::to_owned);
        if mem::take(&mut self.opened) || class == labels::STRUCT && !first {
            self.notes.line(&indent);
        }
        let name = found.name.as_ref().map_or_else(Vec::new, |name| [b" ".as_slice(), &name.text].concat());
        if class != labels::STRUCT {
            let base = labels::base(base);
            let head = match class {
                0 | 4 | labels::POINTER => base.to_owned(),
                1 => format!("{base}{columns}"),
                2 => format!("row_major {base}{rows}x{columns}"),
                3 => format!("{base}{rows}x{columns}"),
                _ => String::new(),
            };
            let name = if class == labels::POINTER { name } else { Vec::new() };
            self.finish(&[indent.as_bytes(), head.as_bytes(), &name, b" "].concat(), label, elements, &place);
            return Ok(());
        }
        self.notes.push(&[b"//", indent.as_bytes(), b"struct", &name, b"\n"].concat());
        self.notes.line(&[&indent, "{"].concat());
        let deeper = depth.saturating_add(1);
        self.opened = true;
        for (number, (label, kind)) in found.members.iter().enumerate() {
            let offset = types.get(*kind).ok_or(Stop::Strange)?.offset;
            self.member(*kind, &label.text, (deeper, number == 0, start.wrapping_add(offset), None))?;
        }
        self.notes.line("");
        self.finish(&[indent.as_bytes(), b"} "].concat(), label, elements, &place);
        Ok(())
    }
}

/// 変数 `variable` の初期値の行を書く。`bytes` は入れ物の全体。
///
/// # 契約
/// - 変える: notes
/// - 拒む: 大きさが 4 の倍数でない (Windows は書いていないメモリも書く) か、入れ物の外を指せば [`Stop::Strange`]
/// - 後: 4 語ずつの (色の文なら色の付いた) 16 進の行。初期値が無いか空なら何も書かない @test(sake::guests d3dasmhead::the_default_host_matches_windows)
/// - 失敗: 変えうる notes — 途中まで書く
///
/// 篩型で絞らない: 位置も大きさもどの値でも
#[flux_rs::spec(fn(&mut Notes, &[u8], &Variable, Look) -> Result<(), Stop>)]
fn write_initial(notes: &mut Notes, bytes: &[u8], variable: &Variable, look: Look) -> Result<(), Stop> {
    let Some(Place(at)) = variable.initial else { return Ok(()) };
    let [start, size] = [at, variable.size].map(usize::try_from);
    let (Ok(start), Ok(size)) = (start, size) else { return Err(Stop::Strange) };
    let bytes = bytes.get(start..).and_then(|rest| rest.get(..size)).ok_or(Stop::Strange)?;
    let (words, rest) = bytes.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(Stop::Strange);
    }
    for (number, row) in words.chunks(4).enumerate() {
        let mut shown = Text::new(look.has(Style::Colored));
        shown.mark(LITERAL, &row.iter().map(|&word| format!("0x{:08x} ", u32::from_le_bytes(word))).collect::<Vec<_>>().concat());
        notes.push(if number == 0 { b"//      = " } else { b"//        " });
        notes.push(&shown.finish());
        notes.push(b"\n");
    }
    Ok(())
}

/// 定数バッファ `buffer` を書く。
///
/// # 契約
/// - 変える: notes
/// - 拒む: 読めない型か初期値なら [`Stop::Strange`]
/// - 後: 種類と名前、変数ごとの宣言・位置・大きさ・使わない印・初期値。変数の無いバッファは書かない。インターフェイスのバッファの使わない変数は、位置と大きさが N/A で、初期値を書かない @test(sake::guests d3dasmhead::the_default_host_matches_windows)
/// - 失敗: 変えうる notes — 途中まで書く
///
/// 篩型で絞らない: バッファはどの値でも
#[flux_rs::spec(fn(&mut Notes, &[u8], &Resources, &Buffer, Look) -> Result<(), Stop>)]
fn write_buffer(notes: &mut Notes, bytes: &[u8], resources: &Resources, buffer: &Buffer, look: Look) -> Result<(), Stop> {
    let variables = resources.variables.get(buffer.variables.clone()).ok_or(Stop::Strange)?;
    if variables.is_empty() {
        return Ok(());
    }
    notes.row(labels::buffer(buffer.kind), &buffer.name.text, 0, "");
    notes.line(" {");
    notes.line("");
    let mut members = Members { notes: &mut *notes, types: &resources.types, opened: false };
    for (number, variable) in variables.iter().enumerate() {
        let unused = if variable.flags & 2 == 0 { " [unused]" } else { "" };
        let absent = buffer.kind == labels::INTERFACES && !unused.is_empty();
        let note = if absent { format!(" N/A Size:   N/A{unused}") } else { format!("{:>4} Size: {:>5}{unused}", variable.start, variable.size) };
        members.member(variable.kind, &variable.name.text, (0, number == 0, variable.start, Some(&note)))?;
        if !absent {
            write_initial(members.notes, bytes, variable, look)?;
        }
    }
    notes.line("");
    notes.line(" }");
    notes.line("");
    Ok(())
}

/// 割り当ての表を書く。
///
/// # 契約
/// - 変える: notes
/// - 後: 5.1 の版 (`ranged`) では番号の列と、レジスタの場所が付く @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 割り当てはどの値でも
#[flux_rs::spec(fn(&mut Notes, &[Binding], bool))]
fn write_bindings(notes: &mut Notes, bindings: &[Binding], ranged: bool) {
    let (identity, line) = if ranged { ("      ID", " -------") } else { ("", "") };
    notes.line("");
    notes.line(" Resource Bindings:");
    notes.line("");
    notes.line(&[" Name                                 Type  Format         Dim", identity, "      HLSL Bind  Count"].concat());
    notes.line(&format!(" ------------------------------ ---------- ------- -----------{line} -------------- ------"));
    for binding in bindings {
        notes.row("", &binding.name.text, 30, &bindings::row(binding, ranged));
    }
    notes.line("");
}

/// 署名の表を書く。
///
/// # 契約
/// - 変える: notes
/// - 後: 名前・番号・要素・レジスタ・決まった意味・型・使う要素。どれかの流れの番号が 0 でなければ、全部の名前の前に流れの番号 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 署名はどの値でも
#[flux_rs::spec(fn(&mut Notes, Side, &[Parameter]))]
fn write_signature(notes: &mut Notes, side: Side, parameters: &[Parameter]) {
    let title = match side {
        Side::Input => "Input",
        Side::Output => "Output",
        Side::PatchRead | Side::PatchWritten => "Patch Constant",
    };
    notes.line("");
    notes.line(&format!(" {title} signature:"));
    notes.line("");
    notes.line(" Name                 Index   Mask Register SysValue  Format   Used");
    notes.line(" -------------------- ----- ------ -------- -------- ------- ------");
    if parameters.is_empty() {
        notes.line(&format!(" no {title}"));
        return;
    }
    let streamed = parameters.iter().any(|parameter| parameter.stream != 0);
    for parameter in parameters {
        let (head, width) = if streamed { (format!("m{}:", parameter.stream), 17) } else { (String::new(), 20) };
        notes.row(&head, &parameter.name.text, width, &labels::parameter(side, parameter));
    }
    notes.line("");
}

/// 反映 `shader` の見出し。`container` は入れ物、`comments` は呼び出し側の注釈。
///
/// # 契約
/// - 拒む: 読めない型か初期値なら [`Stop::Strange`]
/// - 後: 作り手・注釈・要る機能・定数バッファ・割り当て・(区画があれば) パッチの定数・入力・出力・標本ごとに走る印・テッセレーションの順 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 反映はどの値でも
#[flux_rs::spec(fn(&Reflection, &Container, &[u8], Look) -> Result<Vec<u8>, Stop>)]
pub(in super::super) fn heading(shader: &Reflection, container: &Container, comments: &[u8], look: Look) -> Result<Vec<u8>, Stop> {
    let mut notes = Notes::default();
    let creator = match shader.resources.as_ref().and_then(|found| found.creator) {
        Some(Place(at)) => Body::new(&container.bytes, 0).text(at).ok_or(Stop::Strange)?,
        None => CREATOR,
    };
    notes.line("");
    notes.row("Generated by ", creator, 0, "");
    notes.line("");
    notes.push(comments);
    let features = labels::features(shader.needs);
    if !features.is_empty() {
        notes.line("");
        notes.line(" Note: shader requires additional functionality:");
        for feature in features {
            notes.line(&["       ", feature].concat());
        }
        notes.line("");
    }
    if let Some(found) = &shader.resources {
        if !found.buffers.is_empty() {
            notes.line("");
            notes.line(" Buffer Definitions: ");
            notes.line("");
        }
        for buffer in &found.buffers {
            write_buffer(&mut notes, &container.bytes, found, buffer, look)?;
        }
        if !found.bindings.is_empty() {
            write_bindings(&mut notes, &found.bindings, look.ranged);
        }
        notes.line("");
    }
    let [inputs, outputs, patches] = &shader.signatures;
    if container.find(PATCHES).is_some() {
        write_signature(&mut notes, if shader.program.version >> 16 == DOMAIN { Side::PatchRead } else { Side::PatchWritten }, patches);
    }
    write_signature(&mut notes, Side::Input, inputs);
    write_signature(&mut notes, Side::Output, outputs);
    let [sampled, points, output, partitioning, domain] = shader.statistics.shape();
    if sampled != 0 {
        notes.line(" Pixel Shader runs at sample frequency");
        notes.line("");
    }
    if points != 0 || domain != 0 {
        notes.line(" Tessellation Domain   # of control points");
        notes.line(" -------------------- --------------------");
        notes.line(&format!(" {:<20} {points:>20}", labels::domain(domain)));
        notes.line("");
    }
    if output != 0 || partitioning != 0 {
        notes.line(" Tessellation Output Primitive  Partitioning Type ");
        notes.line(" ------------------------------ ------------------");
        notes.line(&format!(" {:<30} {:<18}", labels::output(output), labels::partitioning(partitioning)));
        notes.line("");
    }
    Ok(notes.0)
}
