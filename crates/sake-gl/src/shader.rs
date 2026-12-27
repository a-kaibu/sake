//! シェーダーとプログラム (GL 2.0)。名前は二つで一つの並びから取る。コンパイルとリンクは [`sake_glsl`] で読み、
//! シェーダーはソースの文字を、リンクしたプログラムは実行する命令を持つ。測ったことは guest/gl2program.golden。

use std::rc::Rc;

use sake_glsl::{Built, Refused, Stage, link, read};
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::error::GlError;
use crate::state::MOST_ATTRIBUTES;

mod attributes;
pub mod calls;
mod places;
pub mod uniforms;

/// GL_FRAGMENT_SHADER。
const FRAGMENT_SHADER: u32 = 0x8b30;
/// GL_VERTEX_SHADER。
const VERTEX_SHADER: u32 = 0x8b31;

/// シェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Shader {
    /// 段の語。
    pub(crate) word: u32,
    /// 渡されたソース。
    pub(crate) source: Vec<u8>,
    /// コンパイルに成功したときのソース。
    pub(crate) compiled: Option<Vec<u8>>,
    /// 消すように言われたが、プログラムに付いている。
    pub(crate) doomed: bool,
}

/// リンクに成功した成果。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Stages {
    /// 頂点と画素の両方の段を持つ組の、実行する命令。片方だけの組と、翻訳器が受けない組には無い。
    pub(crate) built: Option<Rc<Built>>,
    /// 一様変数の定数のレジスタ。固定の行列の所は描くときに入れる。
    pub(crate) values: Vec<[u32; 4]>,
    /// 頂点の入力の属性の場所。`built` の属性の順。
    pub(crate) locations: Vec<Option<u32>>,
}

/// プログラム。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Program {
    /// 付けたシェーダーの名前。付けた順。
    pub(crate) attached: Vec<u32>,
    /// 最後のリンクの成果。失敗か、まだなら無い。
    pub(crate) linked: Option<Stages>,
    /// glValidateProgram の答え。
    pub(crate) validated: bool,
    /// 消すように言われたが、使っている文脈がある。
    pub(crate) doomed: bool,
    /// このプログラムを使っている文脈の数。
    pub(crate) users: u32,
    /// glBindAttribLocation で決めた属性の場所。次のリンクから使う。
    pub(crate) bindings: BTreeMap<Vec<u8>, u32>,
}

/// 名前の指すもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Object {
    /// シェーダー。
    Shader(Shader),
    /// プログラム。
    Program(Program),
}

/// コンパイルの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compiled {
    /// 成否が決まった。
    Answered,
    /// 読める書き方の外で、実機の成否を答えられない。
    Unread,
}

/// 組の共にするシェーダーとプログラム。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Shaders {
    /// 名前ごとのもの。
    objects: Box<BTreeMap<u32, Object>>,
}

/// 段の語の段。
const fn stage(word: u32) -> Stage {
    if word == VERTEX_SHADER { Stage::Vertex } else { Stage::Fragment }
}

impl Shaders {
    /// 使っていない一番小さい名前に `object` を置く。
    fn place(&mut self, object: Object) -> u32 {
        let mut name = 1_u32;
        while self.objects.contains_key(&name) {
            name = name.saturating_add(1);
        }
        self.objects.insert(name, object);
        name
    }

    /// シェーダーを作る (glCreateShader)。
    pub(crate) fn shader_made(&mut self, word: u32) -> Result<u32, GlError> {
        if word != VERTEX_SHADER && word != FRAGMENT_SHADER {
            return Err(GlError::InvalidEnum);
        }
        Ok(self.place(Object::Shader(Shader { word, source: Vec::new(), compiled: None, doomed: false })))
    }

    /// プログラムを作る (glCreateProgram)。
    pub(crate) fn program_made(&mut self) -> u32 {
        self.place(Object::Program(Program::default()))
    }

    /// シェーダーの名前のもの。無い名前は GL_INVALID_VALUE、プログラムは GL_INVALID_OPERATION。
    pub(crate) fn shader(&mut self, name: u32) -> Result<&mut Shader, GlError> {
        match self.objects.get_mut(&name) {
            Some(Object::Shader(shader)) => Ok(shader),
            Some(Object::Program(_)) => Err(GlError::InvalidOperation),
            None => Err(GlError::InvalidValue),
        }
    }

