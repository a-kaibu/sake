/* Direct3D 6 までの装置・ビューポート・材料・光の宣言。SDK のヘッダには依存しない。
 * 仮想関数の表の並びは d3d.h (DirectX 7 SDK) の宣言の順と同じ。表の後の注記がインターフェイスの
 * 名前で、sake-lint の com-vtables が crates/sake/src/win/ddraw/d3d/vtables.rs の表と並びを比べる。 */
#ifndef SAKE_GUEST_D3DIM_H
#define SAKE_GUEST_D3DIM_H

#include "ddraw.h"

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, const void *, const void *, const void *);
    METHOD(get_caps, void *self, const void *, const void *);
    METHOD(swap_texture_handles, void *self, const void *, const void *);
    METHOD(create_execute_buffer, void *self, const void *, const void *, const void *);
    METHOD(get_stats, void *self, const void *);
    METHOD(execute, void *self, const void *, const void *, DWORD);
    METHOD(add_viewport, void *self, const void *);
    METHOD(delete_viewport, void *self, const void *);
    METHOD(next_viewport, void *self, const void *, const void *, DWORD);
    METHOD(pick, void *self, const void *, const void *, DWORD, const void *);
    METHOD(get_pick_records, void *self, const void *, const void *);
    METHOD(enum_texture_formats, void *self, const void *, const void *);
    METHOD(create_matrix, void *self, const void *);
    METHOD(set_matrix, void *self, DWORD, const void *);
    METHOD(get_matrix, void *self, DWORD, const void *);
    METHOD(delete_matrix, void *self, DWORD);
    METHOD(begin_scene, void *self);
    METHOD(end_scene, void *self);
    METHOD(get_direct3d, void *self, const void *);
} DEVICE1_VTBL; /* IDirect3DDevice */

typedef struct {
    UNKNOWN(void);
    METHOD(get_caps, void *self, const void *, const void *);
    METHOD(swap_texture_handles, void *self, const void *, const void *);
    METHOD(get_stats, void *self, const void *);
    METHOD(add_viewport, void *self, const void *);
    METHOD(delete_viewport, void *self, const void *);
    METHOD(next_viewport, void *self, const void *, const void *, DWORD);
    METHOD(enum_texture_formats, void *self, const void *, const void *);
    METHOD(begin_scene, void *self);
    METHOD(end_scene, void *self);
    METHOD(get_direct3d, void *self, const void *);
    METHOD(set_current_viewport, void *self, const void *);
    METHOD(get_current_viewport, void *self, const void *);
    METHOD(set_render_target, void *self, const void *, DWORD);
    METHOD(get_render_target, void *self, const void *);
    METHOD(begin, void *self, DWORD, DWORD, DWORD);
    METHOD(begin_indexed, void *self, DWORD, DWORD, const void *, DWORD, DWORD);
    METHOD(vertex, void *self, const void *);
    METHOD(index, void *self, DWORD);
    METHOD(end, void *self, DWORD);
    METHOD(get_render_state, void *self, DWORD, const void *);
    METHOD(set_render_state, void *self, DWORD, DWORD);
    METHOD(get_light_state, void *self, DWORD, const void *);
    METHOD(set_light_state, void *self, DWORD, DWORD);
    METHOD(set_transform, void *self, DWORD, const void *);
    METHOD(get_transform, void *self, DWORD, const void *);
    METHOD(multiply_transform, void *self, DWORD, const void *);
    METHOD(draw_primitive, void *self, DWORD, DWORD, const void *, DWORD, DWORD);
    METHOD(draw_indexed_primitive, void *self, DWORD, DWORD, const void *, DWORD, const void *, DWORD, DWORD);
    METHOD(set_clip_status, void *self, const void *);
    METHOD(get_clip_status, void *self, const void *);
} DEVICE2_VTBL; /* IDirect3DDevice2 */

