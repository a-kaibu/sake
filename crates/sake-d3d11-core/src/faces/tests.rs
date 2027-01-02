//! QueryInterface の答えの性質。COM の決まり (派生の面に答えれば、元の面にも同じ番地で答える) を、全ての形で確かめる。

use super::{Face, Iid, Shape};
use crate::dxbc::Stage;
use crate::states::Class;
use crate::view::Role;

/// 全ての形。
fn shapes() -> Vec<Shape> {
    let mut all = vec![
        Shape::Factory, Shape::Factory1, Shape::Adapter, Shape::Output, Shape::SwapChain, Shape::Device { ten: false, multithread: false }, Shape::Device { ten: true, multithread: true }, Shape::Context { multithread: false }, Shape::Context { multithread: true }, Shape::Buffer { structured: false }, Shape::Buffer { structured: true }, Shape::Line,
        Shape::Lines, Shape::Plane, Shape::Planes, Shape::Volume, Shape::Query { predicate: false, legacy: true }, Shape::Query { predicate: true, legacy: true }, Shape::Layout,
    ];
    for role in [Role::Shader, Role::Target, Role::Depth, Role::Unordered] {
        all.extend([Shape::View(role, false), Shape::View(role, true)]);
    }
    all.extend([Class::Blend, Class::Depth, Class::Raster, Class::Sampler].map(Shape::State));
    all.extend([Stage::Vertex, Stage::Pixel, Stage::Geometry, Stage::Hull, Stage::Domain, Stage::Compute].map(Shape::Shader));
    all
}

/// 派生のインターフェイスと、その元。
const BASES: [(Iid, Iid); 55] = [
    (Iid::DxgiFactory3, Iid::DxgiFactory2),
    (Iid::DxgiFactory4, Iid::DxgiFactory3),
    (Iid::DxgiFactory5, Iid::DxgiFactory4),
    (Iid::DxgiFactory6, Iid::DxgiFactory5),
    (Iid::DxgiAdapter3, Iid::DxgiAdapter2),
    (Iid::DxgiAdapter4, Iid::DxgiAdapter3),
    (Iid::Device10_1, Iid::Device10),
    (Iid::DxgiDeviceSubObject, Iid::DxgiObject),
    (Iid::DxgiFactory, Iid::DxgiObject),
    (Iid::DxgiFactory1, Iid::DxgiFactory),
    (Iid::DxgiAdapter, Iid::DxgiObject),
    (Iid::DxgiAdapter1, Iid::DxgiAdapter),
    (Iid::DxgiAdapter2, Iid::DxgiAdapter1),
    (Iid::DxgiOutput, Iid::DxgiObject),
    (Iid::DxgiSwapChain, Iid::DxgiDeviceSubObject),
    (Iid::DxgiSwapChain1, Iid::DxgiSwapChain),
    (Iid::DxgiSwapChain2, Iid::DxgiSwapChain1),
    (Iid::DxgiSwapChain3, Iid::DxgiSwapChain2),
    (Iid::DxgiDevice, Iid::DxgiObject),
    (Iid::DxgiDevice1, Iid::DxgiDevice),
    (Iid::DxgiDevice2, Iid::DxgiDevice1),
    (Iid::DxgiDevice3, Iid::DxgiDevice2),
    (Iid::DxgiResource, Iid::DxgiDeviceSubObject),
    (Iid::DxgiResource1, Iid::DxgiResource),
    (Iid::DxgiSurface1, Iid::DxgiSurface),
    (Iid::DxgiSurface2, Iid::DxgiSurface1),
    (Iid::Device1, Iid::Device),
    (Iid::Device2, Iid::Device1),
    (Iid::Device3, Iid::Device2),
    (Iid::DeviceContext, Iid::DeviceChild),
    (Iid::DeviceContext1, Iid::DeviceContext),
    (Iid::DeviceContext2, Iid::DeviceContext1),
    (Iid::Resource, Iid::DeviceChild),
    (Iid::Buffer, Iid::Resource),
    (Iid::Texture1D, Iid::Resource),
    (Iid::Texture2D, Iid::Resource),
    (Iid::Texture3D, Iid::Resource),
    (Iid::View, Iid::DeviceChild),
    (Iid::ShaderResourceView, Iid::View),
    (Iid::RenderTargetView, Iid::View),
    (Iid::DepthStencilView, Iid::View),
    (Iid::UnorderedAccessView, Iid::View),
    (Iid::BlendState1, Iid::BlendState),
    (Iid::RasterizerState1, Iid::RasterizerState),
    (Iid::RasterizerState2, Iid::RasterizerState1),
    (Iid::Asynchronous, Iid::DeviceChild),
    (Iid::Query, Iid::Asynchronous),
    (Iid::Predicate, Iid::Query),
    (Iid::VertexShader, Iid::DeviceChild),
    (Iid::PixelShader, Iid::DeviceChild),
    (Iid::GeometryShader, Iid::DeviceChild),
    (Iid::ComputeShader, Iid::DeviceChild),
    (Iid::SamplerState, Iid::DeviceChild),
    (Iid::DepthStencilState, Iid::DeviceChild),
    (Iid::InputLayout, Iid::DeviceChild),
];