    /// プログラムの名前のもの。無い名前は GL_INVALID_VALUE、シェーダーは GL_INVALID_OPERATION。
    pub(crate) fn program(&mut self, name: u32) -> Result<&mut Program, GlError> {
        match self.objects.get_mut(&name) {
            Some(Object::Program(program)) => Ok(program),
            Some(Object::Shader(_)) => Err(GlError::InvalidOperation),
            None => Err(GlError::InvalidValue),
        }
    }

    /// 名前がシェーダーか。
    pub(crate) fn is_shader(&self, name: u32) -> bool {
        matches!(self.objects.get(&name), Some(Object::Shader(_)))
    }

    /// 名前がプログラムか。
    pub(crate) fn is_program(&self, name: u32) -> bool {
        matches!(self.objects.get(&name), Some(Object::Program(_)))
    }

    /// コンパイルする (glCompileShader)。空のソースは失敗する。
    pub(crate) fn compile(&mut self, name: u32) -> Result<Compiled, GlError> {
        let shader = self.shader(name)?;
        shader.compiled = None;
        if shader.source.is_empty() {
            return Ok(Compiled::Answered);
        }
        match read(stage(shader.word), &shader.source) {
            Ok(_) => {
                shader.compiled = Some(shader.source.clone());
                Ok(Compiled::Answered)
            }
            Err(Refused::Invalid) => Ok(Compiled::Answered),
            Err(Refused::Directive | Refused::Version | Refused::Syntax | Refused::Name | Refused::Type | Refused::Mismatch | Refused::Translation) => Ok(Compiled::Unread),
        }
    }

    /// 付けたシェーダーを組にする。できなければ無い。
    fn stages(&self, attached: &[u32], bindings: &BTreeMap<Vec<u8>, u32>) -> Option<Stages> {
        let (mut vertex, mut fragment) = (None, None);
        for name in attached {
            let Some(Object::Shader(shader)) = self.objects.get(name) else { return None };
            let held = if shader.word == VERTEX_SHADER { &mut vertex } else { &mut fragment };
            if held.is_some() {
                return None;
            }
            *held = Some(shader.compiled.as_deref()?);
        }
        let (Some(vertex), Some(fragment)) = (vertex, fragment) else { return Some(Stages::default()) };
        let vertex = read(Stage::Vertex, vertex).ok()?;
        let fragment = read(Stage::Fragment, fragment).ok()?;
        match link(&vertex, &fragment).ok()?.build() {
            Ok(built) => {
                let count = built.uniforms.iter().fold(0_usize, |sum, uniform| sum.saturating_add(uniform.registers()));
                let locations = attributes::located(&built.attributes, bindings, built.positioned)?;
                Some(Stages { built: Some(Rc::new(built)), values: vec![[0; 4]; count], locations })
            }
            Err(Refused::Directive | Refused::Version | Refused::Syntax | Refused::Name | Refused::Type | Refused::Mismatch | Refused::Translation | Refused::Invalid) => Some(Stages::default()),
        }
    }

    /// プログラム `name` の実行する命令と、一様変数の値。
    pub(crate) fn built(&self, name: u32) -> Option<(&Built, &[[u32; 4]])> {
        match self.objects.get(&name) {
            Some(Object::Program(program)) => {
                let linked = program.linked.as_ref()?;
                Some((linked.built.as_deref()?, &linked.values))
            }
            Some(Object::Shader(_)) | None => None,
        }
    }

    /// プログラム `name` の属性の場所。
    pub(crate) fn locations(&self, name: u32) -> &[Option<u32>] {
        match self.objects.get(&name) {
            Some(Object::Program(Program { linked: Some(linked), .. })) => &linked.locations,
            Some(Object::Program(_) | Object::Shader(_)) | None => &[],
        }
    }

