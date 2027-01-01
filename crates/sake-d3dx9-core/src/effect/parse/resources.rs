//! テクニックとパス、リソース (シェーダーのコード) の並びの読み方。

use sake_num::{Absent, OrAbsent as _};

use super::{CLASS_OBJECT, Holder, PIXEL_SHADER, Parser, Reader, Refusal, VERTEX_SHADER};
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
    pub(super) values: &'p [u32],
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

/// 読んだシェーダーと、オブジェクトの番号ごとの中身と、シェーダーの引数が指すシェーダー。
pub(super) struct Resources<'a> {
    pub(super) shaders: Vec<Compiled>,
    /// [`Compiled`] の番号を、装置に作らせる順に並べたもの。
    pub(super) creation: Vec<u32>,
    pub(super) objects: Objects<'a>,
    /// (引数の番号, [`Compiled`] の番号)、引数の番号の順。
    pub(super) bound: Vec<(u32, u32)>,
}

impl Parameters<'_> {
    /// オブジェクトの番号ごとの、シェーダーの型 (シェーダーの引数とパスの状態が指すもの)。
    fn shader_kinds(&self, states: &Techniques) -> sake_ordered::BTreeMap<u32, u32> {
        let mut kinds: sake_ordered::BTreeMap<u32, u32> = states.states.values().map(|&(kind, object)| (object, kind)).collect();
        for parameter in self.all.iter() {
            if let Some(object) = self.shader_object(parameter) {
                kinds.insert(object, parameter.kind);
            }
        }
        kinds
    }

    /// シェーダー一つの引数が指すオブジェクトの番号。
    fn shader_object(&self, parameter: &Parameter) -> Option<u32> {
        let shader = parameter.class == CLASS_OBJECT && (parameter.kind == PIXEL_SHADER || parameter.kind == VERTEX_SHADER) && parameter.elements == 0;
        shader.then(|| self.values.get(sake_num::host_len(parameter.at)).copied()).flatten()
    }
}

/// オブジェクトの番号ごとの中身。
pub(super) type Objects<'a> = sake_ordered::BTreeMap<u32, &'a [u8]>;

/// リソースの並びを読み、シェーダーの状態の中身を決める。
///
/// 装置に作らせる順は、オブジェクトの並びのシェーダー、その後にリソースのシェーダー。読み戻しと Release の順は、
/// シェーダーの引数が指すもの (引数の順)、その後に残り (guest/d3dxfxmore.golden)。
pub(super) fn resources<'a>(
    reader: &mut Reader<'a>,
    strings: u32,
    count: u32,
    found: &mut Techniques,
    mut parameters: Parameters<'_>,
) -> Result<Resources<'a>, Refusal> {
    let kinds = parameters.shader_kinds(found);
    let mut objects = sake_ordered::BTreeMap::new();
    let mut shaders = Vec::new();
    let mut made = sake_ordered::BTreeMap::new();
    for _ in 0..strings {
        let id = reader.word()?;
        let blob = reader.blob()?;
        objects.insert(id, blob);
        if let Some(&kind) = kinds.get(&id) {
            made.insert(id, keep(&mut shaders, kind, blob)?);
        }
    }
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
        let shader = match source {
            None => keep(&mut shaders, kind, blob)?,
            Some(Source::Parameter(named)) => match parameters.all.get(sake_num::host_len(named)).and_then(|one| parameters.shader_object(one)) {
                Some(object) => made.get(&object).cloned().absent(Absent::NotFound, Shader::Null),
                None => Shader::Computed,
            },
            Some(_) => Shader::Computed,
        };
        assign(found.pass(technique, pass)?, kind, shader);
        set.insert(key);
    }
    // リソースの無い状態は、オブジェクトの中身 (無ければ NULL)。
    for (key, (kind, object)) in &found.states.clone() {
        if set.contains(key) {
            continue;
        }
        let [technique, pass, _] = *key;
        assign(found.pass(technique, pass)?, *kind, made.get(object).cloned().absent(Absent::NotFound, Shader::Null));
    }
    let bound = (0..).zip(parameters.all.iter()).filter_map(|(index, parameter)| match made.get(&parameters.shader_object(parameter)?) {
        Some(Shader::Code(shader)) => Some((index, *shader)),
        _ => None,
    });
    let bound: Vec<(u32, u32)> = bound.collect();
    order(shaders, bound, found).map(|(shaders, creation, bound)| Resources { shaders, creation, objects, bound })
}

/// 作った順の `shaders` を読み戻しの順に並べ替え、番号を指すもの全てを書き直す。返す二つ目は作る順。
fn order(shaders: Vec<Compiled>, bound: Vec<(u32, u32)>, found: &mut Techniques) -> Result<(Vec<Compiled>, Vec<u32>, Vec<(u32, u32)>), Refusal> {
    let count = sake_num::len32(shaders.len()).ok_or(Refusal::Broken)?;
    let mut taken = sake_ordered::BTreeSet::new();
    let queried: Vec<u32> = bound.iter().map(|&(_, shader)| shader).chain(0..count).filter(|shader| taken.insert(*shader)).collect();
    let mut moved = sake_ordered::BTreeMap::new();
    for (to, from) in (0..).zip(&queried) {
        moved.insert(*from, to);
    }
    let renamed = |from: u32| moved.get(&from).copied().ok_or(Refusal::Broken);
    for shader in found.list.iter_mut().flat_map(|technique| &mut technique.passes).flat_map(|pass| [&mut pass.vertex, &mut pass.pixel]) {
        if let Shader::Code(number) = shader {
            *number = renamed(*number)?;
        }
    }
    let bound = bound.iter().map(|&(parameter, shader)| renamed(shader).map(|shader| (parameter, shader))).collect::<Result<_, _>>()?;
    let creation = (0..count).map(renamed).collect::<Result<_, _>>()?;
    let mut kept: Vec<Option<Compiled>> = shaders.into_iter().map(Some).collect();
    let shaders = queried.iter().map(|&from| kept.get_mut(sake_num::host_len(from)).and_then(Option::take).ok_or(Refusal::Broken)).collect::<Result<_, _>>()?;
    Ok((shaders, creation, bound))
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
