/*
 * Direct3D 7 の HAL の装置の、カラーキーを付けたテクスチャの画素。画面座標の 8 四方の矩形に、
 * 4 四方のテクスチャを点と線形の補間で貼り、COLORKEYENABLE (41)・混ぜ・アルファの比べとの組を測る。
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

#define CORNER 0xc0804020u

static const VERTEX QUAD[4] = {
    {0.0f, 0.0f, 0.5f, 1.0f, CORNER, 0, 0.0f, 0.0f},
    {8.0f, 0.0f, 0.5f, 1.0f, CORNER, 0, 1.0f, 0.0f},
    {0.0f, 8.0f, 0.5f, 1.0f, CORNER, 0, 0.0f, 1.0f},
    {8.0f, 8.0f, 0.5f, 1.0f, CORNER, 0, 1.0f, 1.0f},
};

static SURFACE *made_as(DWORD caps, DWORD size, DWORD flags, DWORD bits, DWORD red, DWORD green, DWORD blue, DWORD alpha) {
    SURFACE *made = NULL;
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
    desc.flags = 0x1007;
    desc.width = size;
    desc.height = size;
    desc.caps.caps = caps;
    desc.format.size = 32;
    desc.format.flags = flags;
    desc.format.bit_count = bits;
    desc.format.red_mask = red;
    desc.format.green_mask = green;
    desc.format.blue_mask = blue;
    desc.format.alpha_mask = alpha;
    line("surface", (DWORD)dd->vtbl->create_surface(dd, &desc, &made, NULL));
    return made;
}

/* 番号 5・6・10 の画素をキーの色に、番号 9 の画素をキーの色の一番上の桁だけを替えた値にする。 */
static void fill_texels(SURFACE *made, DWORD bytes, DWORD key) {
    BYTE *bits = lock(made, 0x21);
    DWORD x, y, at;
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 4; x++) {
            DWORD index = y * 4 + x;
            DWORD value = index * (bytes == 4 ? 0x13172b3du : 0x1357u) + (bytes == 4 ? 0x80402010u : 0x8421u);
            if (index == 5 || index == 6 || index == 10) {
                value = key;
            }
            if (index == 9) {
                value = key ^ (bytes == 4 ? 0xff000000u : 0x8000u);
            }
            for (at = 0; at < bytes; at++) {
                bits[y * (DWORD)desc.pitch + x * bytes + at] = (BYTE)(value >> (8 * at));
            }
        }
    }
    made->vtbl->unlock(made, NULL);
}

static void quad(const char *name, DWORD within) {
    stage(16, within);
    stage(17, within);
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 3, BEFORE, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
    put(name);
    put(" draw ");
    put_hex((DWORD)((DRAW)SLOT(device, 25))(device, 5, FVF, (void *)QUAD, 4, 0));
    ((PLAIN)SLOT(device, 6))(device);
    dump();
}

static const VERTEX BEHIND[4] = {
    {0.0f, 0.0f, 0.75f, 1.0f, 0xff00ff00u, 0, 0.0f, 0.0f},
    {8.0f, 0.0f, 0.75f, 1.0f, 0xff00ff00u, 0, 0.0f, 0.0f},
    {0.0f, 8.0f, 0.75f, 1.0f, 0xff00ff00u, 0, 0.0f, 0.0f},
    {8.0f, 8.0f, 0.75f, 1.0f, 0xff00ff00u, 0, 0.0f, 0.0f},
};

static void behind(SURFACE *set) {
    ((TWO)SLOT(device, 35))(device, 0, 0);
    ((DRAW)SLOT(device, 25))(device, 5, FVF, (void *)BEHIND, 4, 0);
    ((TWO)SLOT(device, 35))(device, 0, (DWORD)set);
}

