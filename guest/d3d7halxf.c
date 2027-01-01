/*
 * Direct3D 7 の HAL と T&L HAL の装置で、変換する頂点 (XYZ) の描画: 行列、切り取り、光、材料、頂点と表の霧。
 * 描画先は 16 四方の 32 ビット、深度は 16 ビット。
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

static const GUID GUID_TNL = {0xf5049e78u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

typedef HRESULT(WINAPI *ONE)(void *self, DWORD a);

static void matrix(DWORD which, const float *words) {
    ((TWO)SLOT(device, 11))(device, which, (DWORD)words);
}

static void scene(const char *name, DWORD kind, DWORD fvf, const void *vertices, DWORD count) {
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 3, BEFORE, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
    put(name);
    put(" draw ");
    put_hex((DWORD)((DRAW)SLOT(device, 25))(device, kind, fvf, (void *)vertices, count, 0));
    ((PLAIN)SLOT(device, 6))(device);
    dump();
}

/* 位置と拡散の色 (0x042)。 */
typedef struct {
    float at[3];
    DWORD diffuse;
} COLORED;
/* 位置と法線 (0x012)。 */
typedef struct {
    float at[3];
    float normal[3];
} NORMAL;
/* 位置と法線と色二つ (0x0d2)。 */
typedef struct {
    float at[3];
    float normal[3];
    DWORD diffuse;
    DWORD specular;
} PAINTED;
/* 位置と色と uv (0x142)。 */
typedef struct {
    float at[3];
    DWORD diffuse;
    float u;
    float v;
} TEXTURED;

