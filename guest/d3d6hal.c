/*
 * Direct3D 5 (IDirect3DDevice2) と 6 (IDirect3DDevice3) の HAL の装置の DrawPrimitive: 画面座標の頂点の三角形・線・点の画素と、
 * 混ぜ・深度・テクスチャ・霧。描画先は 16 四方の 32 ビット、深度は 16 ビット。どれもビデオメモリに置く。
 */
#include "d3d6pix.h"

int _fltused = 0;

static const GUID HARDWARE = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};
static const struct form TEXELS_FORM = IS_ARGB32;
static void *texture;
static void *texture_surface;
static DWORD handle;
static DWORD version_now;

/* 版の頂点の形: v2 は D3DVT_TLVERTEX、v3 は同じ並びの FVF。 */
#define FORM (version_now == 0 ? 3u : 0x1c4u)
#define STATE(index, value) DEVICE(set_render_state)(device, index, value)
#define STAGE(index, value) ON(DEVICE3, device, set_texture_stage_state)(device, 0, index, value)

static void *video(DWORD caps, const DWORD *format, DWORD width) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *surface = NULL;
    DWORD i;
    HRESULT hr;
    wanted.caps[0] = caps | VIDEO;
    wanted.width = wanted.height = width;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = format[i];
    }
    hr = make(at->root, &wanted, &surface);
    if (hr != 0) {
        word("make", (DWORD)hr);
        ExitProcess(1);
    }
    return surface;
}

static void open_hardware(DWORD version) {
    static const DWORD DEPTH[7] = {0x400, 0, 16, 0, 0xffff, 0, 0};
    void *depth;
    HRESULT hr;
    at = &EDITIONS[version];
    version_now = version;
    hr = ((CALL3)SLOT(dd[at->root], 0))(dd[at->root], &D3DS[version + 1].iid, &root3d);
    if (hr != 0) {
        word("root", (DWORD)hr);
        ExitProcess(1);
    }
    target = video(PLAIN | 0x2000, SOFT_COLOR.format, SIDE);
    depth = video(ZBUFFER, DEPTH, SIDE);
    say("attach", ((CALL2)SLOT(target, 3))(target, depth));
    hr = version == 0 ? ROOT(create_device)(root3d, &HARDWARE, target, &device) : (*(const DIRECT3D3VTBL *const *)root3d)->create_device(root3d, &HARDWARE, target, &device, NULL);
    say("device", hr);
    put("\r\n");
    if (hr != 0) {
        ExitProcess(1);
    }
}

