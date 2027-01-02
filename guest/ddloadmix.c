/*
 * IDirect3DDevice7::Load の、形式の違う 16・32 ビットのテクスチャの間の写し。源の画素は色とアルファの桁が分かる値にする。
 */
#include "out.h"
#include "ddraw.h"

int _fltused = 0;

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

#define SLOT(object, at) ((*(void ***)(object))[at])
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
typedef HRESULT(WINAPI *LOAD)(void *self, SURFACE *to, const LONG *point, SURFACE *from, const DDRECT *rect, DWORD flags);
typedef HRESULT(WINAPI *ATTACHED)(void *self, DDSCAPS2 *caps, SURFACE **out);

#define VIDEO 0x4000u
#define MEMORY 0x800u
#define TEXTURED 0x1000u

static DDSURFACEDESC2 desc;
static DD *dd;
static void *device;

struct format {
    const char *name;
    DWORD bits;
    DWORD red;
    DWORD green;
    DWORD blue;
    DWORD alpha;
};

static const struct format FORMATS[6] = {
    {"565", 16, 0xf800, 0x07e0, 0x001f, 0},
    {"x555", 16, 0x7c00, 0x03e0, 0x001f, 0},
    {"1555", 16, 0x7c00, 0x03e0, 0x001f, 0x8000},
    {"4444", 16, 0x0f00, 0x00f0, 0x000f, 0xf000},
    {"x888", 32, 0x00ff0000, 0x0000ff00, 0x000000ff, 0},
    {"8888", 32, 0x00ff0000, 0x0000ff00, 0x000000ff, 0xff000000u},
};

static void zero(void) {
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
}

static SURFACE *made(DWORD caps, const struct format *format) {
    SURFACE *surface = NULL;
    zero();
    desc.flags = 0x1007;
    desc.width = 4;
    desc.height = 4;
    desc.caps.caps = caps;
    desc.format.size = 32;
    desc.format.flags = format->alpha != 0 ? 0x41 : 0x40;
    desc.format.bit_count = format->bits;
    desc.format.red_mask = format->red;
    desc.format.green_mask = format->green;
    desc.format.blue_mask = format->blue;
    desc.format.alpha_mask = format->alpha;
    if (dd->vtbl->create_surface(dd, &desc, &surface, NULL) != 0) {
        return NULL;
    }
    return surface;
}

/* 16 画素。16 ビットの形は桁の上下が分かる値、32 ビットの形は丸めと切り捨ての分かる値。 */
static const DWORD NARROW[16] = {0x0000, 0xffff, 0x8000, 0x7fff, 0x0841, 0x1084, 0x2108, 0x4210, 0xf800, 0x07e0, 0x001f, 0x1234, 0x5678, 0x9abc, 0xdef0, 0x8421};
static const DWORD WIDE[16] = {0x00000000u, 0xffffffffu, 0x80808080u, 0x7f7f7f7fu, 0x01020304u, 0x07080910u, 0x0f1f2f3fu, 0x4f5f6f7fu, 0x8090a0b0u, 0xc0d0e0f0u, 0x04040404u, 0x08080808u, 0xfbfbfbfbu, 0x12345678u, 0x9abcdef0u, 0x81838587u};

static void access(SURFACE *surface, DWORD bits, int writing, const DWORD *values) {
    DWORD i;
    zero();
    if (surface->vtbl->lock(surface, NULL, &desc, 1, NULL) != 0) {
        line("  lock", 1);
        return;
    }
    for (i = 0; i < 16; i++) {
        BYTE *row = (BYTE *)desc.surface + i / 4 * (DWORD)desc.pitch;
        if (bits == 16) {
            if (writing) {
                ((WORD *)row)[i % 4] = (WORD)values[i];
            } else {
                put(" ");
                put_hex(((const WORD *)row)[i % 4]);
            }
        } else if (writing) {
            ((DWORD *)row)[i % 4] = values[i];
        } else {
            put(" ");
            put_hex(((const DWORD *)row)[i % 4]);
        }
    }
    surface->vtbl->unlock(surface, NULL);
}

static void run(DWORD source_caps, DWORD caps, const struct format *from, const struct format *to) {
    static const DWORD BLANK[16] = {0};
    SURFACE *source = made(TEXTURED | source_caps, from);
    SURFACE *target = made(caps, to);
    put((source_caps & MEMORY) != 0 ? "memory " : "video ");
    put(from->name);
    put(" to ");
    put(to->name);
    put((caps & MEMORY) != 0 ? " memory" : " video");
    if (source == NULL || target == NULL) {
        put(" missing\r\n");
        return;
    }
    access(source, from->bits, 1, from->bits == 16 ? NARROW : WIDE);
    access(target, to->bits, 1, BLANK);
    put(" load=");
    put_hex((DWORD)((LOAD)SLOT(device, 43))(device, target, NULL, source, NULL, 0));
    access(target, to->bits, 0, NULL);
    put("\r\n");
    source->vtbl->release(source);
    target->vtbl->release(target);
}

/* 源と行き先の置き場を変えた、形の代表の組。 */
static void pairs(DWORD source_caps, DWORD caps) {
    static const BYTE PAIRS[6][2] = {{0, 4}, {5, 0}, {1, 2}, {3, 1}, {2, 3}, {4, 5}};
    DWORD i;
    for (i = 0; i < 6; i++) {
        run(source_caps, caps, &FORMATS[PAIRS[i][0]], &FORMATS[PAIRS[i][1]]);
    }
}

void entry(void) {
    void *d3d = NULL;
    SURFACE *target = NULL;
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddloadmix: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    zero();
    desc.flags = 7;
    desc.width = 16;
    desc.height = 16;
    desc.caps.caps = 0x6040;
    if (dd->vtbl->create_surface(dd, &desc, &target, NULL) != 0) {
        ExitProcess(44);
    }
    line("device", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_HAL, target, &device));
    if (device == NULL) {
        ExitProcess(45);
    }
    for (i = 0; i < 6; i++) {
        for (j = 0; j < 6; j++) {
            if (i != j) {
                run(MEMORY, TEXTURED | VIDEO, &FORMATS[i], &FORMATS[j]);
            }
        }
    }
    run(MEMORY, TEXTURED | MEMORY, &FORMATS[0], &FORMATS[4]);
    run(MEMORY, TEXTURED | MEMORY, &FORMATS[5], &FORMATS[0]);
    pairs(VIDEO, TEXTURED | VIDEO);
    pairs(VIDEO, TEXTURED | MEMORY);
    zero();
    desc.flags = 7;
    desc.width = 16;
    desc.height = 16;
    desc.caps.caps = 0x2840;
    if (dd->vtbl->create_surface(dd, &desc, &target, NULL) != 0) {
        ExitProcess(46);
    }
    device = NULL;
    line("software", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_RGB, target, &device));
    if (device == NULL) {
        ExitProcess(47);
    }
    pairs(MEMORY, TEXTURED | MEMORY);
    pairs(MEMORY, TEXTURED | VIDEO);
    put("ddloadmix: exit\r\n");
    ExitProcess(42);
}
