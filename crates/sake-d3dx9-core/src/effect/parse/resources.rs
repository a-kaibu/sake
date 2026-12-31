//! テクニックとパス、リソース (シェーダーのコード) の並びの読み方。

use super::{Parser, Reader, Refusal, VERTEX_SHADER};
use crate::effect::{Compiled, Pass, Shader, Technique};

/// リソースの使い方: 中身そのもの。
const USAGE_DATA: u32 = 0;
/// 要素でないリソースの印。
const NO_TECHNIQUE: u32 = u32::MAX;

/// 読んだテクニックと、状態ごとのシェーダーの (テクニック, パス, 状態) から (型, オブジェクト)。
pub(super) struct Techniques {
    pub(super) list: Vec<Technique>,
    states: sake_ordered::BTreeMap<[u32; 3], (u32, u32)>,
}

pub(super) fn techniques(parser: &mut Parser<'_>, reader: &mut Reader<'_>, count: u32) -> Result<Techniques, Refusal> {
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

/// オブジェクトの番号ごとの中身。
pub(super) type Objects<'a> = sake_ordered::BTreeMap<u32, &'a [u8]>;

/// リソースの並びを読み、シェーダーの状態の中身を決める。
pub(super) fn resources<'a>(reader: &mut Reader<'a>, strings: u32, count: u32, found: &mut Techniques) -> Result<(Vec<Compiled>, Objects<'a>), Refusal> {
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
    Ok((shaders, objects))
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