    /// 属性 `attribute` の場所を決める (glBindAttribLocation)。
    pub(crate) fn bind_attribute(&mut self, program: u32, index: u32, attribute: &[u8]) -> Result<(), GlError> {
        if index >= MOST_ATTRIBUTES {
            return Err(GlError::InvalidValue);
        }
        let program = self.program(program)?;
        if attribute.starts_with(b"gl_") {
            return Err(GlError::InvalidOperation);
        }
        program.bindings.insert(attribute.to_vec(), index);
        Ok(())
    }

    /// 属性 `attribute` の場所 (glGetAttribLocation)。無い名前と組み込みの名前は `None`。リンクしていなければ誤り。
    pub(crate) fn attribute_location(&mut self, program: u32, attribute: &[u8]) -> Result<Option<u32>, GlError> {
        let linked = self.program(program)?.linked.as_ref().ok_or(GlError::InvalidOperation)?;
        let Some(built) = linked.built.as_deref() else { return Ok(None) };
        Ok(built.attributes.iter().zip(&linked.locations).find(|(name, _)| name.as_slice() == attribute).and_then(|(_, location)| *location))
    }

    /// リンクする (glLinkProgram)。
    pub(crate) fn link_up(&mut self, name: u32) -> Result<(), GlError> {
        let program = self.program(name)?;
        let (attached, bindings) = (program.attached.clone(), program.bindings.clone());
        let linked = self.stages(&attached, &bindings);
        self.program(name)?.linked = linked;
        Ok(())
    }

    /// シェーダーを付ける (glAttachShader)。
    pub(crate) fn attach(&mut self, program: u32, shader: u32) -> Result<(), GlError> {
        self.program(program)?;
        self.shader(shader)?;
        let attached = &mut self.program(program)?.attached;
        if attached.contains(&shader) {
            return Err(GlError::InvalidOperation);
        }
        attached.push(shader);
        Ok(())
    }

    /// シェーダーを外す (glDetachShader)。
    pub(crate) fn detach(&mut self, program: u32, shader: u32) -> Result<(), GlError> {
        self.program(program)?;
        self.shader(shader)?;
        let attached = &mut self.program(program)?.attached;
        let at = attached.iter().position(|&held| held == shader).ok_or(GlError::InvalidOperation)?;
        attached.remove(at);
        self.sweep();
        Ok(())
    }

    /// シェーダーを消す (glDeleteShader)。0 は何もしない。
    pub(crate) fn delete_shader(&mut self, name: u32) -> Result<(), GlError> {
        if name != 0 {
            self.shader(name)?.doomed = true;
            self.sweep();
        }
        Ok(())
    }

    /// プログラムを消す (glDeleteProgram)。0 は何もしない。
    pub(crate) fn delete_program(&mut self, name: u32) -> Result<(), GlError> {
        if name != 0 {
            self.program(name)?.doomed = true;
            self.sweep();
        }
        Ok(())
    }

    /// 使うプログラムを `from` から `to` に変える (glUseProgram)。`to` の 0 は使わない。
    pub(crate) fn switch(&mut self, from: u32, to: u32) -> Result<(), GlError> {
        if to != 0 {
            let program = self.program(to)?;
            if program.linked.is_none() {
                return Err(GlError::InvalidOperation);
            }
            program.users = program.users.saturating_add(1);
        }
        self.release(from);
        Ok(())
    }

    /// 文脈がプログラム `name` を使うのをやめる。
    pub(crate) fn release(&mut self, name: u32) {
        if let Ok(program) = self.program(name) {
            program.users = program.users.saturating_sub(1);
            self.sweep();
        }
    }

    /// 消すように言われて、誰も使わないものを消す。
    fn sweep(&mut self) {
        let mut kept = Vec::new();
        let mut gone = Vec::new();
        for (&name, object) in self.objects.iter() {
            if let Object::Program(program) = object {
                if program.doomed && program.users == 0 {
                    gone.push(name);
                } else {
                    kept.extend_from_slice(&program.attached);
                }
            }
        }
        for (&name, object) in self.objects.iter() {
            if let Object::Shader(shader) = object
                && shader.doomed
                && !kept.contains(&name)
            {
                gone.push(name);
            }
        }
        for name in gone {
            self.objects.remove(&name);
        }
    }
}
