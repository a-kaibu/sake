//! 2.x の関数の ARB と EXT の名前 (guest/gl2alias.golden と guest/gl2later.golden)。

use sake::win::api::{Api, api};
use sake_gl::array;
use sake_gl::array::draw;
use sake_gl::command::calls as attribute;
use sake_gl::framebuffer::calls;
use sake_gl::order::Order;
use sake_gl::order::perform::Issue;
use sake_gl::query::calls as queries;
use sake_gl::shader::calls as shaders;
use sake_gl::shader::uniforms::calls as uniform;
use sake::win::args::GlEnum;
use sake_gl::command::Command;

use super::super::commands::Do;
use super::super::glsl::glsl;
use super::super::view::view;
use super::super::{attributes, uniforms};

/// 別の名前の入口。
pub(super) const ALIASES: [Api; 91] = [
    api!(Opengl32, "glAttachObjectARB", narrow pure(glsl) shaders::attach_shader),
    api!(Opengl32, "glCreateProgramObjectARB", narrow pure(glsl) shaders::create_program),
    api!(Opengl32, "glCreateShaderObjectARB", narrow pure(glsl) shaders::create_shader),
    api!(Opengl32, "glDeleteObjectARB", narrow pure(glsl) shaders::delete_object),
    api!(Opengl32, "glGenerateMipmapEXT", Do(|(target,): (GlEnum,)| Order::Mipmap(target.0))),
    api!(Opengl32, "glFramebufferTextureEXT", narrow pure(view) calls::whole_texture),
    api!(Opengl32, "glGetHandleARB", narrow pure(glsl) shaders::get_handle),
    api!(Opengl32, "glGetInfoLogARB", narrow pure(glsl) shaders::info_log),
    api!(Opengl32, "glGetObjectParameterivARB", narrow pure(glsl) shaders::object_parameter),
    api!(Opengl32, "glUseProgramObjectARB", narrow pure(view) uniform::use_program),
    api!(Opengl32, "glDrawRangeElementsEXT", narrow step(view) Issue<draw::DrawRangeElements>),
    api!(Opengl32, "glBlendColorEXT", Do(Command::BlendColor)),
    api!(Opengl32, "glBlendEquationEXT", Do(|(mode,): (GlEnum,)| Command::BlendEquation(mode.0, mode.0))),
    api!(Opengl32, "glBlendEquationSeparateEXT", Do(|(color, alpha): (GlEnum, GlEnum)| Command::BlendEquation(color.0, alpha.0))),
    api!(Opengl32, "glBlendFuncSeparateEXT", Do(|(source, dest, source_alpha, dest_alpha): (GlEnum, GlEnum, GlEnum, GlEnum)| Command::BlendFuncSeparate([source.0, dest.0, source_alpha.0, dest_alpha.0]))),
    api!(Opengl32, "glIsProgramARB", narrow pure(glsl) shaders::is_program),
    api!(Opengl32, "glShaderSourceARB", narrow pure(glsl) shaders::shader_source),
    api!(Opengl32, "glGetShaderSourceARB", narrow pure(glsl) shaders::get_shader_source),
    api!(Opengl32, "glGetProgramivARB", narrow pure(glsl) shaders::get_program),
    api!(Opengl32, "glLinkProgramARB", narrow pure(glsl) shaders::link_program),
    api!(Opengl32, "glValidateProgramARB", narrow pure(glsl) shaders::validate_program),
    api!(Opengl32, "glGetUniformLocationARB", narrow pure(glsl) shaders::uniform_location),
    api!(Opengl32, "glGetUniformfvARB", narrow pure(glsl) shaders::get_uniform::<f32>),
    api!(Opengl32, "glGetUniformivARB", narrow pure(glsl) shaders::get_uniform::<i32>),
    api!(Opengl32, "glUniform1fARB", Do(uniforms::floats::<1>)),
    api!(Opengl32, "glUniform2fARB", Do(uniforms::floats::<2>)),
    api!(Opengl32, "glUniform3fARB", Do(uniforms::floats::<3>)),
    api!(Opengl32, "glUniform4fARB", Do(uniforms::floats::<4>)),
    api!(Opengl32, "glUniform1fvARB", narrow pure(view) uniform::uniform_floats::<1>),
    api!(Opengl32, "glUniform2fvARB", narrow pure(view) uniform::uniform_floats::<2>),
    api!(Opengl32, "glUniform3fvARB", narrow pure(view) uniform::uniform_floats::<3>),
    api!(Opengl32, "glUniform4fvARB", narrow pure(view) uniform::uniform_floats::<4>),
    api!(Opengl32, "glUniform1iARB", narrow pure(view) uniform::uniform_integer),
    api!(Opengl32, "glUniform1ivARB", narrow pure(view) uniform::uniform_integers::<1>),
    api!(Opengl32, "glUniform2iARB", narrow pure(view) uniform::uniform_integer_pair),
    api!(Opengl32, "glUniform3iARB", narrow pure(view) uniform::uniform_integer_triple),
    api!(Opengl32, "glUniform4iARB", narrow pure(view) uniform::uniform_integer_quad),
    api!(Opengl32, "glUniform2ivARB", narrow pure(view) uniform::uniform_integers::<2>),
    api!(Opengl32, "glUniform3ivARB", narrow pure(view) uniform::uniform_integers::<3>),
    api!(Opengl32, "glUniform4ivARB", narrow pure(view) uniform::uniform_integers::<4>),
    api!(Opengl32, "glUniformMatrix2fvARB", narrow pure(view) uniform::uniform_matrix::<2>),
    api!(Opengl32, "glUniformMatrix3fvARB", narrow pure(view) uniform::uniform_matrix::<3>),
    api!(Opengl32, "glUniformMatrix4fvARB", narrow pure(view) uniform::uniform_matrix::<4>),
    api!(Opengl32, "glCompileShaderARB", narrow pure(glsl) shaders::compile_shader),
    api!(Opengl32, "glBindAttribLocationARB", narrow pure(glsl) shaders::bind_attribute),
    api!(Opengl32, "glGetAttribLocationARB", narrow pure(glsl) shaders::attribute_location),
    api!(Opengl32, "glGetActiveUniformARB", narrow pure(glsl) shaders::active_uniform),
    api!(Opengl32, "glGetActiveAttribARB", narrow pure(glsl) shaders::active_attribute),
    api!(Opengl32, "glVertexAttrib1fARB", Do(attributes::given::<f32, 1>)),
    api!(Opengl32, "glVertexAttrib1fvARB", narrow pure(view) attribute::vertex_attrib::<f32, 1>),
    api!(Opengl32, "glVertexAttrib1dARB", Do(attributes::given::<f64, 1>)),
    api!(Opengl32, "glVertexAttrib1dvARB", narrow pure(view) attribute::vertex_attrib::<f64, 1>),
    api!(Opengl32, "glVertexAttrib1sARB", Do(attributes::given::<i16, 1>)),
    api!(Opengl32, "glVertexAttrib1svARB", narrow pure(view) attribute::vertex_attrib::<i16, 1>),
    api!(Opengl32, "glVertexAttrib2fARB", Do(attributes::given::<f32, 2>)),
    api!(Opengl32, "glVertexAttrib2fvARB", narrow pure(view) attribute::vertex_attrib::<f32, 2>),
    api!(Opengl32, "glVertexAttrib2dARB", Do(attributes::given::<f64, 2>)),
    api!(Opengl32, "glVertexAttrib2dvARB", narrow pure(view) attribute::vertex_attrib::<f64, 2>),
    api!(Opengl32, "glVertexAttrib2sARB", Do(attributes::given::<i16, 2>)),
    api!(Opengl32, "glVertexAttrib2svARB", narrow pure(view) attribute::vertex_attrib::<i16, 2>),
    api!(Opengl32, "glVertexAttrib3fARB", Do(attributes::given::<f32, 3>)),
    api!(Opengl32, "glVertexAttrib3fvARB", narrow pure(view) attribute::vertex_attrib::<f32, 3>),
    api!(Opengl32, "glVertexAttrib3dARB", Do(attributes::given::<f64, 3>)),
    api!(Opengl32, "glVertexAttrib3dvARB", narrow pure(view) attribute::vertex_attrib::<f64, 3>),
    api!(Opengl32, "glVertexAttrib3sARB", Do(attributes::given::<i16, 3>)),
    api!(Opengl32, "glVertexAttrib3svARB", narrow pure(view) attribute::vertex_attrib::<i16, 3>),
    api!(Opengl32, "glVertexAttrib4fARB", Do(attributes::given::<f32, 4>)),
    api!(Opengl32, "glVertexAttrib4fvARB", narrow pure(view) attribute::vertex_attrib::<f32, 4>),
    api!(Opengl32, "glVertexAttrib4dARB", Do(attributes::given::<f64, 4>)),
    api!(Opengl32, "glVertexAttrib4dvARB", narrow pure(view) attribute::vertex_attrib::<f64, 4>),
    api!(Opengl32, "glVertexAttrib4sARB", Do(attributes::given::<i16, 4>)),
    api!(Opengl32, "glVertexAttrib4svARB", narrow pure(view) attribute::vertex_attrib::<i16, 4>),
    api!(Opengl32, "glVertexAttrib4bvARB", narrow pure(view) attribute::vertex_attrib::<i8, 4>),
    api!(Opengl32, "glVertexAttrib4ivARB", narrow pure(view) attribute::vertex_attrib::<i32, 4>),
    api!(Opengl32, "glVertexAttrib4ubvARB", narrow pure(view) attribute::vertex_attrib::<u8, 4>),
    api!(Opengl32, "glVertexAttrib4uivARB", narrow pure(view) attribute::vertex_attrib::<u32, 4>),
    api!(Opengl32, "glVertexAttrib4usvARB", narrow pure(view) attribute::vertex_attrib::<u16, 4>),
    api!(Opengl32, "glVertexAttrib4NubARB", Do(attributes::scaled::<u8, 4>)),
    api!(Opengl32, "glVertexAttrib4NbvARB", narrow pure(view) attribute::vertex_attrib_scaled::<i8, 4>),
    api!(Opengl32, "glVertexAttrib4NsvARB", narrow pure(view) attribute::vertex_attrib_scaled::<i16, 4>),
    api!(Opengl32, "glVertexAttrib4NivARB", narrow pure(view) attribute::vertex_attrib_scaled::<i32, 4>),
    api!(Opengl32, "glVertexAttrib4NubvARB", narrow pure(view) attribute::vertex_attrib_scaled::<u8, 4>),
    api!(Opengl32, "glVertexAttrib4NusvARB", narrow pure(view) attribute::vertex_attrib_scaled::<u16, 4>),
    api!(Opengl32, "glVertexAttrib4NuivARB", narrow pure(view) attribute::vertex_attrib_scaled::<u32, 4>),
    api!(Opengl32, "glDisableVertexAttribArrayARB", narrow pure(view) array::calls::disable_vertex_attrib_array),
    api!(Opengl32, "glEnableVertexAttribArrayARB", narrow pure(view) array::calls::enable_vertex_attrib_array),
    api!(Opengl32, "glVertexAttribPointerARB", narrow pure(view) array::calls::vertex_attrib_pointer),
    api!(Opengl32, "glGetVertexAttribdvARB", narrow pure(view) queries::get_vertex_attrib::<f64>),
    api!(Opengl32, "glGetVertexAttribfvARB", narrow pure(view) queries::get_vertex_attrib::<f32>),
    api!(Opengl32, "glGetVertexAttribivARB", narrow pure(view) queries::get_vertex_attrib::<i32>),
    api!(Opengl32, "glGetVertexAttribPointervARB", narrow pure(view) queries::get_vertex_attrib_pointer),
];
