//! 今の値を変える関数 (glColor・glNormal・glIndex・glEdgeFlag)。型の違う形は、成分の倍率 ([`Component`]) だけが違う。

use sake_gl::command::Command;
use sake_gl::component::Component;

use crate::win::api::{Api, api};
use crate::win::args::Shade;

use super::commands::{Behind, Do};

/// 今の値を変える関数。
pub static APIS: [Api; 54] = [
    api!(Opengl32, "glColor3b", typed Do(color3::<i8>)),
    api!(Opengl32, "glColor3bv", typed Behind(color3::<i8>)),
    api!(Opengl32, "glColor3d", typed Do(color3::<f64>)),
    api!(Opengl32, "glColor3dv", typed Behind(color3::<f64>)),
    api!(Opengl32, "glColor3f", typed Do(color3::<f32>)),
    api!(Opengl32, "glColor3fv", typed Behind(color3::<f32>)),
    api!(Opengl32, "glColor3i", typed Do(color3::<i32>)),
    api!(Opengl32, "glColor3iv", typed Behind(color3::<i32>)),
    api!(Opengl32, "glColor3s", typed Do(color3::<i16>)),
    api!(Opengl32, "glColor3sv", typed Behind(color3::<i16>)),
    api!(Opengl32, "glColor3ub", typed Do(color3::<u8>)),
    api!(Opengl32, "glColor3ubv", typed Behind(color3::<u8>)),
    api!(Opengl32, "glColor3ui", typed Do(|shade: [Shade; 3]| color3(shade.map(|part| part.0)))),
    api!(Opengl32, "glColor3uiv", typed Behind(color3::<u32>)),
    api!(Opengl32, "glColor3us", typed Do(color3::<u16>)),
    api!(Opengl32, "glColor3usv", typed Behind(color3::<u16>)),
    api!(Opengl32, "glColor4b", typed Do(color4::<i8>)),
    api!(Opengl32, "glColor4bv", typed Behind(color4::<i8>)),
    api!(Opengl32, "glColor4d", typed Do(color4::<f64>)),
    api!(Opengl32, "glColor4dv", typed Behind(color4::<f64>)),
    api!(Opengl32, "glColor4f", typed Do(color4::<f32>)),
    api!(Opengl32, "glColor4fv", typed Behind(color4::<f32>)),
    api!(Opengl32, "glColor4i", typed Do(color4::<i32>)),
    api!(Opengl32, "glColor4iv", typed Behind(color4::<i32>)),
    api!(Opengl32, "glColor4s", typed Do(color4::<i16>)),
    api!(Opengl32, "glColor4sv", typed Behind(color4::<i16>)),
    api!(Opengl32, "glColor4ub", typed Do(color4::<u8>)),
    api!(Opengl32, "glColor4ubv", typed Behind(color4::<u8>)),
    api!(Opengl32, "glColor4ui", typed Do(|shade: [Shade; 4]| color4(shade.map(|part| part.0)))),
    api!(Opengl32, "glColor4uiv", typed Behind(color4::<u32>)),
    api!(Opengl32, "glColor4us", typed Do(color4::<u16>)),
    api!(Opengl32, "glColor4usv", typed Behind(color4::<u16>)),
    api!(Opengl32, "glEdgeFlag", typed Do(|[edge]: [u8; 1]| Command::Edge(edge))),
    api!(Opengl32, "glEdgeFlagv", typed Behind(|[edge]: [u8; 1]| Command::Edge(edge))),
    api!(Opengl32, "glIndexd", typed Do(index::<f64>)),
    api!(Opengl32, "glIndexdv", typed Behind(index::<f64>)),
    api!(Opengl32, "glIndexf", typed Do(index::<f32>)),
    api!(Opengl32, "glIndexfv", typed Behind(index::<f32>)),
    api!(Opengl32, "glIndexi", typed Do(index::<i32>)),
    api!(Opengl32, "glIndexiv", typed Behind(index::<i32>)),
    api!(Opengl32, "glIndexs", typed Do(index::<i16>)),
    api!(Opengl32, "glIndexsv", typed Behind(index::<i16>)),
    api!(Opengl32, "glIndexub", typed Do(index::<u8>)),
    api!(Opengl32, "glIndexubv", typed Behind(index::<u8>)),
    api!(Opengl32, "glNormal3b", typed Do(normal::<i8>)),
    api!(Opengl32, "glNormal3bv", typed Behind(normal::<i8>)),
    api!(Opengl32, "glNormal3d", typed Do(normal::<f64>)),
    api!(Opengl32, "glNormal3dv", typed Behind(normal::<f64>)),
    api!(Opengl32, "glNormal3f", typed Do(normal::<f32>)),
    api!(Opengl32, "glNormal3fv", typed Behind(normal::<f32>)),
    api!(Opengl32, "glNormal3i", typed Do(normal::<i32>)),
    api!(Opengl32, "glNormal3iv", typed Behind(normal::<i32>)),
    api!(Opengl32, "glNormal3s", typed Do(normal::<i16>)),
    api!(Opengl32, "glNormal3sv", typed Behind(normal::<i16>)),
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
