use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::view::testing::Host;

/// 投影の行列を選んだ文脈で、呼んだ後の投影の行列。
fn projected(call: impl FnOnce(View<'_>) -> Result<Answer, Halt>) -> Matrix {
    let mut host = Host::new();
    host.view().set(Command::MatrixMode(0x1701));
    assert_eq!(call(host.view()), Ok(DONE));
    host.context.matrices.projection.top()
}

#[test]
fn angles_use_the_x87_pi() {
    assert_eq!(x87(core::f64::consts::FRAC_PI_2, Function::Cos).to_bits(), 0x3c91_a600_0000_0000);
}

proptest! {
    /// gluOrtho2D と同じ面の glOrtho は、同じ行列になる。
    #[test]
    fn ortho_multiplies_the_current_matrix(left in -8.0_f64..-1.0, right in 1.0_f64..8.0) {
        let planes = Planes { left, right, bottom: left, top: right, near: -1.0, far: 1.0 };
        let mut expected = Host::new();
        expected.view().set(Command::MatrixMode(0x1701));
        expected.view().set(Command::Ortho(planes));
        prop_assert_eq!(projected(|view| ortho(view, planes)), expected.context.matrices.projection.top());
    }

    /// 手前と奥が同じ投影は何も掛けず、違えば掛ける。
    #[test]
    fn a_flat_lens_multiplies_nothing(near in 1.0_f64..8.0, fovy in 10.0_f64..90.0) {
        let lens = Lens { fovy, aspect: 1.0, near, far: near };
        prop_assert_eq!(projected(|view| perspective(view, lens)), Matrix::IDENTITY);
        prop_assert_ne!(projected(|view| perspective(view, Lens { far: near + 1.0, ..lens })), Matrix::IDENTITY);
    }

    /// 正面の -z を見る視点は、目の位置の逆へ動かすだけになる。
    #[test]
    fn looking_from_the_eye_moves_it_to_the_origin(x in -8_i8..8, y in -8_i8..8, z in -8_i8..8) {
        let eye = [x, y, z].map(f64::from);
        let camera = Camera { eye, center: [eye[0], eye[1], eye[2] - 1.0], up: [0.0, 1.0, 0.0] };
        let [x, y, z] = [x, y, z].map(|at| -f32::from(at));
        prop_assert_eq!(projected(|view| look_at(view, camera)), Matrix::translation(x, y, z));
    }

    /// 大きさの無い範囲は窓を読まない。大きさのある範囲で読めない窓は止まる。
    #[test]
    fn picking_an_empty_region_reads_nothing(x in -8.0_f64..8.0, width in 1.0_f64..8.0) {
        let nowhere = Va::new(0x10);
        let region = Region { x, y: x, width, height: 0.0 };
        prop_assert_eq!(projected(|view| pick_matrix(view, region, nowhere)), Matrix::IDENTITY);
        let mut host = Host::new();
        let picked = pick_matrix(host.view(), Region { height: width, ..region }, nowhere);
        prop_assert!(picked.is_err());
    }

    /// 単位行列で移した点を戻すと、元の点になる。
    #[test]
    fn a_mapped_point_comes_back(x in -1.0_f64..1.0, y in -1.0_f64..1.0, z in -1.0_f64..1.0) {
        let (matrix, viewport, out) = (Va::new(0x100), Va::new(0x200), [0x300, 0x308, 0x310].map(Va::new));
        let mut host = Host::new();
        let identity: Vec<u8> = (0..16).flat_map(|at| f64::from(u8::from(at % 5 == 0)).to_le_bytes()).collect();
        host.place(matrix, &identity);
        host.place(viewport, &[0_i32, 0, 64, 64].map(i32::to_le_bytes).concat());
        let mapping = |point| Mapping { point, model: matrix, projection: matrix, viewport, out };
        let answered = |host: &Host| out.map(|at| f64::from_le_bytes(host.bytes(at, 8).try_into().unwrap()));
        prop_assert_eq!(map_point(host.view(), mapping([x, y, z]), Projection::project), Ok(Answer::new(1)));
        let window = answered(&host);
        prop_assert_eq!(map_point(host.view(), mapping(window), Projection::unproject), Ok(Answer::new(1)));
        for (back, was) in answered(&host).into_iter().zip([x, y, z]) {
            prop_assert!((back - was).abs() < 1e-9);
        }
    }
}
