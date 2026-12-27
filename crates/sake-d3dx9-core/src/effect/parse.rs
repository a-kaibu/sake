//! 効果の 2 進の形の読み方。タグ 0xfeff0901 の後ろの語が本体の先頭の場所で、場所はどれもタグの 8 バイト後ろから数える。

use sake_num::{Absent, OrAbsent as _};

use super::{ANNOTATION_FLAG, CLASS_OBJECT, CLASS_STRUCT, Compiled, Parameter, Pass, Shader, Table, Technique};

/// コンパイル済みの効果の先頭の語。
pub const TAG: u32 = 0xFEFF_0901;
/// D3DXPARAMETER_CLASS の D3DXPC_VECTOR。
const CLASS_VECTOR: u32 = 1;
/// D3DXPT_SAMPLER から D3DXPT_SAMPLERCUBE。
const SAMPLERS: core::ops::RangeInclusive<u32> = 10..=14;
/// D3DXPT_PIXELSHADER。
const PIXEL_SHADER: u32 = 15;
/// D3DXPT_VERTEXSHADER。
const VERTEX_SHADER: u32 = 16;
/// リソースの使い方: 中身そのもの。
const USAGE_DATA: u32 = 0;
/// 要素でないリソースの印。
const NO_TECHNIQUE: u32 = u32::MAX;

/// 読めない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// タグが無い (効果の文)。
    Source,
    /// 途中で切れているか、場所が外を指す。
    Broken,
}

/// 読む位置。
#[derive(Clone, Copy)]
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn word(&mut self) -> Result<u32, Refusal> {
        let bytes = self.take(4)?;
        bytes.first_chunk::<4>().map(|four| u32::from_le_bytes(*four)).ok_or(Refusal::Broken)
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Refusal> {
        let end = self.at.checked_add(length).ok_or(Refusal::Broken)?;
        let found = self.data.get(self.at..end).ok_or(Refusal::Broken)?;
        self.at = end;
        Ok(found)
    }

    /// 長さ付きの中身 (4 バイトに揃える)。
    fn blob(&mut self) -> Result<&'a [u8], Refusal> {
        let length = sake_num::host_len(self.word()?);
        let found = self.take(length)?;
        let padding = length.wrapping_neg() & 3;
        self.at = self.at.checked_add(padding).ok_or(Refusal::Broken)?;
        Ok(found)
    }
}

/// 読んでいるものの全て。
struct Parser<'a> {
    base: &'a [u8],
    parameters: Vec<Parameter>,
}

/// 子を読んでいる途中の引数。
struct Frame {
    parameter: u32,
    left: u32,
    /// 配列なら要素の型の中身の場所。
    body: Option<usize>,
}

