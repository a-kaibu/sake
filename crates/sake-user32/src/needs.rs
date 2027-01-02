//! user32 が他の DLL とプロセス全体に頼むこと。user32 の処理の関数が自分の状態 ([`super::User`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

mod dc;
mod draw;
mod kernel;
mod reach;
mod text;

pub(super) use dc::{surfaces, present, window_dc, frame_dc, region_object, discard_region, set_region, is_region, region_areas, screen_dc, is_screen_dc, is_memory_dc, bitmap_size, display_dc, release_display_dc, remove_dc, discard_dc, aim_dc, buffer, move_origin, hollow, plain, show_buffer, discard_buffer};
pub(super) use draw::{erase_background, mono_bitmap, copied_bitmap, artwork_bitmap, packed_bitmap, system_brush, solid_brush, logical_area, draw_look, merge};
pub(super) use text::{text_measured, dialog_font, base_units, edit_margin, borderless_edit_margins, logfont, delete_font, text_extent, text_cell, text_letter, stock_text, is_gui_font, select_font, lend_font, restore_font, dc_colors, leave_background, text_colors, set_dc_colors, text_size, font_height};
pub(super) use kernel::{add_atom, endpoints, find_atom, delete_atom, release_props, api_gate, comctl32_loaded, table_loaded, rest_of_stream, global_bytes, global_moveable, alloc_global, free_global, text_order, cursor_path, read_cursor_file, whole_cursor_bytes, wanted_controls};