/// 派生の面に答える形は、元の面にも同じ面で答える。それぞれの派生に答える形が、少なくとも一つある。
#[test]
fn a_derived_interface_brings_its_bases() {
    for (derived, base) in BASES {
        let mut answered = false;
        for shape in shapes() {
            if let Some(face) = shape.answer(derived) {
                assert_eq!(shape.answer(base), Some(face), "{shape:?} の {derived:?} と {base:?}");
                answered = true;
            }
        }
        assert!(answered, "{derived:?} に答える形が無い");
    }
}

/// CreateDXGIFactory の工場は、IDXGIFactory2 に答えても IDXGIFactory1 に答えない (guest/dxgifirst.golden)。
#[test]
fn the_old_factory_hides_one_version() {
    let answers = |shape: Shape| [Iid::DxgiFactory, Iid::DxgiFactory1, Iid::DxgiFactory2].map(|iid| shape.answer(iid).is_some());
    assert_eq!([answers(Shape::Factory), answers(Shape::Factory1)], [[true, false, true], [true; 3]]);
}

/// 一つの面だけの形は、IDXGISurface にも答える。並びと 3D は答えない。
#[test]
fn only_single_surfaces_are_surfaces() {
    let surfaces: Vec<Shape> = shapes().into_iter().filter(|shape| shape.answer(Iid::DxgiSurface2) == Some(Face::DxgiSurface)).collect();
    assert_eq!(surfaces, [Shape::Buffer { structured: false }, Shape::Buffer { structured: true }, Shape::Line, Shape::Plane]);
}

/// ID3D11Query1 は ID3D11Query から派生するが、条件にも使える問い合わせだけは別の番地の面で答える (guest/d3d11later.golden)。
#[test]
fn a_predicate_answers_the_later_query_apart() {
    let answers = |predicate| [Iid::Query, Iid::Query1].map(|iid| Shape::Query { predicate, legacy: true }.answer(iid));
    assert_eq!(answers(false), [Some(Face::Main); 2]);
    assert_eq!(answers(true), [Some(Face::Main), Some(Face::Query1)]);
}

/// ID3D10Device は D3D10 の装置だけが、ID3D10Multithread は守りのある装置と文脈だけが答える。
#[test]
fn only_their_devices_answer_the_direct3d_10_interfaces() {
    for shape in shapes() {
        let ten = matches!(shape, Shape::Device { ten: true, .. });
        let guarded = matches!(shape, Shape::Device { multithread: true, .. } | Shape::Context { multithread: true });
        assert_eq!(shape.answer(Iid::Device10) == Some(Face::Device10), ten, "{shape:?}");
        assert_eq!(shape.answer(Iid::Multithread) == Some(Face::Multithread), guarded, "{shape:?}");
    }
}