impl<'a> Parser<'a> {
    fn at(&self, offset: u32) -> Reader<'a> {
        Reader { data: self.base, at: sake_num::host_len(offset) }
    }

    fn text(&self, offset: u32) -> Result<Vec<u8>, Refusal> {
        let found = self.at(offset).blob()?;
        Ok(found.split(|byte| *byte == 0).next().absent(Absent::PastEnd, &[]).to_vec())
    }

    fn push(&mut self, parameter: Parameter) -> Result<u32, Refusal> {
        // どの値もファイルの 4 バイト以上を使うので、引数の数はバイト数を超えない。
        if self.parameters.len() >= self.base.len() {
            return Err(Refusal::Broken);
        }
        let index = sake_num::len32(self.parameters.len()).ok_or(Refusal::Broken)?;
        self.parameters.push(parameter);
        Ok(index)
    }

    /// 型の見出し。配列の要素は親の写しなので、ここは通らない。
    fn head(&self, reader: &mut Reader<'_>, flags: u32) -> Result<Parameter, Refusal> {
        let (kind, class) = (reader.word()?, reader.word()?);
        let name = self.text(reader.word()?)?;
        let semantic = self.text(reader.word()?)?;
        let elements = reader.word()?;
        let mut found = Parameter { name, semantic, class, kind, elements, flags, ..Parameter::default() };
        match class {
            CLASS_VECTOR => {
                found.columns = reader.word()?;
                found.rows = reader.word()?;
            }
            0 | 2 | 3 => {
                found.rows = reader.word()?;
                found.columns = reader.word()?;
            }
            CLASS_STRUCT => found.members = reader.word()?,
            _ => {}
        }
        Ok(found)
    }

    /// 子の無い引数のバイト数。
    fn leaf_bytes(&self, parameter: &Parameter) -> Result<u32, Refusal> {
        match parameter.class {
            CLASS_OBJECT if !SAMPLERS.contains(&parameter.kind) => Ok(4),
            CLASS_OBJECT | CLASS_STRUCT => Ok(0),
            _ => {
                let bytes = parameter.rows.checked_mul(parameter.columns).and_then(|count| count.checked_mul(4)).ok_or(Refusal::Broken)?;
                (sake_num::host_len(bytes) <= self.base.len()).then_some(bytes).ok_or(Refusal::Broken)
            }
        }
    }

    fn frame(&self, parameter: u32, reader: &Reader<'_>) -> Result<Frame, Refusal> {
        let found = self.parameters.get(sake_num::host_len(parameter)).ok_or(Refusal::Broken)?;
        Ok(if found.elements != 0 {
            Frame { parameter, left: found.elements, body: Some(reader.at) }
        } else {
            Frame { parameter, left: found.members, body: None }
        })
    }

    /// 型の定義を一つ読み、引数の番号を返す。配列は要素ごとに、型の中身を読み直す。
    fn definition(&mut self, offset: u32, flags: u32) -> Result<u32, Refusal> {
        let mut reader = self.at(offset);
        let head = self.head(&mut reader, flags)?;
        let root = self.push(head)?;
        let mut stack = vec![self.frame(root, &reader)?];
        while let Some(frame) = stack.last_mut() {
            if frame.left == 0 {
                let finished = frame.parameter;
                stack.pop();
                self.total(finished)?;
                continue;
            }
            frame.left = frame.left.saturating_sub(1);
            let (parent, body) = (frame.parameter, frame.body);
            let child = if let Some(body) = body {
                reader.at = body;
                let mut copy = self.parameters.get(sake_num::host_len(parent)).ok_or(Refusal::Broken)?.clone();
                copy.elements = 0;
                copy.children = Vec::new();
                copy
            } else {
                self.head(&mut reader, flags)?
            };
            let index = self.push(child)?;
            self.parameters.get_mut(sake_num::host_len(parent)).ok_or(Refusal::Broken)?.children.push(index);
            stack.push(self.frame(index, &reader)?);
        }
        Ok(root)
    }

    /// 子のバイト数の和か、子が無ければ自分のバイト数を入れる。
    fn total(&mut self, parameter: u32) -> Result<(), Refusal> {
        let found = self.parameters.get(sake_num::host_len(parameter)).ok_or(Refusal::Broken)?;
        let bytes = if found.children.is_empty() {
            self.leaf_bytes(found)?
        } else {
            let mut sum = 0_u32;
            for child in &found.children {
                let size = self.parameters.get(sake_num::host_len(*child)).ok_or(Refusal::Broken)?.bytes;
                sum = sum.checked_add(size).ok_or(Refusal::Broken)?;
            }
            sum
        };
        self.parameters.get_mut(sake_num::host_len(parameter)).ok_or(Refusal::Broken)?.bytes = bytes;
        Ok(())
    }

    fn annotations(&mut self, reader: &mut Reader<'_>, count: u32) -> Result<Vec<u32>, Refusal> {
        let mut found = Vec::new();
        for _ in 0..count {
            let definition = reader.word()?;
            let _value = reader.word()?;
            found.push(self.definition(definition, ANNOTATION_FLAG)?);
        }
        Ok(found)
    }

    /// 状態一つ。シェーダーの状態なら、(頂点か画素か, オブジェクトの番号)。
    fn state(&mut self, reader: &mut Reader<'_>) -> Result<Option<(u32, u32)>, Refusal> {
        let _operation = reader.word()?;
        let _index = reader.word()?;
        let (definition, value) = (reader.word()?, reader.word()?);
        let parameter = self.definition(definition, 0)?;
        let found = self.parameters.get(sake_num::host_len(parameter)).ok_or(Refusal::Broken)?;
        if found.class != CLASS_OBJECT || !(found.kind == PIXEL_SHADER || found.kind == VERTEX_SHADER) {
            return Ok(None);
        }
        let kind = found.kind;
        Ok(Some((kind, self.at(value).word()?)))
    }
}

/// 読んだテクニックと、状態ごとのシェーダーの (テクニック, パス, 状態) から (型, オブジェクト)。
struct Techniques {
    list: Vec<Technique>,
    states: sake_ordered::BTreeMap<[u32; 3], (u32, u32)>,
}

fn techniques(parser: &mut Parser<'_>, reader: &mut Reader<'_>, count: u32) -> Result<Techniques, Refusal> {
    let mut found = Techniques { list: Vec::new(), states: sake_ordered::BTreeMap::new() };
    for technique in 0..count {
        let name = parser.text(reader.word()?)?;
        let annotation_count = reader.word()?;
        let pass_count = reader.word()?;
        let annotations = parser.annotations(reader, annotation_count)?;
        let mut passes = Vec::new();
        for pass in 0..pass_count {
            let name = parser.text(reader.word()?)?;
            let annotation_count = reader.word()?;
            let state_count = reader.word()?;
            let annotations = parser.annotations(reader, annotation_count)?;
            for state in 0..state_count {
                if let Some(shader) = parser.state(reader)? {
                    found.states.insert([technique, pass, state], shader);
                }
            }
            passes.push(Pass { name, annotations, ..Pass::default() });
        }
        found.list.push(Technique { name, annotations, passes });
    }
    Ok(found)
}

