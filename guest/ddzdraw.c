/*
 * Direct3D 7 のソフトウェアの装置 (RGB Emulation と MMX Emulation) ごと、列挙される深度の形式ごとの深度テストの細かさ、深度の面に残るバイト、ステンシルの比較と操作。
 *
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。描画先と深度の面だけを作り、面の間の転送はしない。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_MMX = {0x881949a1u, 0xd6f3, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};

typedef HRESULT(WINAPI *CALL1)(void *self);
typedef HRESULT(WINAPI *ENUM)(void *self, const GUID *guid, void *callback, void *context);
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
typedef HRESULT(WINAPI *CLEAR)(void *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);
typedef HRESULT(WINAPI *STATE)(void *self, DWORD state, DWORD value);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD type, DWORD fvf, void *vertices, DWORD count, DWORD flags);
#define SLOT(object, at) ((*(void ***)(object))[at])

#define D3DRENDERSTATE_ZENABLE 7u
#define D3DRENDERSTATE_ZWRITEENABLE 14u
#define D3DRENDERSTATE_CULLMODE 22u
#define D3DRENDERSTATE_ZFUNC 23u
#define D3DRENDERSTATE_STENCILENABLE 52u
#define D3DRENDERSTATE_STENCILFAIL 53u
#define D3DRENDERSTATE_STENCILZFAIL 54u
#define D3DRENDERSTATE_STENCILPASS 55u
#define D3DRENDERSTATE_STENCILFUNC 56u
#define D3DRENDERSTATE_STENCILREF 57u
#define D3DRENDERSTATE_STENCILMASK 58u
#define D3DRENDERSTATE_STENCILWRITEMASK 59u
#define CMP_LESS 2u
#define CMP_EQUAL 3u
#define CMP_ALWAYS 8u
#define ONE_F 0x3f800000u
#define HALF_F 0x3f000000u

typedef struct {
    DWORD x;
    DWORD y;
    DWORD z;
    DWORD rhw;
    DWORD color;
} VERTEX;

static DDPIXELFORMAT depths[16];
static DWORD depth_count;

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static HRESULT WINAPI each_depth(DDPIXELFORMAT *format, void *context) {
    (void)context;
    if (depth_count < 16) {
        depths[depth_count++] = *format;
    }
    return 1;
}

static SURFACE *make(DD *dd, DWORD caps, const DDPIXELFORMAT *format) {
    static DDSURFACEDESC2 desc;
    SURFACE *made = NULL;
    zero(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = 0x1007;
    desc.width = 16;
    desc.height = 16;
    desc.caps.caps = caps;
    if (format != NULL) {
        desc.format = *format;
    } else {
        desc.format.size = 32;
        desc.format.flags = 0x40;
        desc.format.bit_count = 32;
        desc.format.red_mask = 0xff0000;
        desc.format.green_mask = 0xff00;
        desc.format.blue_mask = 0xff;
    }
    dd->vtbl->create_surface(dd, &desc, &made, NULL);
    return made;
}

/* 面の (x, y) の画素の先頭 4 バイト。`bits` が 32 より小さければその幅だけ。 */
static DWORD peek(SURFACE *surface, DWORD x, DWORD y, HRESULT *hr) {
    static DDSURFACEDESC2 desc;
    DWORD value = 0;
    DWORD i;
    DWORD width;
    zero(&desc, sizeof desc);
    desc.size = sizeof desc;
    *hr = surface->vtbl->lock(surface, NULL, &desc, 0, NULL);
    if (*hr != 0) {
        return 0;
    }
    width = desc.format.bit_count / 8;
    for (i = 0; i < width; i++) {
        value |= (DWORD)((const BYTE *)desc.surface)[y * (DWORD)desc.pitch + x * width + i] << (8 * i);
    }
    surface->vtbl->unlock(surface, NULL);
    return value;
}

/* 面全体を覆う三角形を、深度 `z` (float のビット) と色 `color` で描く。 */
static void draw(void *device, DWORD z, DWORD color) {
    static VERTEX v[3];
    DWORD i;
    v[0].x = 0xc1800000u; /* -16 */
    v[0].y = 0xc1800000u;
    v[1].x = 0x42800000u; /* 64 */
    v[1].y = 0xc1800000u;
    v[2].x = 0xc1800000u;
    v[2].y = 0x42800000u;
    for (i = 0; i < 3; i++) {
        v[i].z = z;
        v[i].rhw = ONE_F;
        v[i].color = color;
    }
    ((CALL1)SLOT(device, 5))(device);
    ((DRAW)SLOT(device, 25))(device, 4, 0x44u, v, 3, 0);
    ((CALL1)SLOT(device, 6))(device);
}

