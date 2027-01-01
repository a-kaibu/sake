/*
 * Direct3D 7 の HAL の装置の DrawPrimitive: 画面座標の頂点 (XYZRHW、色二つ、uv 一組) の三角形・線・点の画素と、
 * 混ぜ・深度・テクスチャの補間・霧を測る。描画先は 16 四方の 32 ビット、深度は 16 ビット。
 */
#include "out.h"
#include "ddraw.h"

int _fltused = 0;

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

#define SLOT(object, at) ((*(void ***)(object))[at])
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *TWO)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *THREE)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD kind, DWORD fvf, void *vertices, DWORD count, DWORD flags);
typedef HRESULT(WINAPI *CLEAR)(void *self, DWORD count, void *rects, DWORD flags, DWORD color, DWORD z, DWORD stencil);

typedef struct {
    float x;
    float y;
    float z;
    float rhw;
    DWORD diffuse;
    DWORD specular;
    float u;
    float v;
} VERTEX;

#define FVF 0x1c4
#define SIDE 16
#define BEFORE 0x00123456u

static DDSURFACEDESC2 desc;
static DD *dd;
static void *device;
static SURFACE *target;
static SURFACE *depth;
static SURFACE *texture;

static SURFACE *surface(DWORD caps, DWORD width, DWORD height, DWORD flags, DWORD bits, DWORD red, DWORD green, DWORD blue, DWORD alpha) {
    SURFACE *made = NULL;
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
    desc.flags = 0x1007;
    desc.width = width;
    desc.height = height;
    desc.caps.caps = caps;
    desc.format.size = 32;
    desc.format.flags = flags;
    desc.format.bit_count = bits;
    desc.format.red_mask = red;
    desc.format.green_mask = green;
    desc.format.blue_mask = blue;
    desc.format.alpha_mask = alpha;
    line("surface", (DWORD)dd->vtbl->create_surface(dd, &desc, &made, NULL));
    if (made == NULL) {
        ExitProcess(44);
    }
    return made;
}

static BYTE *lock(SURFACE *made, DWORD flags) {
    HRESULT hr;
    desc.size = sizeof desc;
    hr = made->vtbl->lock(made, NULL, &desc, flags, NULL);
    if (hr != 0) {
        line("lock", (DWORD)hr);
        ExitProcess(45);
    }
    return (BYTE *)desc.surface;
}

static void fill_texture(void) {
    static const DWORD TEXELS[16] = {
        0xff102030u, 0x80f04080u, 0x40a0c0e0u, 0xff3060f0u, 0x00ff8040u, 0xffffffffu, 0xc0208060u, 0x20c01010u,
        0xffe0e020u, 0x9040a0ffu, 0xff000000u, 0x7090d050u, 0xff6010b0u, 0x30ffc080u, 0xff20f0a0u, 0xe0807060u,
    };
    BYTE *bits = lock(texture, 0x21);
    DWORD i;
    for (i = 0; i < 16; i++) {
        ((DWORD *)(bits + i / 4 * (DWORD)desc.pitch))[i % 4] = TEXELS[i];
    }
    texture->vtbl->unlock(texture, NULL);
}

static void state(DWORD index, DWORD value) {
    ((TWO)SLOT(device, 20))(device, index, value);
}

static void stage(DWORD index, DWORD value) {
    ((THREE)SLOT(device, 37))(device, 0, index, value);
}

static void digits(DWORD value) {
    static const char HEX[] = "0123456789abcdef";
    char two[3];
    two[0] = HEX[value >> 4 & 15];
    two[1] = HEX[value & 15];
    two[2] = 0;
    put(two);
}

static void dump(void) {
    BYTE *bits = lock(target, 0x11);
    DWORD x, y;
    for (y = 0; y < SIDE; y++) {
        DWORD any = 0;
        for (x = 0; x < SIDE; x++) {
            DWORD value = ((DWORD *)(bits + y * (DWORD)desc.pitch))[x];
            if ((value & 0xffffff) == BEFORE) {
                if (any) {
                    put(".");
                }
                continue;
            }
            if (!any) {
                put(" ");
                digits(y);
                put("+");
                digits(x);
                put(":");
                any = 1;
            }
            digits(value >> 24);
            digits(value >> 16);
            digits(value >> 8);
            digits(value);
            put(",");
        }
    }
    target->vtbl->unlock(target, NULL);
    put("\r\n");
}

