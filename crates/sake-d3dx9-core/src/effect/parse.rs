//! 効果の 2 進の形の読み方。タグ 0xfeff0901 の後ろの語が本体の先頭の場所で、場所はどれもタグの 8 バイト後ろから数える。

use sake_num::{Absent, OrAbsent as _};

use super::{ANNOTATION_FLAG, CLASS_OBJECT, CLASS_STRUCT, Parameter, Table};

/// コンパイル済みの効果の先頭の語。
pub const TAG: u32 = 0xFEFF_0901;
/// D3DXPARAMETER_CLASS の D3DXPC_VECTOR。
const CLASS_VECTOR: u32 = 1;
/// D3DXPT_SAMPLER から D3DXPT_SAMPLERCUBE。
const SAMPLERS: core::ops::RangeInclusive<u32> = 10..=14;
/// D3DXPT_STRING。
const STRING: u32 = 4;
/// D3DXPT_PIXELSHADER。
const PIXEL_SHADER: u32 = 15;
/// D3DXPT_VERTEXSHADER。
const VERTEX_SHADER: u32 = 16;

mod resources;

use resources::{resources, techniques};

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
    values: Vec<u32>,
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

    /// `parameter` の値の語を `offset` から読み、欄と要素の始まりを決める。
    fn load(&mut self, parameter: u32, offset: u32) -> Result<(), Refusal> {
        let start = sake_num::len32(self.values.len()).ok_or(Refusal::Broken)?;
        let words = self.parameters.get(sake_num::host_len(parameter)).ok_or(Refusal::Broken)?.bytes / 4;
        // 値はファイルの中に並ぶので、ファイルより多い語は壊れている。
        if sake_num::host_len(words) > self.base.len() || self.values.len() > self.base.len() {
            return Err(Refusal::Broken);
        }
        let mut reader = self.at(offset);
        for _ in 0..words {
            self.values.push(reader.word()?);
        }
        let mut pending = vec![(parameter, start)];
        while let Some((next, at)) = pending.pop() {
            let found = self.parameters.get_mut(sake_num::host_len(next)).ok_or(Refusal::Broken)?;
            found.at = at;
            let children = found.children.clone();
            let mut at = at;
            for child in children {
                pending.push((child, at));
                let bytes = self.parameters.get(sake_num::host_len(child)).ok_or(Refusal::Broken)?.bytes;
                at = at.checked_add(bytes / 4).ok_or(Refusal::Broken)?;
            }
        }
        Ok(())
    }

    fn annotations(&mut self, reader: &mut Reader<'_>, count: u32) -> Result<Vec<u32>, Refusal> {
        let mut found = Vec::new();
        for _ in 0..count {
            let definition = reader.word()?;
            let value = reader.word()?;
            let index = self.definition(definition, ANNOTATION_FLAG)?;
            self.load(index, value)?;
            found.push(index);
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
    let mut parser = Parser { base, parameters: Vec::new(), values: Vec::new() };
    let mut reader = parser.at(start);
    let [parameter_count, technique_count, _shader_count, _object_count] = [reader.word()?, reader.word()?, reader.word()?, reader.word()?];
    let mut top = Vec::new();
    for _ in 0..parameter_count {
        let definition = reader.word()?;
        let value = reader.word()?;
        let flags = reader.word()?;
        let annotation_count = reader.word()?;
        let index = parser.definition(definition, flags)?;
        parser.load(index, value)?;
        let annotations = parser.annotations(&mut reader, annotation_count)?;
        parser.parameters.get_mut(sake_num::host_len(index)).ok_or(Refusal::Broken)?.annotations = annotations;
        top.push(index);
    }
    let mut found = techniques(&mut parser, &mut reader, technique_count)?;
    let strings = reader.word()?;
    let count = reader.word()?;
    let (shaders, objects) = resources(&mut reader, strings, count, &mut found)?;
    let mut texts = Vec::new();
    for (index, parameter) in (0..).zip(&parser.parameters) {
        if parameter.class != CLASS_OBJECT || parameter.kind != STRING || parameter.elements != 0 {
            continue;
        }
        let id = parser.values.get(sake_num::host_len(parameter.at)).ok_or(Refusal::Broken)?;
        let text = objects.get(id).and_then(|blob| blob.split(|byte| *byte == 0).next());
        if let Some(text) = text {
            texts.push((index, text.to_vec()));
        }
    }
    Ok(Table { parameters: parser.parameters, top, techniques: found.list, shaders, values: parser.values, texts })
}