static void state(void *device, DWORD name, DWORD value) {
    ((STATE)SLOT(device, 20))(device, name, value);
}

static HRESULT clear(void *device, DWORD flags, DWORD color, DWORD z, DWORD stencil) {
    return ((CLEAR)SLOT(device, 10))(device, 0, NULL, flags, color, z, stencil);
}

/* 深度 0.5 の赤の上に、深度 `z` の緑を `func` で描いたときの画素。 */
static void compare(void *device, SURFACE *target, const char *name, DWORD func, DWORD z) {
    HRESULT hr;
    clear(device, 3, 0, ONE_F, 0);
    state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
    draw(device, HALF_F, 0xffff0000u);
    state(device, D3DRENDERSTATE_ZFUNC, func);
    draw(device, z, 0xff00ff00u);
    word(name, peek(target, 3, 3, &hr) & 0xffffffu);
}

/* ステンシルの値が 0・1・4・5・6・fe・ff のどれかを、EQUAL で通る値として読む。 */
static DWORD stencil_value(void *device, SURFACE *target) {
    static const DWORD CANDIDATES[] = {0, 1, 4, 5, 6, 0xfe, 0xff};
    DWORD i;
    HRESULT hr;
    state(device, D3DRENDERSTATE_STENCILFAIL, 1);
    state(device, D3DRENDERSTATE_STENCILZFAIL, 1);
    state(device, D3DRENDERSTATE_STENCILPASS, 1);
    state(device, D3DRENDERSTATE_STENCILFUNC, CMP_EQUAL);
    state(device, D3DRENDERSTATE_STENCILMASK, 0xff);
    state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
    for (i = 0; i < sizeof CANDIDATES / sizeof CANDIDATES[0]; i++) {
        clear(device, 1, 0, ONE_F, 0);
        state(device, D3DRENDERSTATE_STENCILREF, CANDIDATES[i]);
        draw(device, HALF_F, 0xffffffffu);
        if ((peek(target, 3, 3, &hr) & 0xffffffu) != 0) {
            return CANDIDATES[i];
        }
    }
    return 0x100;
}

static void stencil(void *device, SURFACE *target) {
    static const DWORD STARTS[] = {0, 5, 0xff};
    DWORD op;
    DWORD s;
    state(device, D3DRENDERSTATE_STENCILENABLE, 1);
    state(device, D3DRENDERSTATE_STENCILWRITEMASK, 0xff);
    for (op = 1; op <= 8; op++) {
        put("    pass.op");
        put_hex(op);
        for (s = 0; s < 3; s++) {
            clear(device, 6, 0, ONE_F, STARTS[s]);
            state(device, D3DRENDERSTATE_STENCILPASS, op);
            state(device, D3DRENDERSTATE_STENCILFUNC, CMP_ALWAYS);
            state(device, D3DRENDERSTATE_STENCILREF, 4);
            state(device, D3DRENDERSTATE_STENCILMASK, 0xff);
            state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
            draw(device, HALF_F, 0xffffffffu);
            word("v", stencil_value(device, target));
        }
        put("\r\n");
    }
    put("    fail.zfail");
    /* 比較に落ちたとき STENCILFAIL、深度に落ちたとき STENCILZFAIL。 */
    clear(device, 6, 0, ONE_F, 5);
    state(device, D3DRENDERSTATE_STENCILFAIL, 7);
    state(device, D3DRENDERSTATE_STENCILFUNC, 1);
    draw(device, HALF_F, 0xffffffffu);
    word("fail", stencil_value(device, target));
    clear(device, 6, 0, 0, 5);
    state(device, D3DRENDERSTATE_STENCILZFAIL, 7);
    state(device, D3DRENDERSTATE_STENCILFUNC, CMP_ALWAYS);
    state(device, D3DRENDERSTATE_ZFUNC, CMP_LESS);
    draw(device, HALF_F, 0xffffffffu);
    word("zfail", stencil_value(device, target));
    /* 比較の順: ref 4・格納 5 の LESS (ref < 値) と、マスク。 */
    clear(device, 6, 0, ONE_F, 5);
    state(device, D3DRENDERSTATE_STENCILFAIL, 1);
    state(device, D3DRENDERSTATE_STENCILZFAIL, 1);
    state(device, D3DRENDERSTATE_STENCILPASS, 1);
    state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
    state(device, D3DRENDERSTATE_STENCILFUNC, CMP_LESS);
    state(device, D3DRENDERSTATE_STENCILREF, 4);
    {
        HRESULT hr;
        clear(device, 1, 0, ONE_F, 0);
        draw(device, HALF_F, 0xffffffffu);
        word("less", peek(target, 3, 3, &hr) & 0xffffffu);
        state(device, D3DRENDERSTATE_STENCILMASK, 4);
        state(device, D3DRENDERSTATE_STENCILFUNC, CMP_EQUAL);
        clear(device, 1, 0, ONE_F, 0);
        draw(device, HALF_F, 0xffffffffu);
        word("masked", peek(target, 3, 3, &hr) & 0xffffffu);
    }
    put("\r\n    writemask");
    state(device, D3DRENDERSTATE_STENCILMASK, 0xff);
    clear(device, 6, 0, ONE_F, 5);
    state(device, D3DRENDERSTATE_STENCILWRITEMASK, 1);
    state(device, D3DRENDERSTATE_STENCILPASS, 2);
    state(device, D3DRENDERSTATE_STENCILFUNC, CMP_ALWAYS);
    draw(device, HALF_F, 0xffffffffu);
    word("zeroed", stencil_value(device, target));
    put("\r\n");
    state(device, D3DRENDERSTATE_STENCILWRITEMASK, 0xff);
    state(device, D3DRENDERSTATE_STENCILENABLE, 0);
}