/// D3D11 で作った資源も D3D10 の面に答える (guest/d3d10lim.golden)。構造の並びのバッファは答えず、他の子はまだ面が無い。
#[test]
fn resources_answer_direct3d_10_and_other_children_are_not_ported() {
    for (shape, iid, face) in [
        (Shape::Buffer { structured: false }, Iid::D3d10Buffer, Face::D3d10Buffer),
        (Shape::Lines, Iid::Texture1D10, Face::D3d10Line),
        (Shape::Planes, Iid::Texture2D10, Face::D3d10Plane),
        (Shape::Volume, Iid::Texture3D10, Face::D3d10Volume),
    ] {
        assert_eq!([iid, Iid::Resource10, Iid::DeviceChild10].map(|iid| shape.answer(iid)), [Some(face); 3], "{shape:?}");
    }
    assert_eq!(Shape::Buffer { structured: true }.answer(Iid::D3d10Buffer), None);
    let view = Shape::View(Role::Shader, true);
    assert_eq!([Iid::View10, Iid::DeviceChild10, Iid::ShaderResourceView10, Iid::ShaderResourceView10_1].map(|iid| view.answer(iid)), [Some(Face::D3d10ShaderView); 4]);
    assert_eq!(Shape::View(Role::Shader, false).answer(Iid::View10), None);
    assert!(Shape::Shader(Stage::Hull).unported(Iid::DeviceChild10));
    assert!(!Shape::Plane.unported(Iid::DeviceChild10));
}

/// 状態は D3D10 の IID に種類ごとの一つの面で答え、他の種類の IID には答えない (guest/d3d10state.golden)。
#[test]
fn states_answer_direct3d_10_with_one_face_per_kind() {
    let all = [Iid::BlendState10, Iid::BlendState10_1, Iid::DepthStencilState10, Iid::RasterizerState10, Iid::SamplerState10];
    for (class, face, own) in [
        (Class::Blend, Face::D3d10Blend, &all[..2]),
        (Class::Depth, Face::D3d10Depth, &all[2..3]),
        (Class::Raster, Face::D3d10Raster, &all[3..4]),
        (Class::Sampler, Face::D3d10Sampler, &all[4..]),
    ] {
        let shape = Shape::State(class);
        assert_eq!(shape.answer(Iid::DeviceChild10), Some(face), "{class:?}");
        for iid in all {
            assert_eq!(shape.answer(iid), own.contains(&iid).then_some(face), "{class:?} {iid:?}");
        }
    }
}

/// シェーダ・並び・問い合わせは D3D10 の IID に自分の面で答え、D3D10 に無い段と種類は答えない (guest/d3d10objects.golden)。
#[test]
fn shaders_layouts_and_queries_answer_direct3d_10() {
    for (shape, own, face) in [
        (Shape::Shader(Stage::Vertex), Iid::VertexShader10, Face::D3d10VertexShader),
        (Shape::Shader(Stage::Geometry), Iid::GeometryShader10, Face::D3d10GeometryShader),
        (Shape::Shader(Stage::Pixel), Iid::PixelShader10, Face::D3d10PixelShader),
        (Shape::Layout, Iid::InputLayout10, Face::D3d10Layout),
        (Shape::Query { predicate: false, legacy: true }, Iid::Query10, Face::D3d10Query),
        (Shape::Query { predicate: true, legacy: true }, Iid::Predicate10, Face::D3d10Query),
    ] {
        assert_eq!([own, Iid::DeviceChild10].map(|iid| shape.answer(iid)), [Some(face); 2], "{shape:?}");
    }
    assert_eq!(Shape::Query { predicate: false, legacy: true }.answer(Iid::Predicate10), None);
    assert_eq!(Shape::Query { predicate: true, legacy: false }.answer(Iid::Query10), None);
    assert_eq!(Shape::Shader(Stage::Compute).answer(Iid::DeviceChild10), None);
}

proptest::proptest! {
    #[test]
    fn each_state_class_has_its_own_old_face(left in 0usize..4, right in 0usize..4) {
        let classes = [Class::Blend, Class::Depth, Class::Raster, Class::Sampler];
        let same = Face::legacy_state(classes[left]) == Face::legacy_state(classes[right]);
        proptest::prop_assert_eq!(same, left == right);
    }

    #[test]
    fn only_the_old_child_interface_is_unported(at in 0usize..64) {
        for shape in shapes() {
            let iid = [Iid::DeviceChild10, Iid::DeviceChild, Iid::Unknown][at % 3];
            proptest::prop_assert!(!shape.unported(iid) || iid == Iid::DeviceChild10);
        }
    }
}
