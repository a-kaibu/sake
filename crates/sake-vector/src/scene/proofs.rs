//! 描く一枚の状態の、全ての四つの呼び出しの並びについての証明。

use super::*;

/// 初めの誤りだけが残り、Flush か EndDraw が印と一緒に返して忘れる。誤りが無ければ、閉じていない切り抜きだけが EndDraw の誤りになる。
#[kani::proof]
#[kani::unwind(17)]
fn d2d_first_error_ends_the_frame() {
    let mut scene = Scene::new();
    assert!(!scene.drawing() && scene.fault().is_none() && scene.depth() == 0);
    let (mut drawing, mut fault, mut depth) = (false, None, 0_usize);
    for _ in 0..4 {
        let tags: Tags = kani::any();
        match kani::any::<u8>() % 6 {
            0 => {
                scene.begin(tags);
                if drawing && fault.is_none() {
                    fault = Some(Fault { code: WRONG_STATE, tags });
                }
                drawing = true;
            }
            1 => {
                let code: u32 = kani::any();
                scene.record(code, tags);
                fault = fault.or(Some(Fault { code, tags }));
            }
            2 => {
                let draws = scene.draws(tags);
                assert!(draws == (drawing && fault.is_none()));
                if !drawing && fault.is_none() {
                    fault = Some(Fault { code: WRONG_STATE, tags });
                }
                if draws {
                    scene.push();
                    depth += 1;
                }
            }
            3 if drawing && fault.is_none() => {
                assert!(scene.pop(tags) == (depth > 0));
                if depth == 0 {
                    fault = Some(Fault { code: UNBALANCED, tags });
                } else {
                    depth -= 1;
                }
            }
            4 => {
                let plain = if drawing { Fault { code: FINE, tags: [0; 4] } } else { Fault { code: WRONG_STATE, tags } };
                assert!(scene.flush(tags) == fault.unwrap_or(plain));
                if fault.take().is_some() {
                    depth = 0;
                }
            }
            5 => {
                let plain = if depth > 0 {
                    Fault { code: UNBALANCED, tags }
                } else if drawing {
                    Fault { code: FINE, tags: [0; 4] }
                } else {
                    Fault { code: WRONG_STATE, tags }
                };
                assert!(scene.end(tags) == fault.unwrap_or(plain));
                (drawing, fault, depth) = (false, None, 0);
            }
            _ => {}
        }
        assert!(scene.drawing() == drawing && scene.fault() == fault && scene.depth() == depth);
    }
}