static void scene(const char *name, DWORD kind, const VERTEX *vertices, DWORD count) {
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 3, BEFORE, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
    put(name);
    put(" draw ");
    put_hex((DWORD)((DRAW)SLOT(device, 25))(device, kind, FVF, (void *)vertices, count, 0));
    ((PLAIN)SLOT(device, 6))(device);
    dump();
}

#define WHITE 0xffffffffu

static const VERTEX PLAIN_TRI[3] = {
    {0.3f, 1.2f, 0.5f, 1.0f, 0xffff0000u, 0xff000000u, 0.0f, 0.0f},
    {14.7f, 2.5f, 0.5f, 1.0f, 0x8000ff00u, 0xff000000u, 1.0f, 0.0f},
    {5.1f, 13.9f, 0.5f, 1.0f, 0x400000ffu, 0xff000000u, 0.0f, 1.0f},
};
/* 辺を共有する二つの三角形 (整数の座標と半分の座標)。 */
static const VERTEX SHARED[6] = {
    {1.0f, 1.0f, 0.5f, 1.0f, 0xffff0000u, 0, 0, 0}, {9.0f, 1.0f, 0.5f, 1.0f, 0xffff0000u, 0, 0, 0}, {1.0f, 9.0f, 0.5f, 1.0f, 0xffff0000u, 0, 0, 0},
    {9.0f, 1.0f, 0.5f, 1.0f, 0xff00ff00u, 0, 0, 0}, {9.0f, 9.0f, 0.5f, 1.0f, 0xff00ff00u, 0, 0, 0}, {1.0f, 9.0f, 0.5f, 1.0f, 0xff00ff00u, 0, 0, 0},
};
static const VERTEX PERSPECTIVE[4] = {
    {0.0f, 0.0f, 0.2f, 1.0f, WHITE, 0, 0.0f, 0.0f},
    {16.0f, 0.0f, 0.8f, 0.25f, 0xff8040c0u, 0, 2.0f, 0.0f},
    {0.0f, 16.0f, 0.2f, 0.5f, 0x80ffffffu, 0, -0.5f, 1.5f},
    {16.0f, 16.0f, 0.8f, 1.0f, WHITE, 0, 1.0f, 2.0f},
};
/* 同じ矩形で、深度が交わる二枚。 */
static const VERTEX NEAR_FAR[6] = {
    {2.0f, 2.0f, 0.1f, 1.0f, 0xffff0000u, 0, 0, 0}, {14.0f, 2.0f, 0.9f, 1.0f, 0xffff0000u, 0, 0, 0}, {2.0f, 14.0f, 0.5f, 1.0f, 0xffff0000u, 0, 0, 0},
    {2.0f, 2.0f, 0.5f, 1.0f, 0xff00ff00u, 0, 0, 0}, {14.0f, 2.0f, 0.5f, 1.0f, 0xff00ff00u, 0, 0, 0}, {2.0f, 14.0f, 0.5f, 1.0f, 0xff00ff00u, 0, 0, 0},
};
static const VERTEX LINES[6] = {
    {1.0f, 1.0f, 0.5f, 1.0f, WHITE, 0, 0, 0}, {14.0f, 4.0f, 0.5f, 1.0f, 0xffff0000u, 0, 0, 0},
    {2.5f, 14.5f, 0.5f, 1.0f, WHITE, 0, 0, 0}, {2.5f, 5.5f, 0.5f, 1.0f, WHITE, 0, 0, 0},
    {5.0f, 8.0f, 0.5f, 1.0f, WHITE, 0, 0, 0}, {15.0f, 15.0f, 0.5f, 1.0f, WHITE, 0, 0, 0},
};
static const VERTEX FOGGED[3] = {
    {0.0f, 0.0f, 0.5f, 1.0f, WHITE, 0x00000000u, 0, 0},
    {16.0f, 0.0f, 0.5f, 1.0f, WHITE, 0xff000000u, 0, 0},
    {0.0f, 16.0f, 0.5f, 1.0f, WHITE, 0x80402010u, 0, 0},
};

/* 16 ビットのテクスチャ (4 四方)。 */
static SURFACE *narrow_texture(DWORD flags, DWORD red, DWORD green, DWORD blue, DWORD alpha) {
    SURFACE *made = surface(0x5000, 4, 4, flags, 16, red, green, blue, alpha);
    BYTE *bits = lock(made, 0x21);
    DWORD i;
    for (i = 0; i < 16; i++) {
        ((unsigned short *)(bits + i / 4 * (DWORD)desc.pitch))[i % 4] = (unsigned short)(i * 0x1357u + 0x8421u);
    }
    made->vtbl->unlock(made, NULL);
    return made;
}

