//! フレームバッファーの性質。

use proptest::prelude::*;
use sake_geom::Size;

use super::renderbuffer::{MOST_SIDE, Renderbuffer, holds};
use super::{Asked, Attach, Attaching, Binding, COLOR, DEPTH, DEPTH_STENCIL, FRAMEBUFFER, Framebuffers, RENDERBUFFER, STENCIL, Status, blank, render, target};
use crate::context::Context;
use crate::error::GlError;
use crate::format::Number;
use crate::image::PixelFormat;
use crate::shared::Shared;

const FORMATS: [u32; 12] = [0x1907, 0x8051, 0x1908, 0x8058, 0x8056, 0x1902, 0x81a5, 0x81a6, 0x81a7, 0x8d48, 0x84f9, 0x88f0];

fn format() -> impl Strategy<Value = u32> {
    proptest::sample::select(&FORMATS[..])
}

const FOUR: Size<i32> = Size { width: 4, height: 4 };

/// 名前 `name` のレンダーバッファーを所 `point` に付ける指し方。
const fn to(point: u32, name: u32) -> Attaching {
    Attaching { target: FRAMEBUFFER, point, kind: RENDERBUFFER, name }
}

/// 名前 1 のフレームバッファーを結び、名前 2 のレンダーバッファーを形式 `internal` の大きさ `size` にする。
fn made(internal: u32, size: Size<i32>) -> (Framebuffers, Shared) {
    let (mut frames, mut shared) = (Framebuffers::default(), Shared::default());
    frames.bind(Binding { target: FRAMEBUFFER, name: 1 }).unwrap();
    shared.renderbuffers.create(Binding { target: RENDERBUFFER, name: 2 }).unwrap();
    shared.renderbuffers.get_mut(2).unwrap().store(internal, size).unwrap();
    (frames, shared)
}