static const float IDENTITY[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
/* 手前 1、奥 10、画角 90 度の射影。 */
static const float PROJECTION[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.1111112f, 1, 0, 0, -1.1111112f, 0};
/* z の周りの回転と平行移動。 */
static const float TURNED[16] = {0.8f, 0.6f, 0, 0, -0.6f, 0.8f, 0, 0, 0, 0, 1, 0, 0.1f, -0.15f, 0, 1};
static const float BACK_OFF[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 3, 1};
/* 法線の長さが変わる拡大。 */
static const float SCALED[16] = {2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1};
static const float HALF[16] = {0.5f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0, 1};

static const COLORED FLAT[3] = {
    {{-0.9f, 0.8f, 0.5f}, 0xffff0000u},
    {{0.85f, 0.7f, 0.5f}, 0x8000ff00u},
    {{-0.3f, -0.75f, 0.5f}, 0x400000ffu},
};
static const COLORED DEEP[4] = {
    {{-2.0f, 2.0f, 2.0f}, 0xffff0000u},
    {{4.0f, 4.0f, 6.0f}, 0xff00ff00u},
    {{-1.5f, -1.5f, 2.0f}, 0xff0000ffu},
    {{3.0f, -3.0f, 4.0f}, 0xffffffffu},
};
/* 手前の面と画面の端をまたぐ三角形。 */
static const COLORED CROSS[3] = {
    {{0.0f, 0.8f, 4.0f}, 0xffff0000u},
    {{3.0f, -0.5f, 2.0f}, 0xff00ff00u},
    {{-0.5f, -0.4f, 0.2f}, 0xff0000ffu},
};
static const NORMAL FACING[3] = {
    {{-0.9f, 0.9f, 0.5f}, {-0.6f, 0.4f, -0.7f}},
    {{0.9f, 0.8f, 0.5f}, {0.7f, 0.3f, -0.6f}},
    {{-0.2f, -0.9f, 0.5f}, {0.0f, -0.5f, -0.5f}},
};
static const PAINTED PAINT[3] = {
    {{-0.9f, 0.9f, 0.5f}, {0.0f, 0.0f, -1.0f}, 0xffff8040u, 0xff2040c0u},
    {{0.9f, 0.8f, 0.5f}, {0.5f, 0.0f, -0.866f}, 0xff40ff80u, 0xff808080u},
    {{-0.2f, -0.9f, 0.5f}, {0.0f, -0.5f, -0.866f}, 0xff8040ffu, 0xffffffffu},
};
static const TEXTURED SHEET[4] = {
    {{-1.5f, 1.5f, 2.0f}, 0xffffffffu, 0.0f, 0.0f},
    {{3.5f, 3.5f, 6.0f}, 0xffffffffu, 2.0f, 0.0f},
    {{-1.5f, -1.5f, 2.0f}, 0xffffffffu, 0.0f, 2.0f},
    {{3.5f, -3.5f, 6.0f}, 0xffffffffu, 2.0f, 2.0f},
};

static float material[17] = {
    0.8f, 0.6f, 0.4f, 1.0f, 0.2f, 0.3f, 0.4f, 1.0f, 0.9f, 0.9f, 0.9f, 1.0f, 0.05f, 0.1f, 0.05f, 0.0f, 8.0f,
};

/* D3DLIGHT7: 種類、拡散、鏡面、環境、位置、向き、届く距離、減り、減衰 3 つ、内と外の角。 */
typedef struct {
    DWORD type;
    float diffuse[4];
    float specular[4];
    float ambient[4];
    float position[3];
    float direction[3];
    float range;
    float falloff;
    float attenuation[3];
    float theta;
    float phi;
} LIGHT;

static const LIGHT LAMPS[3] = {
    {3, {1.0f, 0.9f, 0.8f, 1}, {1, 1, 1, 1}, {0.1f, 0.1f, 0.2f, 1}, {0, 0, 0}, {0.3f, -0.4f, 0.866f}, 0, 0, {0, 0, 0}, 0, 0},
    {1, {0.7f, 1.0f, 0.7f, 1}, {0.5f, 0.5f, 1, 1}, {0, 0, 0, 0}, {0.4f, 0.3f, -0.6f}, {0, 0, 0}, 10.0f, 0, {0.2f, 0.5f, 0.3f}, 0, 0},
    {2, {1.0f, 1.0f, 1.0f, 1}, {1, 1, 1, 1}, {0, 0, 0, 0}, {-0.2f, 0.1f, -1.0f}, {0.1f, 0.0f, 1.0f}, 10.0f, 1.0f, {1.0f, 0, 0}, 0.4f, 1.2f},
};

static void lamp(DWORD which) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        ((TWO)SLOT(device, 44))(device, i, i == which);
    }
}

static void reset(void) {
    matrix(1, IDENTITY);
    matrix(2, IDENTITY);
    matrix(3, IDENTITY);
}

static void transforms(void) {
    state(22, 1);
    state(137, 0);
    reset();
    scene("plain", 4, 0x42, FLAT, 3);
    matrix(1, TURNED);
    scene("turned", 4, 0x42, FLAT, 3);
    reset();
    matrix(3, PROJECTION);
    scene("perspective", 5, 0x42, DEEP, 4);
    scene("cross", 4, 0x42, CROSS, 3);
    scene("cross-lines", 3, 0x42, CROSS, 3);
    matrix(2, BACK_OFF);
    scene("viewed", 5, 0x42, DEEP, 4);
    reset();
    state(22, 2);
    scene("cull-cw", 4, 0x42, FLAT, 3);
    state(22, 3);
    scene("cull-ccw", 4, 0x42, FLAT, 3);
    state(22, 1);
    state(8, 2);
    scene("wire", 4, 0x42, FLAT, 3);
    state(8, 3);
    scene("lines", 3, 0x42, FLAT, 3);
    scene("points", 1, 0x42, FLAT, 3);
    state(9, 1);
    scene("flat", 4, 0x42, FLAT, 3);
    state(9, 2);
    matrix(3, PROJECTION);
    ((TWO)SLOT(device, 35))(device, 0, (DWORD)texture);
    stage(16, 2);
    stage(17, 2);
    scene("textured", 5, 0x142, SHEET, 4);
    stage(16, 1);
    stage(17, 1);
    ((TWO)SLOT(device, 35))(device, 0, 0);
    reset();
}