static const VERTEX BACK[4] = {
    {0.0f, 0.0f, 0.5f, 1.0f, 0x80406080u, 0, 0.0f, 0.0f},
    {16.0f, 0.0f, 0.5f, 1.0f, 0xc0c08040u, 0, 1.0f, 0.0f},
    {0.0f, 16.0f, 0.5f, 1.0f, 0x2020a0e0u, 0, 0.0f, 1.0f},
    {16.0f, 16.0f, 0.5f, 1.0f, 0xffe0e0e0u, 0, 1.0f, 1.0f},
};

/* 背景を一枚塗ってから、透けた三角形を重ねる。 */
static void over(const char *name, DWORD source, DWORD dest) {
    char full[16];
    DWORD i;
    for (i = 0; name[i] != 0; i++) {
        full[i] = name[i];
    }
    full[i] = 0;
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 3, 0x40503010u, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
    state(19, source);
    state(20, dest);
    put(full);
    put(" draw ");
    put_hex((DWORD)((DRAW)SLOT(device, 25))(device, 4, FVF, (void *)PLAIN_TRI, 3, 0));
    ((PLAIN)SLOT(device, 6))(device);
    dump();
}

static void more(void) {
    static const unsigned short ORDER[9] = {0, 1, 2, 2, 1, 3, 3, 0, 1};
    typedef HRESULT(WINAPI *INDEXED)(void *self, DWORD kind, DWORD fvf, void *vertices, DWORD count, unsigned short *indices, DWORD index_count, DWORD flags);
    DWORD i;
    SURFACE *narrow[4];
    static const char *const BLENDS[10] = {"one-zero", "srccolor", "invsrccolor", "srcalpha", "invsrcalpha", "destalpha", "invdestalpha", "destcolor", "invdestcolor", "alphasat"};
    static const DWORD COMPARES[8] = {1, 2, 3, 4, 5, 6, 7, 8};
    state(22, 1);
    state(7, 0);
    state(27, 1);
    stage(1, 4);
    stage(2, 2);
    stage(3, 1);
    stage(12, 1);
    stage(16, 1);
    stage(17, 1);
    ((TWO)SLOT(device, 35))(device, 0, 0);
    for (i = 0; i < 10; i++) {
        over(BLENDS[i], i + 2, 1);
    }
    for (i = 0; i < 10; i++) {
        over(BLENDS[i], 2, i + 2);
    }
    state(27, 0);
    state(7, 1);
    for (i = 0; i < 8; i++) {
        state(23, COMPARES[i]);
        scene("zfunc", 4, NEAR_FAR, 6);
    }
    state(23, 4);
    state(14, 0);
    scene("zwrite-off", 4, NEAR_FAR, 6);
    state(14, 1);
    state(7, 0);
    ((TWO)SLOT(device, 35))(device, 0, (DWORD)texture);
    state(60, 0x80c06030u);
    for (i = 1; i <= 13; i++) {
        stage(1, i < 2 ? 2 : i);
        stage(4, i < 2 ? 2 : i);
        scene("op", 5, PERSPECTIVE, 4);
    }
    stage(1, 4);
    stage(4, 2);
    stage(3, 3);
    scene("factor", 5, PERSPECTIVE, 4);
    stage(3, 1);
    narrow[0] = narrow_texture(0x40, 0xf800, 0x7e0, 0x1f, 0);
    narrow[1] = narrow_texture(0x40, 0x7c00, 0x3e0, 0x1f, 0);
    narrow[2] = narrow_texture(0x41, 0x7c00, 0x3e0, 0x1f, 0x8000);
    narrow[3] = narrow_texture(0x41, 0xf00, 0xf0, 0xf, 0xf000);
    stage(1, 2);
    stage(4, 2);
    for (i = 0; i < 4; i++) {
        ((TWO)SLOT(device, 35))(device, 0, (DWORD)narrow[i]);
        stage(16, 1);
        stage(17, 1);
        scene("narrow-point", 5, BACK, 4);
        stage(16, 2);
        stage(17, 2);
        scene("narrow-linear", 5, BACK, 4);
    }
    ((TWO)SLOT(device, 35))(device, 0, 0);
    stage(1, 3);
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 3, BEFORE, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
    put("indexed draw ");
    put_hex((DWORD)((INDEXED)SLOT(device, 26))(device, 4, FVF, (void *)BACK, 4, (unsigned short *)ORDER, 9, 0));
    ((PLAIN)SLOT(device, 6))(device);
    dump();
}