static void shown(const char *name, DWORD flags, DWORD bits, DWORD red, DWORD green, DWORD blue, DWORD alpha, DWORD key) {
    SURFACE *made;
    DDCOLORKEY colors;
    put(name);
    put("\r\n");
    made = made_as(0x5000, 4, flags, bits, red, green, blue, alpha);
    if (made == NULL) {
        return;
    }
    fill_texels(made, bits / 8, key);
    colors.low = key;
    colors.high = key;
    line("setkey", (DWORD)made->vtbl->set_color_key(made, 8, &colors));
    line("set texture", (DWORD)((TWO)SLOT(device, 35))(device, 0, (DWORD)made));
    state(41, 0);
    quad("off-point", 1);
    state(41, 1);
    quad("point", 1);
    quad("linear", 2);
    state(27, 1);
    state(19, 5);
    state(20, 6);
    quad("blend-point", 1);
    state(27, 0);
    state(15, 1);
    state(24, 0x40);
    state(25, 5);
    quad("test-point", 1);
    quad("test-linear", 2);
    state(15, 0);
    ((TWO)SLOT(device, 35))(device, 0, 0);
}

static SURFACE *keyed(void) {
    SURFACE *made = made_as(0x5000, 4, 0x40, 16, 0xf800, 0x7e0, 0x1f, 0);
    DDCOLORKEY colors;
    if (made == NULL) {
        ExitProcess(47);
    }
    fill_texels(made, 2, 0xf81f);
    colors.low = 0xf81f;
    colors.high = 0xf81f;
    line("setkey", (DWORD)made->vtbl->set_color_key(made, 8, &colors));
    ((TWO)SLOT(device, 35))(device, 0, (DWORD)made);
    return made;
}

/* 透けた画素が深度を書くかと、テクスチャの無い描画や深度の切り替えの後にもキーが効くか。 */
static void after(void) {
    SURFACE *first;
    state(41, 1);
    first = keyed();
    quad("fresh", 1);
    behind(first);
    quad("after-untextured", 1);
    state(41, 0);
    state(41, 1);
    quad("after-toggle", 1);
    state(7, 1);
    state(7, 0);
    quad("after-depth-switch", 1);
    state(7, 1);
    stage(16, 1);
    stage(17, 1);
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 3, BEFORE, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
    put("depth-point draw ");
    put_hex((DWORD)((DRAW)SLOT(device, 25))(device, 5, FVF, (void *)QUAD, 4, 0));
    behind(first);
    ((PLAIN)SLOT(device, 6))(device);
    dump();
    state(7, 0);
    quad("after-depth", 1);
    keyed();
    quad("second-surface", 1);
}

static void scenes(void) {
    DWORD back = 0x5a5a5a5a;
    ((HRESULT(WINAPI *)(void *, DWORD, DWORD *))SLOT(device, 21))(device, 41, &back);
    line("rs 41", back);
    state(137, 0);
    state(22, 1);
    state(7, 0);
    stage(1, 2);
    stage(2, 2);
    stage(4, 2);
    stage(5, 2);
    stage(12, 3);
    shown("r5g6b5", 0x40, 16, 0xf800, 0x7e0, 0x1f, 0, 0xf81f);
    shown("x1r5g5b5", 0x40, 16, 0x7c00, 0x3e0, 0x1f, 0, 0x7c1f);
    shown("a1r5g5b5", 0x41, 16, 0x7c00, 0x3e0, 0x1f, 0x8000, 0x7c1f);
    shown("x8r8g8b8", 0x40, 32, 0xff0000, 0xff00, 0xff, 0, 0x00ff00ffu);
    shown("a8r8g8b8", 0x41, 32, 0xff0000, 0xff00, 0xff, 0xff000000u, 0xc0ff00ffu);
    shown("a8r8g8b8-clear", 0x41, 32, 0xff0000, 0xff00, 0xff, 0xff000000u, 0x00ff00ffu);
    shown("x1r5g5b5-top", 0x40, 16, 0x7c00, 0x3e0, 0x1f, 0, 0xfc1f);
    after();
}

void entry(void) {
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7halkey: start\r\n");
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
    scenes();
    line("release", (DWORD)((PLAIN)SLOT(device, 2))(device));
    put("d3d7halkey: exit\r\n");
    ExitProcess(42);
}