static void lights(void) {
    static const char *NAMES[3] = {"directional", "point", "spot"};
    DWORD i;
    state(137, 1);
    state(139, 0x00404040u);
    ((ONE)SLOT(device, 16))(device, (DWORD)material);
    for (i = 0; i < 3; i++) {
        line("set-light", (DWORD)((TWO)SLOT(device, 18))(device, i, (DWORD)&LAMPS[i]));
    }
    scene("ambient", 4, 0x12, FACING, 3);
    for (i = 0; i < 3; i++) {
        lamp(i);
        state(29, 0);
        scene(NAMES[i], 4, 0x12, FACING, 3);
        state(29, 1);
        scene("shine", 4, 0x12, FACING, 3);
        state(142, 0);
        scene("far-viewer", 4, 0x12, FACING, 3);
        state(142, 1);
    }
    lamp(0);
    matrix(1, SCALED);
    matrix(3, HALF);
    scene("scaled", 4, 0x12, FACING, 3);
    state(143, 1);
    scene("normalized", 4, 0x12, FACING, 3);
    state(143, 0);
    reset();
    scene("painted", 4, 0xd2, PAINT, 3);
    state(141, 0);
    scene("painted-material", 4, 0xd2, PAINT, 3);
    state(141, 1);
    state(145, 0);
    state(146, 0);
    state(147, 1);
    state(148, 2);
    scene("painted-sources", 4, 0xd2, PAINT, 3);
    state(145, 1);
    state(146, 2);
    state(147, 0);
    state(148, 0);
    state(29, 0);
    scene("unlit-vertex", 4, 0x42, FLAT, 3);
    lamp(3);
    state(137, 0);
}

static void fogs(void) {
    static const DWORD START = 0x40000000u, END = 0x40a00000u, DENSITY = 0x3e4ccccdu;
    DWORD mode;
    matrix(3, PROJECTION);
    state(28, 1);
    state(34, 0x00204080u);
    state(36, START);
    state(37, END);
    state(38, DENSITY);
    for (mode = 1; mode <= 3; mode++) {
        state(140, mode);
        scene("vertex-fog", 5, 0x42, DEEP, 4);
    }
    state(48, 1);
    scene("range-fog", 5, 0x42, DEEP, 4);
    state(48, 0);
    state(140, 0);
    for (mode = 1; mode <= 3; mode++) {
        state(35, mode);
        scene("table-fog", 5, 0x42, DEEP, 4);
    }
    state(35, 0);
    state(28, 0);
    reset();
}

void entry(void) {
    static const GUID *const KINDS[2] = {&GUID_HAL, &GUID_TNL};
    /* T&L HAL の照明と霧は実機の丸めが違い sake が拒むので、変換だけを描く。 */
    void *d3d = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7halxf: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    target = surface(0x6000, SIDE, SIDE, 0x40, 32, 0xff0000, 0xff00, 0xff, 0);
    depth = surface(0x20000 | 0x4000, SIDE, SIDE, 0x400, 16, 0, 0xffff, 0, 0);
    line("attach", (DWORD)target->vtbl->add_attached_surface(target, depth));
    texture = surface(0x5000, 4, 4, 0x41, 32, 0xff0000, 0xff00, 0xff, 0xff000000u);
    fill_texture();
    for (i = 0; i < 2; i++) {
        line("device", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, KINDS[i], target, &device));
        if (device == NULL) {
            ExitProcess(46);
        }
        transforms();
        if (i == 0) {
            lights();
            fogs();
        }
        line("release", (DWORD)((PLAIN)SLOT(device, 2))(device));
        device = NULL;
    }
    put("d3d7halxf: exit\r\n");
    ExitProcess(42);
}
