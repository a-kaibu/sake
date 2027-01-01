//! テクニックとパス、リソース (シェーダーのコード) の並びの読み方。

use sake_num::{Absent, OrAbsent as _};

use super::{Holder, Parser, Reader, Refusal, VERTEX_SHADER};
use crate::effect::lookup::Scope;
use crate::effect::{Compiled, Parameter, Pass, Shader, Source, Technique};

/// リソースの使い方: 中身そのもの。
const USAGE_DATA: u32 = 0;
/// 使い方: ほかの引数の名前。
const USAGE_PARAMETER: u32 = 1;
/// 使い方: 式。
const USAGE_EXPRESSION: u32 = 2;
/// 要素でないリソースの印。
const NO_TECHNIQUE: u32 = u32::MAX;
/// 配列でない引数の要素の番号。
const NO_ELEMENT: u32 = u32::MAX;

/// 読んだテクニックと、状態ごとのシェーダーの (テクニック, パス, 状態) から (型, オブジェクト)。
pub(super) struct Techniques {
    pub(super) list: Vec<Technique>,
    states: sake_ordered::BTreeMap<[u32; 3], (u32, u32)>,
}

/// テクニックとパスの見出し。
struct Heading {
    name: Vec<u8>,
    annotations: Vec<u32>,
    /// パスか状態の数。
    count: u32,
}

fn heading(parser: &mut Parser<'_>, reader: &mut Reader<'_>) -> Result<Heading, Refusal> {
    let name = parser.text(reader.word()?)?;
    let annotation_count = reader.word()?;
    let count = reader.word()?;
    let annotations = parser.annotations(reader, annotation_count)?;
    Ok(Heading { name, annotations, count })
}

pub(super) fn techniques(parser: &mut Parser<'_>, reader: &mut Reader<'_>, count: u32) -> Result<Techniques, Refusal> {
    let mut found = Techniques { list: Vec::new(), states: sake_ordered::BTreeMap::new() };
    for technique in 0..count {
        let Heading { name, annotations, count: pass_count } = heading(parser, reader)?;
        let mut passes = Vec::new();
        for pass in 0..pass_count {
            let Heading { name, annotations, count: state_count } = heading(parser, reader)?;
            let mut states = Vec::new();
            for state in 0..state_count {
                let read = parser.state(reader, Holder::Pass)?;
                if let Some(shader) = parser.shader(&read)? {
                    found.states.insert([technique, pass, state], shader);
                }
                states.push(read);
            }
            passes.push(Pass { name, annotations, states, ..Pass::default() });
        }
        found.list.push(Technique { name, annotations, passes });
    }
    Ok(found)
}

impl Techniques {
    fn pass(&mut self, technique: u32, pass: u32) -> Result<&mut Pass, Refusal> {
        self.list.get_mut(sake_num::host_len(technique)).and_then(|one| one.passes.get_mut(sake_num::host_len(pass))).ok_or(Refusal::Broken)
    }
}

/// 引数の並びと、一番上の引数の番号。
pub(super) struct Parameters<'p> {
    pub(super) all: &'p mut [Parameter],
    pub(super) top: &'p [u32],
}

impl Parameters<'_> {
    /// `name` (NUL で終わる) の引数。シェーダーの状態は `psa[0]` のように要素や欄も指す (guest/d3dxfxmore.golden)。
    fn named(&self, name: &[u8]) -> Result<u32, Refusal> {
        let name = name.split(|byte| *byte == 0).next().absent(Absent::PastEnd, &[]);
        let found = Scope { parameters: self.all, top: self.top }.path(None, name);
        found.ok_or(Refusal::Broken)
    }

    /// サンプラーの引数 (`top` の番号、要素) の状態の出どころを置く。
    fn sampler(&mut self, top: u32, element: u32, state: u32, source: Source) -> Result<(), Refusal> {
        let mut index = *self.top.get(sake_num::host_len(top)).ok_or(Refusal::Broken)?;
        if element != NO_ELEMENT {
            let found = self.all.get(sake_num::host_len(index)).ok_or(Refusal::Broken)?;
            if let Some(&child) = found.children.get(sake_num::host_len(element)) {
                index = child;
            }
        }
        let found = self.all.get_mut(sake_num::host_len(index)).and_then(|one| one.states.get_mut(sake_num::host_len(state))).ok_or(Refusal::Broken)?;
        found.source = source;
        Ok(())
    }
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
pub(super) fn resources<'a>(
    reader: &mut Reader<'a>,
    strings: u32,
    count: u32,
    found: &mut Techniques,
    mut parameters: Parameters<'_>,
) -> Result<(Vec<Compiled>, Objects<'a>), Refusal> {
    let mut objects = sake_ordered::BTreeMap::new();
    for _ in 0..strings {
        let id = reader.word()?;
        objects.insert(id, reader.blob()?);
    }
    let mut shaders = Vec::new();
    let mut set = sake_ordered::BTreeSet::new();
    for _ in 0..count {
        let [technique, pass, element, state, usage] = [reader.word()?, reader.word()?, reader.word()?, reader.word()?, reader.word()?];
        let blob = reader.blob()?;
        let key = [technique, pass, state];
        // シェーダーの状態でない状態の中身は、式 (guest/d3dxfxpass.golden の `<fog>` も式になる)。
        let source = match usage {
            USAGE_DATA if technique != NO_TECHNIQUE && found.states.contains_key(&key) => None,
            USAGE_PARAMETER => Some(Source::Parameter(parameters.named(blob)?)),
            USAGE_DATA | USAGE_EXPRESSION => Some(Source::Expression(blob.to_vec())),
            _ => Some(Source::Selector(blob.to_vec())),
        };
        if technique == NO_TECHNIQUE {
            if let Some(source) = source {
                parameters.sampler(pass, element, state, source)?;
            }
            continue;
        }
        if let Some(source) = source.clone() {
            let found = found.pass(technique, pass)?.states.get_mut(sake_num::host_len(state)).ok_or(Refusal::Broken)?;
            found.source = source;
        }
        let Some((kind, _)) = found.states.get(&key).copied() else { continue };
        let target = found.pass(technique, pass)?;
        let shader = if usage == USAGE_DATA { keep(&mut shaders, kind, blob)? } else { Shader::Computed };
        assign(target, kind, shader);
        set.insert(key);
    }
    // リソースの無い状態は、オブジェクトの中身 (無ければ NULL)。
    for (key, (kind, object)) in &found.states.clone() {
        if set.contains(key) {
            continue;
        }
        let [technique, pass, _] = *key;
        let target = found.pass(technique, pass)?;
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
