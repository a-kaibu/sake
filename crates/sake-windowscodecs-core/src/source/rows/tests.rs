use proptest::prelude::*;
use sake_image::{Format, Size};

use super::*;
use crate::bitmap::Bitmap;
use crate::lock::Locks;
use crate::turning::Clipper;
use crate::object::Face;
use crate::source::Objects;

/// ビットマップの画素を、番地と行の番号から作る物。
struct Drawn {
    objects: Objects,
    asked: Vec<Rect>,
}

impl Pictures for Drawn {
    type Error = ();

    fn objects(&mut self) -> &mut Objects {
        &mut self.objects
    }

    fn bitmap(&mut self, _: u32, rect: Rect) -> Result<Rows, ()> {
        self.asked.push(rect);
        Ok(Rows { bytes: Vec::new(), whole: true })
    }

    fn frame(&mut self, _: u32, _: Rect, _: Shrink) -> Result<Rows, ()> {
        Err(())
    }
}

proptest! {
    #[test]
    fn a_clipper_reads_its_part_of_the_source(left in 0_u32..8, top in 0_u32..8, width in 1_u32..8, height in 1_u32..8) {
        const BITMAP: u32 = 0x100;
        const CLIPPER: u32 = 0x200;
        let mut objects = Objects::default();
        objects.insert(Face::Bitmap, BITMAP, Object::Bitmap(Bitmap { size: Size { width: 64, height: 64 }, format: Format::Bgr32, resolution: [0; 4], palette: None, locks: Locks::Free, pixels: Pixels::Pending(0) }));
        let cut = Rect { x: left, y: top, size: Size { width: 16, height: 16 } };
        objects.insert(Face::Clipper, CLIPPER, Object::Clipper(Some(Clipper { source: BITMAP, rect: cut })));
        let mut host = Drawn { objects, asked: Vec::new() };
        let part = Rect { x: 0, y: 0, size: Size { width, height } };
        let read = rows(&mut host, CLIPPER, part);
        let moved = vec![Rect { x: left, y: top, size: part.size }];
        prop_assert!(read.is_ok());
        prop_assert_eq!(host.asked, moved);
    }

    #[test]
    fn a_missing_object_is_a_stranger(at in any::<u32>()) {
        let mut host = Drawn { objects: Objects::default(), asked: Vec::new() };
        let read = rows(&mut host, at, Rect { x: 0, y: 0, size: Size { width: 1, height: 1 } });
        prop_assert_eq!(read, Err(Stopped::Unread(Unread::Stranger)));
    }
}