/* 深度のテストを切ってステンシルだけを使う描画の、深度の面に残るバイトとステンシルの値。 */
static void zoff(void *device, SURFACE *target, SURFACE *depth) {
    HRESULT hr;
    state(device, D3DRENDERSTATE_STENCILENABLE, 1);
    state(device, D3DRENDERSTATE_ZENABLE, 0);
    clear(device, 6, 0, HALF_F, 5);
    state(device, D3DRENDERSTATE_STENCILFUNC, CMP_ALWAYS);
    state(device, D3DRENDERSTATE_STENCILPASS, 7);
    draw(device, 0x3e800000u, 0xffffffffu);
    put("    zoff");
    word("depth", peek(depth, 3, 3, &hr));
    state(device, D3DRENDERSTATE_STENCILFUNC, 1);
    state(device, D3DRENDERSTATE_STENCILFAIL, 7);
    clear(device, 1, 0, ONE_F, 0);
    draw(device, 0x3e800000u, 0xffffffffu);
    word("failed", peek(depth, 3, 3, &hr));
    word("pixel", peek(target, 3, 3, &hr) & 0xffffffu);
    put("\r\n");
    state(device, D3DRENDERSTATE_STENCILFAIL, 1);
    state(device, D3DRENDERSTATE_STENCILPASS, 1);
    state(device, D3DRENDERSTATE_STENCILFUNC, CMP_ALWAYS);
    state(device, D3DRENDERSTATE_ZENABLE, 1);
    state(device, D3DRENDERSTATE_STENCILENABLE, 0);
}