/// シェーダーの状態をパスに書く。
const fn assign(pass: &mut Pass, kind: u32, shader: Shader) {
    if kind == VERTEX_SHADER {
        pass.vertex = shader;
    } else {
        pass.pixel = shader;
    }
}

/// リソースの並びを読み、シェーダーの状態の中身を決める。
fn resources(reader: &mut Reader<'_>, strings: u32, count: u32, found: &mut Techniques) -> Result<Vec<Compiled>, Refusal> {
    let mut objects = sake_ordered::BTreeMap::new();
    for _ in 0..strings {
        let id = reader.word()?;
        objects.insert(id, reader.blob()?);
    }
    let mut shaders = Vec::new();
    let mut set = sake_ordered::BTreeSet::new();
    for _ in 0..count {
        let [technique, pass, _element, state, usage] = [reader.word()?, reader.word()?, reader.word()?, reader.word()?, reader.word()?];
        let blob = reader.blob()?;
        if technique == NO_TECHNIQUE {
            continue;
        }
        let key = [technique, pass, state];
        let Some((kind, _)) = found.states.get(&key).copied() else { continue };
        let target = found.list.get_mut(sake_num::host_len(technique)).and_then(|one| one.passes.get_mut(sake_num::host_len(pass))).ok_or(Refusal::Broken)?;
        let shader = if usage == USAGE_DATA { keep(&mut shaders, kind, blob)? } else { Shader::Computed };
        assign(target, kind, shader);
        set.insert(key);
    }
    // リソースの無い状態は、オブジェクトの中身 (無ければ NULL)。
    for (key, (kind, object)) in &found.states {
        if set.contains(key) {
            continue;
        }
        let [technique, pass, _] = *key;
        let target = found.list.get_mut(sake_num::host_len(technique)).and_then(|one| one.passes.get_mut(sake_num::host_len(pass))).ok_or(Refusal::Broken)?;
        let shader = match objects.get(object) {
            Some(blob) => keep(&mut shaders, *kind, blob)?,
            None => Shader::Null,
        };
        assign(target, *kind, shader);
    }
    Ok(shaders)
}

/// 空でないコードを覚えて番号を返す。
fn keep(shaders: &mut Vec<Compiled>, kind: u32, blob: &[u8]) -> Result<Shader, Refusal> {
    if blob.is_empty() {
        return Ok(Shader::Null);
    }
    let index = sake_num::len32(shaders.len()).ok_or(Refusal::Broken)?;
    shaders.push(Compiled { vertex: kind == VERTEX_SHADER, code: blob.to_vec() });
    Ok(Shader::Code(index))
}

/// コンパイル済みの効果を読む。
///
/// # Errors
///
/// タグが無ければ [`Refusal::Source`]、途中で切れていれば [`Refusal::Broken`]。
///
/// @test(effect::tests::any_bytes_parse_without_panic)
pub fn parse(data: &[u8]) -> Result<Table, Refusal> {
    let mut header = Reader { data, at: 0 };
    if header.word().map_err(|_| Refusal::Source)? != TAG {
        return Err(Refusal::Source);
    }
    let start = header.word()?;
    let base = data.get(8..).ok_or(Refusal::Broken)?;
    let mut parser = Parser { base, parameters: Vec::new() };
    let mut reader = parser.at(start);
    let [parameter_count, technique_count, _shader_count, _object_count] = [reader.word()?, reader.word()?, reader.word()?, reader.word()?];
    let mut top = Vec::new();
    for _ in 0..parameter_count {
        let definition = reader.word()?;
        let _value = reader.word()?;
        let flags = reader.word()?;
        let annotation_count = reader.word()?;
        let index = parser.definition(definition, flags)?;
        let annotations = parser.annotations(&mut reader, annotation_count)?;
        parser.parameters.get_mut(sake_num::host_len(index)).ok_or(Refusal::Broken)?.annotations = annotations;
        top.push(index);
    }
    let mut found = techniques(&mut parser, &mut reader, technique_count)?;
    let strings = reader.word()?;
    let count = reader.word()?;
    let shaders = resources(&mut reader, strings, count, &mut found)?;
    Ok(Table { parameters: parser.parameters, top, techniques: found.list, shaders })
}