static void fill_texture(const DWORD *format) {
    static const DWORD TEXELS[16] = {
        0xff102030u, 0x80f04080u, 0x40a0c0e0u, 0xff3060f0u, 0x00ff8040u, 0xffffffffu, 0xc0208060u, 0x20c01010u,
        0xffe0e020u, 0x9040a0ffu, 0xff000000u, 0x7090d050u, 0xff6010b0u, 0x30ffc080u, 0xff20f0a0u, 0xe0807060u,
    };
    static const GUID TEXTURE2 = {0x93281502u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
    BYTE *pixels;
    DWORD i;
    texture_surface = video(TEXTURE, format, 4);
    pixels = open_pixels(texture_surface);
    for (i = 0; i < 16; i++) {
        store(pixels + i / 4 * got[4] + i % 4 * 4, 4, TEXELS[i]);
    }
    close_pixels(texture_surface);
    say("texture", ((CALL3)SLOT(texture_surface, 0))(texture_surface, &TEXTURE2, &texture));
    if (version_now == 0) {
        say("handle", (*(const DIRECT3DTEXTURE2VTBL *const *)texture)->get_handle(texture, device, &handle));
    }
    put("\r\n");
}

static void textured(int on) {
    if (version_now == 0) {
        STATE(1, on ? handle : 0);
    } else {
        ON(DEVICE3, device, set_texture)(device, 0, on ? texture : NULL);
    }
}

static void filtered(DWORD filter) {
    if (version_now == 0) {
        STATE(17, filter);
        STATE(18, filter);
    } else {
        STAGE(16, filter);
        STAGE(17, filter);
    }
}

static void cleared(const char *name, DWORD kind, const struct placed *vertices, DWORD count) {
    static const LONG WHOLE[4] = {0, 0, SIDE, SIDE};
    VIEW(view, clear)(view, 1, WHOLE, 2);
    scene(name, kind, FORM, vertices, count, 0);
}

#define WHITE 0xffffffffu

static const struct placed PLAIN_TRI[3] = {
    {{0.3f, 1.2f, 0.5f, 1.0f}, 0xffff0000u, 0xff000000u, {0.0f, 0.0f}},
    {{14.7f, 2.5f, 0.5f, 1.0f}, 0x8000ff00u, 0xff000000u, {1.0f, 0.0f}},
    {{5.1f, 13.9f, 0.5f, 1.0f}, 0x400000ffu, 0xff000000u, {0.0f, 1.0f}},
};
/* 辺を共有する二つの三角形 (整数の座標と半分の座標)。 */
static const struct placed SHARED[6] = {
    {{1.0f, 1.0f, 0.5f, 1.0f}, 0xffff0000u, 0, {0, 0}}, {{9.0f, 1.0f, 0.5f, 1.0f}, 0xffff0000u, 0, {0, 0}}, {{1.0f, 9.0f, 0.5f, 1.0f}, 0xffff0000u, 0, {0, 0}},
    {{9.0f, 1.0f, 0.5f, 1.0f}, 0xff00ff00u, 0, {0, 0}}, {{9.0f, 9.0f, 0.5f, 1.0f}, 0xff00ff00u, 0, {0, 0}}, {{1.0f, 9.0f, 0.5f, 1.0f}, 0xff00ff00u, 0, {0, 0}},
};
static const struct placed PERSPECTIVE[4] = {
    {{0.0f, 0.0f, 0.2f, 1.0f}, WHITE, 0, {0.0f, 0.0f}},
    {{16.0f, 0.0f, 0.8f, 0.25f}, 0xff8040c0u, 0, {2.0f, 0.0f}},
    {{0.0f, 16.0f, 0.2f, 0.5f}, 0x80ffffffu, 0, {-0.5f, 1.5f}},
    {{16.0f, 16.0f, 0.8f, 1.0f}, WHITE, 0, {1.0f, 2.0f}},
};
/* 同じ矩形で、深度が交わる二枚。 */
static const struct placed NEAR_FAR[6] = {
    {{2.0f, 2.0f, 0.1f, 1.0f}, 0xffff0000u, 0, {0, 0}}, {{14.0f, 2.0f, 0.9f, 1.0f}, 0xffff0000u, 0, {0, 0}}, {{2.0f, 14.0f, 0.5f, 1.0f}, 0xffff0000u, 0, {0, 0}},
    {{2.0f, 2.0f, 0.5f, 1.0f}, 0xff00ff00u, 0, {0, 0}}, {{14.0f, 2.0f, 0.5f, 1.0f}, 0xff00ff00u, 0, {0, 0}}, {{2.0f, 14.0f, 0.5f, 1.0f}, 0xff00ff00u, 0, {0, 0}},
};
static const struct placed LINES[6] = {
    {{1.0f, 1.0f, 0.5f, 1.0f}, WHITE, 0, {0, 0}}, {{14.0f, 4.0f, 0.5f, 1.0f}, 0xffff0000u, 0, {0, 0}},
    {{2.5f, 14.5f, 0.5f, 1.0f}, WHITE, 0, {0, 0}}, {{2.5f, 5.5f, 0.5f, 1.0f}, WHITE, 0, {0, 0}},
    {{5.0f, 8.0f, 0.5f, 1.0f}, WHITE, 0, {0, 0}}, {{15.0f, 15.0f, 0.5f, 1.0f}, WHITE, 0, {0, 0}},
};
static const struct placed FOGGED[3] = {
    {{0.0f, 0.0f, 0.5f, 1.0f}, WHITE, 0x00000000u, {0, 0}},
    {{16.0f, 0.0f, 0.5f, 1.0f}, WHITE, 0xff000000u, {0, 0}},
    {{0.0f, 16.0f, 0.5f, 1.0f}, WHITE, 0x80402010u, {0, 0}},
};


static void shapes(void) {
    static const DWORD STATES[] = {1, 7, 9, 14, 15, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 34, 41, 47};
    DWORD i;
    for (i = 0; i < sizeof STATES / 4; i++) {
        DWORD back = 0x5a5a5a5a;
        DEVICE(get_render_state)(device, STATES[i], &back);
        put("rs ");
        put_hex(STATES[i]);
        line("", back);
    }
    STATE(22, 1);
    STATE(7, 0);
    cleared("plain", 4, PLAIN_TRI, 3);
    STATE(26, 1);
    cleared("dither", 4, PLAIN_TRI, 3);
    STATE(26, 0);
    STATE(9, 1);
    cleared("flat", 4, PLAIN_TRI, 3);
    STATE(9, 2);
    cleared("shared", 4, SHARED, 6);
    cleared("lines", 2, LINES, 6);
    cleared("points", 1, PLAIN_TRI, 3);
    cleared("fan", 6, PERSPECTIVE, 4);
    STATE(8, 2);
    cleared("wire", 4, PLAIN_TRI, 3);
    STATE(8, 3);
    STATE(27, 1);
    STATE(19, 5);
    STATE(20, 6);
    cleared("blend", 4, PLAIN_TRI, 3);
    STATE(19, 2);
    STATE(20, 2);
    cleared("add", 4, PLAIN_TRI, 3);
    STATE(27, 0);
    STATE(19, 2);
    STATE(20, 1);
    STATE(15, 1);
    STATE(24, 0x80);
    STATE(25, 7);
    cleared("alphatest", 4, PLAIN_TRI, 3);
    STATE(15, 0);
    STATE(7, 1);
    cleared("depth", 4, NEAR_FAR, 6);
    STATE(14, 0);
    cleared("zwrite-off", 4, NEAR_FAR, 6);
    STATE(14, 1);
    STATE(7, 0);
    STATE(28, 1);
    STATE(34, 0x00204080u);
    cleared("fog-vertex", 4, FOGGED, 3);
    STATE(28, 0);
    STATE(29, 1);
    cleared("specular", 4, FOGGED, 3);
    STATE(29, 0);
    textured(1);
    filtered(1);
    cleared("tex-point", 5, PERSPECTIVE, 4);
    filtered(2);
    cleared("tex-linear", 5, PERSPECTIVE, 4);
}

/* 境の色と、遠近の有無と、透明さを持たないテクスチャの混ぜ方。 */
static void edges(void) {
    static const DWORD BLENDS[] = {1, 2, 3, 4, 5, 6, 7, 8};
    DWORD i;
    if (version_now == 0) {
        STATE(43, 0x80204060u);
        STATE(44, 4);
        STATE(45, 4);
    } else {
        STAGE(15, 0x80204060u);
        STAGE(12, 4);
    }
    cleared("border", 5, PERSPECTIVE, 4);
    if (version_now == 0) {
        STATE(44, 1);
        STATE(45, 1);
    } else {
        STAGE(12, 1);
    }
    STATE(4, 0);
    cleared("affine", 5, PERSPECTIVE, 4);
    STATE(4, 1);
    cleared("perspective", 5, PERSPECTIVE, 4);
    word("end", release(texture));
    word("end", release(texture_surface));
    fill_texture(SOFT_COLOR.format);
    textured(1);
    STATE(27, 1);
    STATE(19, 5);
    STATE(20, 6);
    for (i = 0; i < sizeof BLENDS / 4; i++) {
        STATE(21, 1);
        STATE(21, BLENDS[i]);
        cleared("opaque", 5, PERSPECTIVE, 4);
    }
    /* 覚えるだけの値は、直前の混ぜ方のまま描くか。 */
    for (i = 5; i <= 6; i++) {
        STATE(21, 8);
        STATE(21, i);
        cleared("after-add", 5, PERSPECTIVE, 4);
        STATE(21, 2);
        STATE(21, i);
        cleared("after-modulate", 5, PERSPECTIVE, 4);
    }
    STATE(27, 0);
    for (i = 0; i < sizeof BLENDS / 4; i++) {
        STATE(21, 2);
        STATE(21, BLENDS[i]);
        cleared("solid", 5, PERSPECTIVE, 4);
    }
    filtered(1);
    STATE(27, 1);
    STATE(21, 1);
    cleared("point-blended", 5, PERSPECTIVE, 4);
    STATE(27, 0);
    cleared("point-solid", 5, PERSPECTIVE, 4);
    filtered(2);
    textured(0);
}

/* v2 は TEXTUREMAPBLEND、v3 は段の演算。 */
static void blends(void) {
    DWORD i;
    if (version_now == 0) {
        for (i = 1; i <= 8; i++) {
            STATE(21, i);
            cleared("mapblend", 5, PERSPECTIVE, 4);
        }
        STATE(21, 2);
        for (i = 2; i <= 4; i++) {
            STATE(44, i);
            STATE(45, i);
            cleared("address", 5, PERSPECTIVE, 4);
        }
    } else {
        for (i = 2; i <= 13; i++) {
            STAGE(1, i);
            STAGE(4, i);
            cleared("op", 5, PERSPECTIVE, 4);
        }
        STAGE(1, 4);
        STAGE(4, 2);
        for (i = 2; i <= 4; i++) {
            STAGE(12, i);
            cleared("address", 5, PERSPECTIVE, 4);
        }
    }
}

void entry(void) {
    DWORD version;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6hal: start\r\n");
    open_all(OLD);
    for (version = 0; version < 2; version++) {
        open_hardware(version);
        put(at->name);
        put("\r\n");
        open_view();
        fill_texture(TEXELS_FORM.format);
        shapes();
        blends();
        edges();
        word("end", release(view));
        word("end", release(texture));
        word("end", release(texture_surface));
        close_version();
    }
    put("d3d6hal: exit\r\n");
    ExitProcess(42);
}