static void with(DD *dd, void *d3d, const GUID *guid, DWORD memory, const DDPIXELFORMAT *format) {
    SURFACE *target = make(dd, 0x2040u | memory, NULL);
    SURFACE *depth = make(dd, 0x20000u | memory, format);
    void *device = NULL;
    HRESULT hr;
    put("  format");
    word("flags", format->flags);
    word("bits", format->bit_count);
    word("zmask", format->green_mask);
    word("smask", format->blue_mask);
    if (target == NULL || depth == NULL) {
        put(" missing\r\n");
        return;
    }
    target->vtbl->add_attached_surface(target, depth);
    hr = ((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &device);
    word("device", (DWORD)hr);
    put("\r\n");
    if (hr == 0) {
        DWORD value;
        state(device, D3DRENDERSTATE_CULLMODE, 1);
        state(device, D3DRENDERSTATE_ZENABLE, 1);
        state(device, D3DRENDERSTATE_ZWRITEENABLE, 1);
        put("    cleared");
        clear(device, 3, 0, ONE_F, 0);
        value = peek(depth, 3, 3, &hr);
        word("lock", (DWORD)hr);
        word("one", value);
        clear(device, 3, 0, HALF_F, 0);
        word("half", peek(depth, 3, 3, &hr));
        clear(device, 3, 0, 0, 0);
        word("zero", peek(depth, 3, 3, &hr));
        clear(device, 3, 0, 0x3eaaaaabu, 0);
        word("third", peek(depth, 3, 3, &hr));
        if (format->flags & 0x4000u) {
            clear(device, 6, 0, HALF_F, 0x5a5);
            word("stencil", peek(depth, 3, 3, &hr));
            clear(device, 2, 0, ONE_F, 0);
            word("zonly", peek(depth, 3, 3, &hr));
            clear(device, 4, 0, 0, 0x3c);
            word("sonly", peek(depth, 3, 3, &hr));
        }
        put("\r\n    drawn");
        clear(device, 3, 0, ONE_F, 0);
        state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
        draw(device, HALF_F, 0xffff0000u);
        word("half", peek(depth, 3, 3, &hr));
        draw(device, 0x3eaaaaabu, 0xffff0000u);
        word("third", peek(depth, 3, 3, &hr));
        draw(device, ONE_F, 0xffff0000u);
        word("one", peek(depth, 3, 3, &hr));
        put("\r\n    less");
        /* 0.5 から下へ 2^-16・2^-20・2^-23・2^-24・2^-25 だけ離した深度。 */
        compare(device, target, "same", CMP_LESS, HALF_F);
        compare(device, target, "d16", CMP_LESS, 0x3efffe00u);
        compare(device, target, "d20", CMP_LESS, 0x3effffe0u);
        compare(device, target, "d23", CMP_LESS, 0x3efffffcu);
        compare(device, target, "d24", CMP_LESS, 0x3efffffeu);
        compare(device, target, "d25", CMP_LESS, 0x3effffffu);
        put("\r\n    equal");
        compare(device, target, "same", CMP_EQUAL, HALF_F);
        compare(device, target, "d16", CMP_EQUAL, 0x3efffe00u);
        compare(device, target, "d24", CMP_EQUAL, 0x3efffffeu);
        put("\r\n");
        if (format->flags & 0x4000u) {
            stencil(device, target);
            zoff(device, target, depth);
        }
        ((CALL1)SLOT(device, 2))(device);
    }
    target->vtbl->delete_attached_surface(target, 0, depth);
    depth->vtbl->release(depth);
    target->vtbl->release(target);
}

/* ステンシルの無い深度の面での TARGET と STENCIL の Clear が、色を塗るか。 */
static void refused(DD *dd, void *d3d, const GUID *guid, DWORD memory) {
    SURFACE *target = make(dd, 0x2040u | memory, NULL);
    SURFACE *depth = make(dd, 0x20000u | memory, &depths[0]);
    void *device = NULL;
    HRESULT hr;
    if (target == NULL || depth == NULL) {
        return;
    }
    target->vtbl->add_attached_surface(target, depth);
    if (((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &device) == 0) {
        put("  refused");
        clear(device, 1, 0xff0000ffu, ONE_F, 0);
        word("hr", (DWORD)clear(device, 5, 0xffff0000u, ONE_F, 0));
        word("pixel", peek(target, 3, 3, &hr) & 0xffffffu);
        word("alone", (DWORD)clear(device, 4, 0, ONE_F, 0));
        word("both", (DWORD)clear(device, 6, 0, ONE_F, 0));
        put("\r\n");
        ((CALL1)SLOT(device, 2))(device);
    }
    target->vtbl->delete_attached_surface(target, 0, depth);
    depth->vtbl->release(depth);
    target->vtbl->release(target);
}

static void kind(const char *name, DD *dd, void *d3d, const GUID *guid, DWORD memory) {
    DWORD i;
    put(name);
    put("\r\n");
    depth_count = 0;
    ((ENUM)SLOT(d3d, 6))(d3d, guid, (void *)each_depth, NULL);
    refused(dd, d3d, guid, memory);
    for (i = 0; i < depth_count; i++) {
        with(dd, d3d, guid, memory, &depths[i]);
    }
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddzdraw: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    kind("rgb", dd, d3d, &GUID_RGB, 0x800u);
    kind("mmx", dd, d3d, &GUID_MMX, 0x800u);
    put("ddzdraw: exit\r\n");
    ExitProcess(42);
}