proptest! {
    #[test]
    fn only_one_target_is_known(word: u32) {
        prop_assert_eq!(target(word).is_ok(), word == FRAMEBUFFER);
    }

    #[test]
    fn made_names_are_new(first in 1i32..40, second in 1i32..40) {
        let (mut frames, mut shared) = (Framebuffers::default(), Shared::default());
        for names in [[frames.make(first).unwrap(), frames.make(second).unwrap()], [shared.renderbuffers.make(first).unwrap(), shared.renderbuffers.make(second).unwrap()]] {
            prop_assert!(names.iter().flatten().all(|&name| name != 0));
            prop_assert!(names[0].iter().all(|name| !names[1].contains(name)));
        }
        prop_assert_eq!(frames.make(first.wrapping_neg()), Err(GlError::InvalidValue));
    }

    #[test]
    fn bound_names_exist(name in 1u32..100) {
        let (mut frames, mut shared) = (Framebuffers::default(), Shared::default());
        prop_assert!(!frames.holds(name) && frames.current().is_none() && frames.current_mut().is_none());
        frames.bind(Binding { target: FRAMEBUFFER, name }).unwrap();
        prop_assert!(frames.holds(name) && frames.bound() == name && frames.current().is_some() && frames.current_mut().is_some());
        frames.delete(&[name]);
        prop_assert!(!frames.holds(name) && frames.bound() == 0);
        shared.renderbuffers.create(Binding { target: RENDERBUFFER, name }).unwrap();
        prop_assert!(shared.renderbuffers.holds(name) && shared.renderbuffers.get(name).is_some() && shared.renderbuffers.get_mut(name).is_some());
        shared.renderbuffers.delete(&[name]);
        prop_assert!(!shared.renderbuffers.holds(name) && shared.renderbuffers.get(name).is_none());
    }

    #[test]
    fn attachments_are_kept_at_their_points(point in proptest::sample::select(&[COLOR, DEPTH, STENCIL, DEPTH_STENCIL][..])) {
        let (mut frames, shared) = made(0x88f0, FOUR);
        frames.attach_renderbuffer(&shared, to(point, 2)).unwrap();
        prop_assert_eq!(frames.parameter(Asked { target: FRAMEBUFFER, point, pname: 0x8cd0 }), Ok(RENDERBUFFER));
        prop_assert_eq!(frames.parameter(Asked { target: FRAMEBUFFER, point, pname: 0x8cd1 }), Ok(2));
        frames.attach_renderbuffer(&shared, to(point, 0)).unwrap();
        prop_assert_eq!(frames.parameter(Asked { target: FRAMEBUFFER, point, pname: 0x8cd0 }), Ok(0));
        prop_assert_eq!(frames.parameter(Asked { target: FRAMEBUFFER, point, pname: 0x8cd2 }), Err(GlError::InvalidOperation));
        prop_assert_eq!(frames.attach_texture(&shared, Attaching { target: FRAMEBUFFER, point, kind: 0x0de1, name: 9 }, 0), Err(GlError::InvalidOperation));
    }

    #[test]
    fn deleted_images_leave_the_bound_one(other in 3u32..50) {
        let (mut frames, shared) = made(0x1908, FOUR);
        frames.attach_renderbuffer(&shared, to(COLOR, 2)).unwrap();
        frames.renderbuffer = 2;
        frames.forget_textures(&[2]);
        frames.forget_renderbuffers(&[other]);
        prop_assert_eq!(frames.current().map(|held| held.color), Some(Attach::Renderbuffer(2)));
        frames.forget_renderbuffers(&[2]);
        prop_assert_eq!((frames.current().map(|held| held.color), frames.renderbuffer), (Some(Attach::Nothing), 0));
    }

    #[test]
    fn buffers_of_a_frame_are_attachments(word in prop_oneof![Just(0u32), Just(COLOR), Just(0x404), Just(0x405), Just(0x1234)], reading: bool) {
        let (mut frames, shared) = (Framebuffers::default(), Shared::default());
        prop_assert_eq!(frames.select(word, reading), (word == COLOR).then_some(Err(GlError::InvalidOperation)));
        frames.bind(Binding { target: FRAMEBUFFER, name: 1 }).unwrap();
        let chosen = frames.select(word, reading).unwrap();
        prop_assert_eq!(chosen.is_ok(), word == 0 || word == COLOR);
        prop_assert_eq!(frames.readable(&shared, PixelFormat::Rgba), Ok(()));
    }

    #[test]
    fn formats_hold_one_kind(internal in format()) {
        let held = holds(internal).unwrap();
        prop_assert!((held.color != [0; 4]) != (held.depth > 0 || held.stencil > 0));
        prop_assert!(held.depth <= 32 && held.stencil <= 8);
    }

    #[test]
    fn storage_is_sized_by_its_format(internal in format(), width in 0i32..20, height in 0i32..20) {
        let mut held = Renderbuffer::START;
        held.store(internal, Size { width, height }).unwrap();
        let count = usize::try_from(width.saturating_mul(height)).unwrap();
        let kind = holds(internal).unwrap();
        prop_assert_eq!(held.color.len(), if kind.color == [0; 4] { 0 } else { count });
        prop_assert_eq!(held.depth.len(), if kind.depth > 0 { count } else { 0 });
        prop_assert_eq!(held.stencil.len(), if kind.stencil > 0 { count } else { 0 });
        prop_assert_eq!(held.parameter(0x8d42), Ok(held.width));
        let kept = held.clone();
        prop_assert_eq!(held.store(internal, Size { width: -1, height }), Err(GlError::InvalidValue));
        prop_assert_eq!(held.store(internal, Size { width, height: i32::try_from(MOST_SIDE).unwrap().saturating_add(1) }), Err(GlError::InvalidValue));
        prop_assert_eq!(held, kept);
    }

    #[test]
    fn status_words_are_the_gl_ones(status in proptest::sample::select(&[Status::Complete, Status::IncompleteAttachment, Status::MissingAttachment][..])) {
        prop_assert!((0x8cd5..=0x8cd7).contains(&status.word()));
    }

    #[test]
    fn status_follows_the_attached_images(width in 0i32..8, height in 0i32..8) {
        let (mut frames, shared) = made(0x1908, Size { width, height });
        prop_assert_eq!(frames.current().unwrap().status(&shared), Status::MissingAttachment);
        frames.attach_renderbuffer(&shared, to(COLOR, 2)).unwrap();
        let held = frames.current().unwrap();
        let drawn = width > 0 && height > 0;
        prop_assert_eq!(held.status(&shared), if drawn { Status::Complete } else { Status::IncompleteAttachment });
        prop_assert_eq!(held.extent(&shared), if drawn { [width, height].map(|side| u32::try_from(side).unwrap()) } else { [0, 0] });
    }

    #[test]
    fn bits_are_those_of_the_images(internal in format(), name in 0x0d50u32..0x0d5a) {
        let (mut frames, shared) = made(internal, FOUR);
        for point in [COLOR, DEPTH, STENCIL] {
            frames.attach_renderbuffer(&shared, to(point, 2)).unwrap();
        }
        let bits = frames.current().unwrap().bits(&shared, name);
        prop_assert_eq!(bits.is_some(), (0x0d52..=0x0d57).contains(&name));
        prop_assert!(bits.is_none_or(|bits| bits <= 32));
    }

    #[test]
    fn drawing_lands_in_the_attached_images(width in 1i32..8, height in 1i32..8, color: [u8; 3]) {
        let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
        let (frames, mut shared) = made(0x8058, Size { width, height });
        context.framebuffers = frames;
        context.framebuffers.attach_renderbuffer(&shared, to(COLOR, 2)).unwrap();
        let size = [width, height].map(|side| u32::try_from(side).unwrap());
        prop_assert_eq!(blank(&context, &shared).map(|frame| frame.size()), Some((size[0], size[1])));
        let [red, green, blue] = color;
        let done = render(&mut context, &mut shared, |_, _, frame| {
            let raw = frame.channels().pack([red, green, blue]);
            frame.line_mut(crate::frame::Plane::Front, 0).fill(raw);
        });
        prop_assert_eq!(done, Some(()));
        let kept = shared.renderbuffers.get(2).unwrap();
        prop_assert!(kept.color.iter().take(usize::try_from(width).unwrap()).all(|&[r, g, b, _]| [r, g, b] == color));
    }
}
