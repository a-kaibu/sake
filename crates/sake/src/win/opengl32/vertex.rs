//! 今の値を変える関数 (glColor・glNormal・glIndex・glEdgeFlag)。型の違う形は、成分の倍率 ([`Component`]) だけが違う。

use sake_gl::command::Command;
use sake_gl::component::Component;

use crate::win::api::{Api, api};

use super::commands::{Behind, Do};

/// 今の値を変える関数。
pub static APIS: [Api; 54] = [
    api!(Opengl32, "glColor3b", Do(|(red, green, blue): (i8, i8, i8)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3bv", Behind(color3::<i8>)),
    api!(Opengl32, "glColor3d", Do(color3::<f64>)),
    api!(Opengl32, "glColor3dv", Behind(color3::<f64>)),
    api!(Opengl32, "glColor3f", Do(|(red, green, blue): (f32, f32, f32)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3fv", Behind(color3::<f32>)),
    api!(Opengl32, "glColor3i", Do(|(red, green, blue): (i32, i32, i32)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3iv", Behind(color3::<i32>)),
    api!(Opengl32, "glColor3s", Do(|(red, green, blue): (i16, i16, i16)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3sv", Behind(color3::<i16>)),
    api!(Opengl32, "glColor3ub", Do(|(red, green, blue): (u8, u8, u8)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3ubv", Behind(color3::<u8>)),
    api!(Opengl32, "glColor3ui", Do(|(red, green, blue): (u32, u32, u32)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3uiv", Behind(color3::<u32>)),
    api!(Opengl32, "glColor3us", Do(|(red, green, blue): (u16, u16, u16)| color3([red, green, blue]))),
    api!(Opengl32, "glColor3usv", Behind(color3::<u16>)),
    api!(Opengl32, "glColor4b", Do(|(red, green, blue, alpha): (i8, i8, i8, i8)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4bv", Behind(color4::<i8>)),
    api!(Opengl32, "glColor4d", Do(color4::<f64>)),
    api!(Opengl32, "glColor4dv", Behind(color4::<f64>)),
    api!(Opengl32, "glColor4f", Do(|(red, green, blue, alpha): (f32, f32, f32, f32)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4fv", Behind(color4::<f32>)),
    api!(Opengl32, "glColor4i", Do(|(red, green, blue, alpha): (i32, i32, i32, i32)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4iv", Behind(color4::<i32>)),
    api!(Opengl32, "glColor4s", Do(|(red, green, blue, alpha): (i16, i16, i16, i16)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4sv", Behind(color4::<i16>)),
    api!(Opengl32, "glColor4ub", Do(|(red, green, blue, alpha): (u8, u8, u8, u8)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4ubv", Behind(color4::<u8>)),
    api!(Opengl32, "glColor4ui", Do(|(red, green, blue, alpha): (u32, u32, u32, u32)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4uiv", Behind(color4::<u32>)),
    api!(Opengl32, "glColor4us", Do(|(red, green, blue, alpha): (u16, u16, u16, u16)| color4([red, green, blue, alpha]))),
    api!(Opengl32, "glColor4usv", Behind(color4::<u16>)),
    api!(Opengl32, "glEdgeFlag", Do(|(edge,): (u8,)| Command::Edge(edge))),
    api!(Opengl32, "glEdgeFlagv", Behind(|[edge]: [u8; 1]| Command::Edge(edge))),
    api!(Opengl32, "glIndexd", Do(index::<f64>)),
    api!(Opengl32, "glIndexdv", Behind(index::<f64>)),
    api!(Opengl32, "glIndexf", Do(|(value,): (f32,)| index([value]))),
    api!(Opengl32, "glIndexfv", Behind(index::<f32>)),
    api!(Opengl32, "glIndexi", Do(|(value,): (i32,)| index([value]))),
    api!(Opengl32, "glIndexiv", Behind(index::<i32>)),
    api!(Opengl32, "glIndexs", Do(|(value,): (i16,)| index([value]))),
    api!(Opengl32, "glIndexsv", Behind(index::<i16>)),
    api!(Opengl32, "glIndexub", Do(|(value,): (u8,)| index([value]))),
    api!(Opengl32, "glIndexubv", Behind(index::<u8>)),
    api!(Opengl32, "glNormal3b", Do(|(x, y, z): (i8, i8, i8)| normal([x, y, z]))),
    api!(Opengl32, "glNormal3bv", Behind(normal::<i8>)),
    api!(Opengl32, "glNormal3d", Do(normal::<f64>)),
    api!(Opengl32, "glNormal3dv", Behind(normal::<f64>)),
    api!(Opengl32, "glNormal3f", Do(|(x, y, z): (f32, f32, f32)| normal([x, y, z]))),
    api!(Opengl32, "glNormal3fv", Behind(normal::<f32>)),
    api!(Opengl32, "glNormal3i", Do(|(x, y, z): (i32, i32, i32)| normal([x, y, z]))),
    api!(Opengl32, "glNormal3iv", Behind(normal::<i32>)),
    api!(Opengl32, "glNormal3s", Do(|(x, y, z): (i16, i16, i16)| normal([x, y, z]))),
    api!(Opengl32, "glNormal3sv", Behind(normal::<i16>)),
];

/// 不透明な色。
///
/// # 契約
/// - 後: 成分に倍率を掛け、アルファが 1 の色 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 3]) -> Command)]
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
#[flux_rs::spec(fn<T>([T; 4]) -> Command)]
fn color4<T: Component>(color: [T; 4]) -> Command {
    Command::Color(color.map(Component::color))
}

/// 法線。
///
/// # 契約
/// - 後: 成分に倍率を掛けた法線 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 3]) -> Command)]
fn normal<T: Component>(normal: [T; 3]) -> Command {
    Command::Normal(normal.map(Component::normal))
}

/// 色の番号。
///
/// # 契約
/// - 後: 同じ値の番号 @test(sake::guests glset::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn<T>([T; 1]) -> Command)]
fn index<T: Component>([value]: [T; 1]) -> Command {
    Command::Index(value.number())
}