typedef struct {
    UNKNOWN(void);
    METHOD(get_caps, void *self, const void *, const void *);
    METHOD(get_stats, void *self, const void *);
    METHOD(add_viewport, void *self, const void *);
    METHOD(delete_viewport, void *self, const void *);
    METHOD(next_viewport, void *self, const void *, const void *, DWORD);
    METHOD(enum_texture_formats, void *self, const void *, const void *);
    METHOD(begin_scene, void *self);
    METHOD(end_scene, void *self);
    METHOD(get_direct3d, void *self, const void *);
    METHOD(set_current_viewport, void *self, const void *);
    METHOD(get_current_viewport, void *self, const void *);
    METHOD(set_render_target, void *self, const void *, DWORD);
    METHOD(get_render_target, void *self, const void *);
    METHOD(begin, void *self, DWORD, DWORD, DWORD);
    METHOD(begin_indexed, void *self, DWORD, DWORD, const void *, DWORD, DWORD);
    METHOD(vertex, void *self, const void *);
    METHOD(index, void *self, DWORD);
    METHOD(end, void *self, DWORD);
    METHOD(get_render_state, void *self, DWORD, const void *);
    METHOD(set_render_state, void *self, DWORD, DWORD);
    METHOD(get_light_state, void *self, DWORD, const void *);
    METHOD(set_light_state, void *self, DWORD, DWORD);
    METHOD(set_transform, void *self, DWORD, const void *);
    METHOD(get_transform, void *self, DWORD, const void *);
    METHOD(multiply_transform, void *self, DWORD, const void *);
    METHOD(draw_primitive, void *self, DWORD, DWORD, const void *, DWORD, DWORD);
    METHOD(draw_indexed_primitive, void *self, DWORD, DWORD, const void *, DWORD, const void *, DWORD, DWORD);
    METHOD(set_clip_status, void *self, const void *);
    METHOD(get_clip_status, void *self, const void *);
    METHOD(draw_primitive_strided, void *self, DWORD, DWORD, const void *, DWORD, DWORD);
    METHOD(draw_indexed_primitive_strided, void *self, DWORD, DWORD, const void *, DWORD, const void *, DWORD, DWORD);
    METHOD(draw_primitive_vb, void *self, DWORD, const void *, DWORD, DWORD, DWORD);
    METHOD(draw_indexed_primitive_vb, void *self, DWORD, const void *, const void *, DWORD, DWORD);
    METHOD(compute_sphere_visibility, void *self, const void *, const void *, DWORD, DWORD, const void *);
    METHOD(get_texture, void *self, DWORD, const void *);
    METHOD(set_texture, void *self, DWORD, const void *);
    METHOD(get_texture_stage_state, void *self, DWORD, DWORD, const void *);
    METHOD(set_texture_stage_state, void *self, DWORD, DWORD, DWORD);
    METHOD(validate_device, void *self, const void *);
} DEVICE3_VTBL; /* IDirect3DDevice3 */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, const void *);
    METHOD(get_viewport, void *self, const void *);
    METHOD(set_viewport, void *self, const void *);
    METHOD(transform_vertices, void *self, DWORD, const void *, DWORD, const void *);
    METHOD(light_elements, void *self, DWORD, const void *);
    METHOD(set_background, void *self, DWORD);
    METHOD(get_background, void *self, const void *, const void *);
    METHOD(set_background_depth, void *self, const void *);
    METHOD(get_background_depth, void *self, const void *, const void *);
    METHOD(clear, void *self, DWORD, const void *, DWORD);
    METHOD(add_light, void *self, const void *);
    METHOD(delete_light, void *self, const void *);
    METHOD(next_light, void *self, const void *, const void *, DWORD);
} VIEWPORT1_VTBL; /* IDirect3DViewport */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, const void *);
    METHOD(get_viewport, void *self, const void *);
    METHOD(set_viewport, void *self, const void *);
    METHOD(transform_vertices, void *self, DWORD, const void *, DWORD, const void *);
    METHOD(light_elements, void *self, DWORD, const void *);
    METHOD(set_background, void *self, DWORD);
    METHOD(get_background, void *self, const void *, const void *);
    METHOD(set_background_depth, void *self, const void *);
    METHOD(get_background_depth, void *self, const void *, const void *);
    METHOD(clear, void *self, DWORD, const void *, DWORD);
    METHOD(add_light, void *self, const void *);
    METHOD(delete_light, void *self, const void *);
    METHOD(next_light, void *self, const void *, const void *, DWORD);
    METHOD(get_viewport2, void *self, const void *);
    METHOD(set_viewport2, void *self, const void *);
} VIEWPORT2_VTBL; /* IDirect3DViewport2 */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, const void *);
    METHOD(get_viewport, void *self, const void *);
    METHOD(set_viewport, void *self, const void *);
    METHOD(transform_vertices, void *self, DWORD, const void *, DWORD, const void *);
    METHOD(light_elements, void *self, DWORD, const void *);
    METHOD(set_background, void *self, DWORD);
    METHOD(get_background, void *self, const void *, const void *);
    METHOD(set_background_depth, void *self, const void *);
    METHOD(get_background_depth, void *self, const void *, const void *);
    METHOD(clear, void *self, DWORD, const void *, DWORD);
    METHOD(add_light, void *self, const void *);
    METHOD(delete_light, void *self, const void *);
    METHOD(next_light, void *self, const void *, const void *, DWORD);
    METHOD(get_viewport2, void *self, const void *);
    METHOD(set_viewport2, void *self, const void *);
    METHOD(set_background_depth2, void *self, const void *);
    METHOD(get_background_depth2, void *self, const void *, const void *);
    METHOD(clear2, void *self, DWORD, const void *, DWORD, DWORD, float, DWORD);
} VIEWPORT3_VTBL; /* IDirect3DViewport3 */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, const void *);
    METHOD(set_material, void *self, const void *);
    METHOD(get_material, void *self, const void *);
    METHOD(get_handle, void *self, const void *, const void *);
    METHOD(reserve, void *self);
    METHOD(unreserve, void *self);
} MATERIAL1_VTBL; /* IDirect3DMaterial */

typedef struct {
    UNKNOWN(void);
    METHOD(set_material, void *self, const void *);
    METHOD(get_material, void *self, const void *);
    METHOD(get_handle, void *self, const void *, const void *);
} MATERIAL2_VTBL; /* IDirect3DMaterial2 */

typedef struct {
    UNKNOWN(void);
    METHOD(set_material, void *self, const void *);
    METHOD(get_material, void *self, const void *);
    METHOD(get_handle, void *self, const void *, const void *);
} MATERIAL3_VTBL; /* IDirect3DMaterial3 */

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, const void *);
    METHOD(set_light, void *self, const void *);
    METHOD(get_light, void *self, const void *);
} LIGHT_VTBL; /* IDirect3DLight */

/* インターフェイス `object` の、型の決まった方法。引数の数と型の誤りはコンパイルで見つかる。 */
#define ON(table, object, method) ((*(const table##_VTBL *const *)(object))->method)

#endif
