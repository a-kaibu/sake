/* ddraw のゲストが使う DirectDraw 7 の宣言。SDK のヘッダには依存しない。
 * 仮想関数の表の並びは ddraw.h (DirectX 7 SDK) の宣言の順と同じ。表の後の注記がインターフェイスの
 * 名前で、試験 com_vtables が crates/sake/src/win/ddraw/api.rs の表と並びを比べる。 */
#ifndef SAKE_GUEST_DDRAW_H
#define SAKE_GUEST_DDRAW_H

#include "user.h"

typedef long HRESULT;
typedef unsigned char BYTE;
typedef unsigned short WORD;

typedef struct {
    DWORD data1;
    WORD data2;
    WORD data3;
    BYTE data4[8];
} GUID;

typedef struct {
    LONG left;
    LONG top;
    LONG right;
    LONG bottom;
} DDRECT;

typedef struct {
    DWORD low;
    DWORD high;
} DDCOLORKEY;

typedef struct {
    DWORD size;
    DWORD flags;
    DWORD four_cc;
    DWORD bit_count;
    DWORD red_mask;
    DWORD green_mask;
    DWORD blue_mask;
    DWORD alpha_mask;
} DDPIXELFORMAT;

typedef struct {
    DWORD caps;
    DWORD caps2;
    DWORD caps3;
    DWORD caps4;
} DDSCAPS2;

typedef struct {
    DWORD size;
    DWORD flags;
    DWORD height;
    DWORD width;
    LONG pitch;
    DWORD back_buffer_count;
    DWORD refresh_rate;
    DWORD alpha_bit_depth;
    DWORD reserved;
    void *surface;
    DDCOLORKEY dest_overlay;
    DDCOLORKEY dest_blt;
    DDCOLORKEY src_overlay;
    DDCOLORKEY src_blt;
    DDPIXELFORMAT format;
    DDSCAPS2 caps;
    DWORD texture_stage;
} DDSURFACEDESC2;

typedef struct {
    DWORD size;
    DWORD ddfx;
    DWORD rop;
    DWORD ddrop;
    DWORD rotation;
    DWORD z_op;
    DWORD z_low;
    DWORD z_high;
    DWORD z_base_dest;
    DWORD z_dest_const_depth;
    DWORD z_dest_const;
    DWORD z_src_const_depth;
    DWORD z_src_const;
    DWORD alpha_edge_depth;
    DWORD alpha_edge;
    DWORD reserved;
    DWORD alpha_dest_const_depth;
    DWORD alpha_dest_const;
    DWORD alpha_src_const_depth;
    DWORD alpha_src_const;
    DWORD fill_color;
    DDCOLORKEY dest_key;
    DDCOLORKEY src_key;
} DDBLTFX;

typedef struct {
    BYTE red;
    BYTE green;
    BYTE blue;
    BYTE flags;
} PALETTEENTRY;

typedef char check_format[sizeof(DDPIXELFORMAT) == 32 ? 1 : -1];
/* 番地の欄を持つ構造体の大きさは 32 ビットのものだけ確かめる。 */
#ifndef _WIN64
typedef char check_desc[sizeof(DDSURFACEDESC2) == 124 ? 1 : -1];
typedef char check_fx[sizeof(DDBLTFX) == 100 ? 1 : -1];
#endif

typedef struct DD DD;
typedef struct SURFACE SURFACE;
typedef struct PALETTE PALETTE;
typedef struct CLIPPER CLIPPER;

#define METHOD(name, ...) HRESULT(WINAPI *name)(__VA_ARGS__)
#define UNKNOWN(type)                                          \
    METHOD(query_interface, type *self, const GUID *iid, void **object); \
    DWORD(WINAPI *add_ref)(type * self);                       \
    DWORD(WINAPI *release)(type * self)

