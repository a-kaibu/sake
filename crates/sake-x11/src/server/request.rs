//! 要求の読み取りと実行 (X11 の中核の要求)。

use self::drawing::Width;
use super::grab::{Source, allow_events};

mod attributes;
mod contexts;
mod drawing;
mod manage;
mod measure;
mod movement;
mod fonts;
mod properties;
mod resources;
mod windows;

use sake_geom::Rect;
use crate::keyboard::{FIRST, MODIFIERS, PER_KEY, PER_MODIFIER, symbols};
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::server::resource::Resource;
use crate::wire::Fields;

/// 要求の始めの欄。
#[derive(Clone, Copy, Debug)]
pub(super) struct Head {
    pub(super) opcode: u8,
    /// 2 バイト目。
    pub(super) data: u8,
}

/// 旗 `mask` の立っている順の番号と値。値は旗ごとに 4 バイト。
pub(super) fn values(fields: &mut Fields<'_>, mask: u32, known: u32) -> Result<Vec<(u32, u32)>, Fail> {
    // Xorg は、値の数を旗の数と比べてから、知らない旗を調べる。
    if fields.remaining() != sake_num::host_len(mask.count_ones()).saturating_mul(4) {
        return Err(Fail::Error(Code::Length, 0));
    }
    if mask & !known != 0 {
        return Err(Fail::Error(Code::Value, mask));
    }
    let mut found = Vec::new();
    for bit in (0..32_u32).filter(|bit| mask & 1_u32.wrapping_shl(*bit) != 0) {
        found.push((bit, fields.u32()?));
    }
    Ok(found)
}

/// 要求の残りの長方形 (x, y, 幅, 高さ) の列。
fn rectangles(fields: &mut Fields<'_>) -> Result<Vec<Rect<i32>>, Fail> {
    let mut rects = Vec::new();
    while fields.remaining() > 0 {
        let at = fields.point()?;
        let size = fields.size()?;
        rects.push(Rect { left: at.x, top: at.y, right: at.x.saturating_add(size.width), bottom: at.y.saturating_add(size.height) });
    }
    Ok(rects)
}

/// `value` が `limit` 以下であることを確かめる。
const fn at_most(value: u32, limit: u32) -> Result<(), Fail> {
    if value <= limit { Ok(()) } else { Err(Fail::Error(Code::Value, value)) }
}