static void scenes(void) {
    static const DWORD STATES[] = {7, 14, 15, 19, 20, 22, 23, 24, 25, 26, 27, 28, 29, 34, 35, 137};
    DWORD i;
    for (i = 0; i < sizeof STATES / 4; i++) {
        DWORD back = 0x5a5a5a5a;
        ((HRESULT(WINAPI *)(void *, DWORD, DWORD *))SLOT(device, 21))(device, STATES[i], &back);
        put("rs ");
        put_hex(STATES[i]);
        line("", back);
    }
    state(137, 0);
    state(22, 1);
    state(7, 0);
    ((TWO)SLOT(device, 35))(device, 0, 0);
    scene("plain", 4, PLAIN_TRI, 3);
    state(26, 1);
    scene("dither", 4, PLAIN_TRI, 3);
    state(26, 0);
    state(9, 1);
    scene("flat", 4, PLAIN_TRI, 3);
    state(9, 2);
    scene("shared", 4, SHARED, 6);
    scene("lines", 2, LINES, 6);
    scene("points", 1, PLAIN_TRI, 3);
    scene("fan", 6, PERSPECTIVE, 4);
    state(8, 2);
    scene("wire", 4, PLAIN_TRI, 3);
    state(8, 3);
    state(27, 1);
    state(19, 5);
    state(20, 6);
    scene("blend", 4, PLAIN_TRI, 3);
    state(19, 2);
    state(20, 2);
    scene("add", 4, PLAIN_TRI, 3);
    state(27, 0);
    state(15, 1);
    state(24, 0x80);
    state(25, 7);
    scene("alphatest", 4, PLAIN_TRI, 3);
    state(15, 0);
    state(7, 1);
    scene("depth", 4, NEAR_FAR, 6);
    state(7, 0);
    state(28, 1);
    state(34, 0x00204080u);
    scene("fog-vertex", 4, FOGGED, 3);
    state(28, 0);
    state(29, 1);
    scene("specular", 4, FOGGED, 3);
    state(29, 0);
    ((TWO)SLOT(device, 35))(device, 0, (DWORD)texture);
    stage(16, 1);
    stage(17, 1);
    scene("tex-point", 5, PERSPECTIVE, 4);
    stage(16, 2);
    stage(17, 2);
    scene("tex-linear", 5, PERSPECTIVE, 4);
    stage(12, 3);
    scene("tex-clamp", 5, PERSPECTIVE, 4);
    stage(12, 2);
    scene("tex-mirror", 5, PERSPECTIVE, 4);
    stage(15, 0x80204060u);
    stage(12, 4);
    scene("tex-border", 5, PERSPECTIVE, 4);
    stage(15, 0);
    stage(12, 1);
    stage(1, 2);
    scene("tex-select", 5, PERSPECTIVE, 4);
    stage(1, 3);
    stage(2, 0);
    scene("tex-diffuse", 5, PERSPECTIVE, 4);
    stage(1, 4);
    stage(2, 2);
    state(22, 2);
    scene("cull-cw", 5, PERSPECTIVE, 4);
    state(22, 3);
    scene("cull-ccw", 5, PERSPECTIVE, 4);
}

void entry(void) {
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7haltri: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    target = surface(0x6000, SIDE, SIDE, 0x40, 32, 0xff0000, 0xff00, 0xff, 0);
    depth = surface(0x20000 | 0x4000, SIDE, SIDE, 0x400, 16, 0, 0xffff, 0, 0);
    line("attach", (DWORD)target->vtbl->add_attached_surface(target, depth));
    line("device", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_HAL, target, &device));
    if (device == NULL) {
        ExitProcess(46);
    }
    texture = surface(0x5000, 4, 4, 0x41, 32, 0xff0000, 0xff00, 0xff, 0xff000000u);
    fill_texture();
    scenes();
    more();
    line("release", (DWORD)((PLAIN)SLOT(device, 2))(device));
    put("d3d7haltri: exit\r\n");
    ExitProcess(42);
}