typedef struct {
    UNKNOWN(DD);
    METHOD(compact, DD *self);
    METHOD(create_clipper, DD *self, DWORD flags, CLIPPER **clipper, void *outer);
    METHOD(create_palette, DD *self, DWORD flags, PALETTEENTRY *entries, PALETTE **palette, void *outer);
    METHOD(create_surface, DD *self, DDSURFACEDESC2 *desc, SURFACE **surface, void *outer);
    METHOD(duplicate_surface, DD *self, SURFACE *surface, SURFACE **copy);
    METHOD(enum_display_modes, DD *self, DWORD flags, DDSURFACEDESC2 *desc, void *context, void *callback);
    METHOD(enum_surfaces, DD *self, DWORD flags, DDSURFACEDESC2 *desc, void *context, void *callback);
    METHOD(flip_to_gdi_surface, DD *self);
    METHOD(get_caps, DD *self, void *driver, void *emulated);
    METHOD(get_display_mode, DD *self, DDSURFACEDESC2 *desc);
    METHOD(get_four_cc_codes, DD *self, DWORD *count, DWORD *codes);
    METHOD(get_gdi_surface, DD *self, SURFACE **surface);
    METHOD(get_monitor_frequency, DD *self, DWORD *frequency);
    METHOD(get_scan_line, DD *self, DWORD *line);
    METHOD(get_vertical_blank_status, DD *self, BOOL *status);
    METHOD(initialize, DD *self, GUID *guid);
    METHOD(restore_display_mode, DD *self);
    METHOD(set_cooperative_level, DD *self, HWND hwnd, DWORD flags);
    METHOD(set_display_mode, DD *self, DWORD width, DWORD height, DWORD bits, DWORD refresh, DWORD flags);
    METHOD(wait_for_vertical_blank, DD *self, DWORD flags, HANDLE event);
    METHOD(get_available_vid_mem, DD *self, DDSCAPS2 *caps, DWORD *total, DWORD *free);
    METHOD(get_surface_from_dc, DD *self, void *dc, SURFACE **surface);
    METHOD(restore_all_surfaces, DD *self);
    METHOD(test_cooperative_level, DD *self);
    METHOD(get_device_identifier, DD *self, void *identifier, DWORD flags);
    METHOD(start_mode_test, DD *self, void *modes, DWORD count, DWORD flags);
    METHOD(evaluate_mode, DD *self, DWORD flags, DWORD *timeout);
} DD_VTBL; /* IDirectDraw7 */

typedef struct {
    UNKNOWN(SURFACE);
    METHOD(add_attached_surface, SURFACE *self, SURFACE *attached);
    METHOD(add_overlay_dirty_rect, SURFACE *self, DDRECT *rect);
    METHOD(blt, SURFACE *self, DDRECT *dest, SURFACE *source, DDRECT *from, DWORD flags, DDBLTFX *fx);
    METHOD(blt_batch, SURFACE *self, void *batch, DWORD count, DWORD flags);
    METHOD(blt_fast, SURFACE *self, DWORD x, DWORD y, SURFACE *source, DDRECT *from, DWORD flags);
    METHOD(delete_attached_surface, SURFACE *self, DWORD flags, SURFACE *attached);
    METHOD(enum_attached_surfaces, SURFACE *self, void *context, void *callback);
    METHOD(enum_overlay_z_orders, SURFACE *self, DWORD flags, void *context, void *callback);
    METHOD(flip, SURFACE *self, SURFACE *target, DWORD flags);
    METHOD(get_attached_surface, SURFACE *self, DDSCAPS2 *caps, SURFACE **attached);
    METHOD(get_blt_status, SURFACE *self, DWORD flags);
    METHOD(get_caps, SURFACE *self, DDSCAPS2 *caps);
    METHOD(get_clipper, SURFACE *self, CLIPPER **clipper);
    METHOD(get_color_key, SURFACE *self, DWORD flags, DDCOLORKEY *key);
    METHOD(get_dc, SURFACE *self, void **dc);
    METHOD(get_flip_status, SURFACE *self, DWORD flags);
    METHOD(get_overlay_position, SURFACE *self, LONG *x, LONG *y);
    METHOD(get_palette, SURFACE *self, PALETTE **palette);
    METHOD(get_pixel_format, SURFACE *self, DDPIXELFORMAT *format);
    METHOD(get_surface_desc, SURFACE *self, DDSURFACEDESC2 *desc);
    METHOD(initialize, SURFACE *self, DD *dd, DDSURFACEDESC2 *desc);
    METHOD(is_lost, SURFACE *self);
    METHOD(lock, SURFACE *self, DDRECT *rect, DDSURFACEDESC2 *desc, DWORD flags, HANDLE event);
    METHOD(release_dc, SURFACE *self, void *dc);
    METHOD(restore, SURFACE *self);
    METHOD(set_clipper, SURFACE *self, CLIPPER *clipper);
    METHOD(set_color_key, SURFACE *self, DWORD flags, DDCOLORKEY *key);
    METHOD(set_overlay_position, SURFACE *self, LONG x, LONG y);
    METHOD(set_palette, SURFACE *self, PALETTE *palette);
    METHOD(unlock, SURFACE *self, DDRECT *rect);
} SURFACE_VTBL; /* IDirectDrawSurface7 */

typedef struct {
    UNKNOWN(PALETTE);
    METHOD(get_caps, PALETTE *self, DWORD *caps);
    METHOD(get_entries, PALETTE *self, DWORD flags, DWORD base, DWORD count, PALETTEENTRY *entries);
    METHOD(initialize, PALETTE *self, DD *dd, DWORD flags, PALETTEENTRY *entries);
    METHOD(set_entries, PALETTE *self, DWORD flags, DWORD start, DWORD count, PALETTEENTRY *entries);
} PALETTE_VTBL; /* IDirectDrawPalette */