impl Server {
    pub(super) fn request(&mut self, client: Client, head: Head, mut fields: Fields<'_>) -> Result<(), Fail> {
        let fields = &mut fields;
        match head.opcode {
            1 => self.create_window(client, head.data, fields),
            2 => self.change_window_attributes(client, fields),
            3 => self.get_window_attributes(client, fields),
            4 => self.destroy_window(fields),
            5 => self.destroy_subwindows(fields),
            7 => self.reparent_window(fields),
            8 => self.map_window(fields),
            9 => self.map_subwindows(fields),
            10 => self.unmap_window(fields),
            11 => self.unmap_subwindows(fields),
            12 => self.configure_window(fields),
            13 => self.circulate_window(head.data, fields),
            14 => self.get_geometry(client, fields),
            15 => self.query_tree(client, fields),
            16 => self.intern_atom(client, head.data, fields),
            17 => self.get_atom_name(client, fields),
            18 => self.change_property(head.data, fields),
            19 => self.delete_property(fields),
            20 => self.get_property(client, head.data, fields),
            21 => self.list_properties(client, fields),
            22 => self.set_selection_owner(client, fields),
            23 => self.get_selection_owner(client, fields),
            24 => self.convert_selection(client, fields),
            25 => self.send_event(head.data, fields),
            26 => self.grab_pointer(client, head.data, fields),
            27 => self.ungrab_pointer(client, fields),
            28 => self.grab_button(client, head.data, fields),
            29 => self.ungrab_passive(client, (Source::Button, head.data), fields),
            30 => self.change_active_pointer_grab(client, fields),
            31 => self.grab_keyboard(client, head.data, fields),
            32 => self.ungrab_keyboard(client, fields),
            33 => self.grab_key(client, head.data, fields),
            34 => self.ungrab_passive(client, (Source::Key, head.data), fields),
            35 => allow_events(head.data, fields),
            36 => {
                fields.done()?;
                self.grab = Some(client);
                Ok(())
            }
            37 => {
                fields.done()?;
                self.grab = None;
                Ok(())
            }
            38 => self.query_pointer(client, fields),
            40 => self.translate_coordinates(client, fields),
            41 => self.warp_pointer(fields),
            42 => self.set_input_focus(head.data, fields),
            43 => self.get_input_focus(client, fields),
            44 => self.query_keymap(client, fields),
            45 => self.open_font(client, fields),
            46 => {
                self.free(fields, |resource| matches!(resource, Resource::Font(_)), Code::Font)
            }
            47 => self.query_font(client, fields),
            48 => self.query_text_extents(client, head.data, fields),
            49 => self.list_fonts(client, fields),
            53 => self.create_pixmap(client, head.data, fields),
            54 => self.free(fields, |resource| matches!(resource, Resource::Pixmap(_)), Code::Pixmap),
            55 => self.create_context(client, fields),
            56 => self.change_context(fields),
            60 => {
                self.free(fields, |resource| matches!(resource, Resource::Context(_)), Code::GContext)
            }
            57 => self.copy_context(fields),
            58 => self.set_dashes(fields),
            59 => self.set_clip_rectangles(head.data, fields),
            61 => self.clear_area(head.data, fields),
            62 => self.copy_area(client, fields),
            63 => self.copy_plane(client, fields),
            64 => self.poly_point(head.data, fields),
            65 => self.poly_line(head.data, fields),
            66 => self.poly_segment(fields),
            67 => self.poly_rectangle(fields),
            68 => self.poly_arc(fields),
            69 => self.fill_polygon(fields),
            71 => self.poly_fill_arc(fields),
            70 => self.fill_rectangles(fields),
            72 => self.put_image(head.data, fields),
            73 => self.get_image(client, head.data, fields),
            74 => self.poly_text(Width::One, fields),
            75 => self.poly_text(Width::Two, fields),
            76 => self.image_text(Width::One, head.data, fields),
            77 => self.image_text(Width::Two, head.data, fields),
            78 => self.create_colormap(client, head.data, fields),
            79 => self.free_colormap(fields),
            80 => self.copy_colormap_and_free(client, fields),
            81 => self.install_colormap(fields),
            82 => self.uninstall_colormap(fields),
            83 => self.list_installed_colormaps(client, fields),
            86 => self.alloc_cells(head.data, 2, fields),
            87 => self.alloc_cells(head.data, 6, fields),
            88 => self.free_colors(client, fields),
            89 => self.store_colors(fields),
            90 => self.store_named_color(fields),
            84 => self.alloc_color(client, fields),
            85 => self.alloc_named_color(client, fields),
            91 => self.query_colors(client, fields),
            92 => self.lookup_color(client, fields),
            93 => self.create_cursor(client, fields),
            94 => self.create_glyph_cursor(client, fields),
            95 => self.free(fields, |resource| matches!(resource, Resource::Cursor), Code::Cursor),
            96 => self.recolor_cursor(fields),
            97 => self.query_best_size(client, head.data, fields),
            98 => self.query_extension(client, fields),
            crate::server::extension::GENERIC_EVENT => self.generic_event(client, head.data, fields),
            crate::server::xinput::XINPUT => self.xinput(client, head.data, fields),
            crate::server::xkb::XKEYBOARD => self.xkb(client, head.data, fields),
            crate::server::extension::BIG_REQUESTS => self.big_requests(client, head.data, fields),
            99 => self.list_extensions(client, fields),
            116 => self.set_pointer_mapping(client, head.data, fields),
            117 => self.get_pointer_mapping(client, fields),
            101 => self.get_keyboard_mapping(client, fields),
            119 => {
                fields.done()?;
                self.reply(client, PER_MODIFIER, |out| out.zeros(24).raw(&MODIFIERS));
                Ok(())
            }
            102 => self.change_keyboard_control(fields),
            103 => self.get_keyboard_control(client, fields),
            104 => super::controls::bell(head.data, fields),
            105 => self.change_pointer_control(fields),
            106 => self.get_pointer_control(client, fields),
            107 => self.set_screen_saver(fields),
            108 => self.get_screen_saver(client, fields),
            115 => super::controls::force_screen_saver(head.data, fields),
            114 => self.rotate_properties(fields),
            127 => Ok(()),
            // 中核の要求の番号は 1 から 119 と 127。
            6 | 39 | 50..=52 | 100 | 109..=113 | 118 => Err(Fail::Unsupported(Unsupported::Request(head.opcode))),
            0 | 120..=126 | 128..=132 | 134..=u8::MAX => Err(Fail::Error(Code::Request, 0)),
        }
    }

    /// `QueryKeymap`。キーは一打ちごとに押して離すので、要求の間で押されたキーは無い。
    fn query_keymap(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        self.reply(client, 0, |out| out.zeros(32));
        Ok(())
    }

    /// `RecolorCursor`。カーソルの絵は画面に出さないので、色の欄を読んで番号を確かめる。
    fn recolor_cursor(&self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let cursor = fields.u32()?;
        fields.skip(12)?;
        fields.done()?;
        if self.resources.cursor(cursor) { Ok(()) } else { Err(Fail::Error(Code::Cursor, cursor)) }
    }

    fn get_keyboard_mapping(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let first = fields.u8()?;
        let count = fields.u8()?;
        fields.skip(2)?;
        fields.done()?;
        if first < FIRST {
            return Err(Fail::Error(Code::Value, u32::from(first)));
        }
        if u16::from(first).saturating_add(u16::from(count)) > 256 {
            return Err(Fail::Error(Code::Value, u32::from(count)));
        }
        let codes = (0..count).map(|at| first.saturating_add(at));
        self.reply(client, PER_KEY, |mut out| {
            out = out.zeros(24);
            for code in codes {
                for symbol in symbols(code) {
                    out = out.u32(symbol);
                }
            }
            out
        });
        Ok(())
    }
}
