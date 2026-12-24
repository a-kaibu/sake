//! 今の値を変える関数 (glColor・glNormal・glIndex・glEdgeFlag)。型の違う形は、成分の倍率 ([`Component`]) だけが違う。

use sake_gl::command::Command;
use sake_gl::component::Component;

use crate::win::api::{Api, api};
use crate::win::args::Shade;

use super::commands::{Behind, Do};

/// 今の値を変える関数。
pub static APIS: [Api; 54] = [
    api!(Opengl32, "glColor3b", Do(color3::<i8>)),
    api!(Opengl32, "glColor3bv", Behind(color3::<i8>)),
    api!(Opengl32, "glColor3d", Do(color3::<f64>)),
    api!(Opengl32, "glColor3dv", Behind(color3::<f64>)),
    api!(Opengl32, "glColor3f", Do(color3::<f32>)),
    api!(Opengl32, "glColor3fv", Behind(color3::<f32>)),
    api!(Opengl32, "glColor3i", Do(color3::<i32>)),
    api!(Opengl32, "glColor3iv", Behind(color3::<i32>)),
    api!(Opengl32, "glColor3s", Do(color3::<i16>)),
    api!(Opengl32, "glColor3sv", Behind(color3::<i16>)),
    api!(Opengl32, "glColor3ub", Do(color3::<u8>)),
    api!(Opengl32, "glColor3ubv", Behind(color3::<u8>)),
    api!(Opengl32, "glColor3ui", Do(|shade: [Shade; 3]| color3(shade.map(|part| part.0)))),
    api!(Opengl32, "glColor3uiv", Behind(color3::<u32>)),
    api!(Opengl32, "glColor3us", Do(color3::<u16>)),
    api!(Opengl32, "glColor3usv", Behind(color3::<u16>)),
    api!(Opengl32, "glColor4b", Do(color4::<i8>)),
    api!(Opengl32, "glColor4bv", Behind(color4::<i8>)),
    api!(Opengl32, "glColor4d", Do(color4::<f64>)),
    api!(Opengl32, "glColor4dv", Behind(color4::<f64>)),
    api!(Opengl32, "glColor4f", Do(color4::<f32>)),
    api!(Opengl32, "glColor4fv", Behind(color4::<f32>)),
    api!(Opengl32, "glColor4i", Do(color4::<i32>)),
    api!(Opengl32, "glColor4iv", Behind(color4::<i32>)),
    api!(Opengl32, "glColor4s", Do(color4::<i16>)),
    api!(Opengl32, "glColor4sv", Behind(color4::<i16>)),
    api!(Opengl32, "glColor4ub", Do(color4::<u8>)),
    api!(Opengl32, "glColor4ubv", Behind(color4::<u8>)),
    api!(Opengl32, "glColor4ui", Do(|shade: [Shade; 4]| color4(shade.map(|part| part.0)))),
    api!(Opengl32, "glColor4uiv", Behind(color4::<u32>)),
    api!(Opengl32, "glColor4us", Do(color4::<u16>)),
    api!(Opengl32, "glColor4usv", Behind(color4::<u16>)),
    api!(Opengl32, "glEdgeFlag", Do(|[edge]: [u8; 1]| Command::Edge(edge))),
    api!(Opengl32, "glEdgeFlagv", Behind(|[edge]: [u8; 1]| Command::Edge(edge))),
    api!(Opengl32, "glIndexd", Do(index::<f64>)),
    api!(Opengl32, "glIndexdv", Behind(index::<f64>)),
    api!(Opengl32, "glIndexf", Do(index::<f32>)),
    api!(Opengl32, "glIndexfv", Behind(index::<f32>)),
    api!(Opengl32, "glIndexi", Do(index::<i32>)),
    api!(Opengl32, "glIndexiv", Behind(index::<i32>)),
    api!(Opengl32, "glIndexs", Do(index::<i16>)),
    api!(Opengl32, "glIndexsv", Behind(index::<i16>)),
    api!(Opengl32, "glIndexub", Do(index::<u8>)),
    api!(Opengl32, "glIndexubv", Behind(index::<u8>)),
    api!(Opengl32, "glNormal3b", Do(normal::<i8>)),
    api!(Opengl32, "glNormal3bv", Behind(normal::<i8>)),
    api!(Opengl32, "glNormal3d", Do(normal::<f64>)),
    api!(Opengl32, "glNormal3dv", Behind(normal::<f64>)),
    api!(Opengl32, "glNormal3f", Do(normal::<f32>)),
    api!(Opengl32, "glNormal3fv", Behind(normal::<f32>)),
    api!(Opengl32, "glNormal3i", Do(normal::<i32>)),
    api!(Opengl32, "glNormal3iv", Behind(normal::<i32>)),
    api!(Opengl32, "glNormal3s", Do(normal::<i16>)),
    api!(Opengl32, "glNormal3sv", Behind(normal::<i16>)),
];

/// 不透明な色。
///
/// # 契約
/// - 後: 成分に倍率を掛け、アルファが 1 の色 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn color3<T: Component>(color: [T; 3]) -> Command {
    let [red, green, blue] = color.map(Component::color);
    Command::Color([red, green, blue, 1.0])
}

/// 色。
///
/// # 契約
/// - 後: 成分に倍率を掛けた色 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn color4<T: Component>(color: [T; 4]) -> Command {
    Command::Color(color.map(Component::color))
}

/// 法線。
///
/// # 契約
/// - 後: 成分に倍率を掛けた法線 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn normal<T: Component>(normal: [T; 3]) -> Command {
    Command::Normal(normal.map(Component::normal))
}

/// 色の番号。
///
/// # 契約
/// - 後: 同じ値の番号 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
fn index<T: Component>([value]: [T; 1]) -> Command {
    Command::Index(value.number())
}