typedef struct {
    UNKNOWN(CLIPPER);
    METHOD(get_clip_list, CLIPPER *self, DDRECT *rect, void *list, DWORD *size);
    METHOD(get_hwnd, CLIPPER *self, HWND *hwnd);
    METHOD(initialize, CLIPPER *self, DD *dd, DWORD flags);
    METHOD(is_clip_list_changed, CLIPPER *self, BOOL *changed);
    METHOD(set_clip_list, CLIPPER *self, void *list, DWORD flags);
    METHOD(set_hwnd, CLIPPER *self, DWORD flags, HWND hwnd);
} CLIPPER_VTBL; /* IDirectDrawClipper */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, void *);
    METHOD(enum_devices, void *self, void *, void *);
    METHOD(create_light, void *self, void *, void *);
    METHOD(create_material, void *self, void *, void *);
    METHOD(create_viewport, void *self, void *, void *);
    METHOD(find_device, void *self, void *, void *);
} DIRECT3DVTBL; /* IDirect3D */

typedef struct {
    UNKNOWN(void);
    METHOD(enum_devices, void *self, void *, void *);
    METHOD(create_light, void *self, void *, void *);
    METHOD(create_material, void *self, void *, void *);
    METHOD(create_viewport, void *self, void *, void *);
    METHOD(find_device, void *self, void *, void *);
    METHOD(create_device, void *self, const void *, void *, void *);
} DIRECT3D2VTBL; /* IDirect3D2 */

typedef struct {
    UNKNOWN(void);
    METHOD(enum_devices, void *self, void *, void *);
    METHOD(create_light, void *self, void *, void *);
    METHOD(create_material, void *self, void *, void *);
    METHOD(create_viewport, void *self, void *, void *);
    METHOD(find_device, void *self, void *, void *);
    METHOD(create_device, void *self, const void *, void *, void *, void *);
    METHOD(create_vertex_buffer, void *self, void *, void *, DWORD, void *);
    METHOD(enum_zbuffer_formats, void *self, void *, void *, void *);
    METHOD(evict_managed_textures, void *self);
} DIRECT3D3VTBL; /* IDirect3D3 */

typedef struct {
    UNKNOWN(void);
    METHOD(lock, void *self, DWORD, void *, void *);
    METHOD(unlock, void *self);
    METHOD(process_vertices, void *self, DWORD, DWORD, DWORD, void *, DWORD, void *, DWORD);
    METHOD(get_vertex_buffer_desc, void *self, void *);
    METHOD(optimize, void *self, void *, DWORD);
} D3DVB_VTBL; /* IDirect3DVertexBuffer */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, void *, void *);
    METHOD(get_handle, void *self, void *, void *);
    METHOD(palette_changed, void *self, DWORD, DWORD);
    METHOD(load, void *self, void *);
    METHOD(unload, void *self);
} DIRECT3DTEXTUREVTBL; /* IDirect3DTexture */

typedef struct {
    UNKNOWN(void);
    METHOD(get_handle, void *self, void *, void *);
    METHOD(palette_changed, void *self, DWORD, DWORD);
    METHOD(load, void *self, void *);
} DIRECT3DTEXTURE2VTBL; /* IDirect3DTexture2 */

typedef struct {
    UNKNOWN(void);
    METHOD(get_gamma_ramp, void *self, DWORD, void *);
    METHOD(set_gamma_ramp, void *self, DWORD, void *);
} DIRECTDRAWGAMMACONTROLVTBL; /* IDirectDrawGammaControl */

struct DD {
    const DD_VTBL *vtbl;
};
struct SURFACE {
    const SURFACE_VTBL *vtbl;
};
struct PALETTE {
    const PALETTE_VTBL *vtbl;
};
struct CLIPPER {
    const CLIPPER_VTBL *vtbl;
};

#define DD_OK 0
#define DDSCL_FULLSCREEN 0x1u
#define DDSCL_NORMAL 0x8u
#define DDSCL_EXCLUSIVE 0x10u
#define DDSD_CAPS 0x1u
#define DDSD_HEIGHT 0x2u
#define DDSD_WIDTH 0x4u
#define DDSD_PITCH 0x8u
#define DDSD_LPSURFACE 0x800u
#define DDSD_PIXELFORMAT 0x1000u
#define DDSCAPS_OFFSCREENPLAIN 0x40u
#define DDSCAPS_PRIMARYSURFACE 0x200u
#define DDSCAPS_SYSTEMMEMORY 0x800u
#define DDSCAPS_VIDEOMEMORY 0x4000u
#define DDPF_PALETTEINDEXED8 0x20u
#define DDPF_RGB 0x40u
#define DDLOCK_WAIT 0x1u
#define DDLOCK_READONLY 0x10u
#define DDLOCK_WRITEONLY 0x20u
#define DDBLT_COLORFILL 0x400u
#define DDBLT_KEYSRC 0x8000u
#define DDBLT_WAIT 0x1000000u
#define DDBLTFAST_NOCOLORKEY 0x0u
#define DDBLTFAST_SRCCOLORKEY 0x1u
#define DDBLTFAST_DESTCOLORKEY 0x2u
#define DDBLTFAST_WAIT 0x10u
#define DDCKEY_SRCBLT 0x8u
#define DDPCAPS_8BIT 0x4u
#define DDPCAPS_ALLOW256 0x40u

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

#endif
