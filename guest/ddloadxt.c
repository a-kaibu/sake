/*
 * IDirect3DDevice7::Load の DXT と RGB565 のテクスチャ: 全体、塊に揃った矩形、揃わない矩形、違う形式、ミップマップの連鎖。
 *
 * テクスチャは Lock して書き、読み戻す。最後に RGB565 のミップマップの連鎖の矩形と段の数の違い。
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
typedef HRESULT(WINAPI *LOAD)(void *self, SURFACE *to, const LONG *point, SURFACE *from, const DDRECT *rect, DWORD flags);
typedef HRESULT(WINAPI *ATTACHED)(void *self, DDSCAPS2 *caps, SURFACE **out);

#define DXT(n) (0x00545844u | ((DWORD)('0' + (n)) << 24))
#define VIDEO 0x4000u
#define MEMORY 0x800u
#define TEXTURED 0x1000u
#define MIPPED 0x400008u

static DDSURFACEDESC2 desc;
static DD *dd;
static void *device;

static void zero(void) {
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
}

static SURFACE *made(DWORD caps, DWORD four_cc, DWORD width, DWORD levels) {
    SURFACE *surface = NULL;
    zero();
    desc.flags = 0x1007;
    desc.width = width;
    desc.height = width;
    desc.caps.caps = caps;
    if (levels != 0) {
        desc.flags |= 0x20000;
        desc.back_buffer_count = 0;
        desc.refresh_rate = levels; /* dwMipMapCount は dwRefreshRate と同じ場所。 */
        desc.caps.caps |= MIPPED;
    }
    desc.format.size = 32;
    if (four_cc == 0) {
        desc.format.flags = 0x40;
        desc.format.bit_count = 16;
        desc.format.red_mask = 0xf800;
        desc.format.green_mask = 0x07e0;
        desc.format.blue_mask = 0x001f;
    } else {
        desc.format.flags = 4;
        desc.format.four_cc = four_cc;
    }
    if (dd->vtbl->create_surface(dd, &desc, &surface, NULL) != 0) {
        return NULL;
    }
    return surface;
}

/* 一つ下の段。無ければ NULL。返る面の参照はすぐ放す (面は根が持つ)。 */
static SURFACE *below(SURFACE *surface) {
    static DDSCAPS2 caps;
    SURFACE *next = NULL;
    caps.caps = TEXTURED | MIPPED;
    if (((ATTACHED)SLOT(surface, 12))(surface, &caps, &next) != 0 || next == NULL) {
        return NULL;
    }
    next->vtbl->release(next);
    return next;
}

static DWORD words_of(DWORD four_cc, DWORD width) {
    DWORD blocks = (width + 3) / 4;
    return blocks * blocks * (four_cc == DXT(1) ? 2u : 4u);
}

/* Lock した 16 ビットの面の、左上から `at` 番目の画素。 */
static WORD *pixel(DWORD at) {
    return (WORD *)((BYTE *)desc.surface + at / desc.width * (DWORD)desc.pitch) + at % desc.width;
}

static void fill(SURFACE *surface, DWORD four_cc, DWORD seed) {
    while (surface != NULL) {
        DWORD i;
        zero();
        if (surface->vtbl->lock(surface, NULL, &desc, 0x21, NULL) != 0) {
            line("  lock", 1);
            return;
        }
        if (four_cc == 0) {
            for (i = 0; i < desc.width * desc.height; i++) {
                *pixel(i) = (WORD)((seed >> 16) + i);
            }
        } else {
            for (i = 0; i < words_of(four_cc, desc.width); i++) {
                ((DWORD *)desc.surface)[i] = seed + i * 0x01010101u;
            }
        }
        surface->vtbl->unlock(surface, NULL);
        seed += 0x10000000u;
        surface = below(surface);
    }
}

static void show(const char *name, SURFACE *surface, DWORD four_cc) {
    while (surface != NULL) {
        DWORD i;
        zero();
        if (surface->vtbl->lock(surface, NULL, &desc, 0x11, NULL) != 0) {
            line("  lock", 1);
            return;
        }
        put("  ");
        put(name);
        put(" ");
        put_hex(desc.width);
        if (four_cc == 0) {
            for (i = 0; i < desc.width * desc.height; i++) {
                put(" ");
                put_hex(*pixel(i));
            }
        } else {
            for (i = 0; i < words_of(four_cc, desc.width); i++) {
                put(" ");
                put_hex(((const DWORD *)desc.surface)[i]);
            }
        }
        put("\r\n");
        surface->vtbl->unlock(surface, NULL);
        surface = below(surface);
    }
}

struct kind {
    const char *name;
    DWORD from_caps;
    DWORD to_caps;
    DWORD from_cc;
    DWORD to_cc;
    DWORD from_width;
    DWORD to_width;
    DWORD from_levels;
    DWORD to_levels;
    DWORD rected;
    DDRECT rect;
    LONG point[2];
};

static void run(const struct kind *kind) {
    SURFACE *from = made(kind->from_caps, kind->from_cc, kind->from_width, kind->from_levels);
    SURFACE *to = made(kind->to_caps, kind->to_cc, kind->to_width, kind->to_levels);
    put(kind->name);
    put("\r\n");
    if (from == NULL || to == NULL) {
        line("  missing", 0);
        return;
    }
    fill(from, kind->from_cc, 0x00010203u);
    fill(to, kind->to_cc, 0x80808080u);
    line("  load", (DWORD)((LOAD)SLOT(device, 43))(device, to, kind->rected != 0 ? kind->point : NULL, from, kind->rected != 0 ? &kind->rect : NULL, 0));
    show("to", to, kind->to_cc);
    from->vtbl->release(from);
    to->vtbl->release(to);
}

#define SYS (TEXTURED | MEMORY)
#define VID (TEXTURED | VIDEO)

static const struct kind KINDS[] = {
    {"dxt1", SYS, VID, DXT(1), DXT(1), 8, 8, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"dxt3", SYS, VID, DXT(3), DXT(3), 8, 8, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"dxt5", SYS, VID, DXT(5), DXT(5), 8, 8, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"one block", SYS, VID, DXT(1), DXT(1), 8, 8, 0, 0, 1, {4, 4, 8, 8}, {0, 0}},
    {"block to block", SYS, VID, DXT(1), DXT(1), 16, 16, 0, 0, 1, {4, 0, 12, 8}, {8, 4}},
    {"unaligned rect", SYS, VID, DXT(1), DXT(1), 8, 8, 0, 0, 1, {1, 1, 5, 5}, {0, 0}},
    {"unaligned point", SYS, VID, DXT(1), DXT(1), 8, 8, 0, 0, 1, {0, 0, 4, 4}, {2, 2}},
    {"other format", SYS, VID, DXT(1), DXT(3), 8, 8, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"other size", SYS, VID, DXT(1), DXT(1), 8, 16, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"chain", SYS, VID, DXT(1), DXT(1), 16, 16, 5, 5, 0, {0, 0, 0, 0}, {0, 0}},
    {"chain rect", SYS, VID, DXT(1), DXT(1), 16, 16, 5, 5, 1, {8, 8, 16, 16}, {0, 0}},
    {"system to system", SYS, SYS, DXT(1), DXT(1), 8, 8, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"video to video", VID, VID, DXT(1), DXT(1), 8, 8, 0, 0, 0, {0, 0, 0, 0}, {0, 0}},
    {"flat chain", SYS, VID, 0, 0, 8, 8, 4, 4, 0, {0, 0, 0, 0}, {0, 0}},
    {"flat chain rect", SYS, VID, 0, 0, 16, 16, 5, 5, 1, {3, 5, 11, 12}, {1, 2}},
    {"flat chain narrow rect", SYS, VID, 0, 0, 16, 16, 5, 5, 1, {7, 7, 8, 10}, {15, 9}},
    {"flat chain from more", SYS, VID, 0, 0, 8, 8, 4, 2, 0, {0, 0, 0, 0}, {0, 0}},
    {"flat chain from fewer", SYS, VID, 0, 0, 8, 8, 2, 4, 0, {0, 0, 0, 0}, {0, 0}},
    {"flat chain from smaller", SYS, VID, 0, 0, 8, 16, 4, 5, 0, {0, 0, 0, 0}, {0, 0}},
    {"flat chain from larger", SYS, VID, 0, 0, 16, 8, 5, 4, 0, {0, 0, 0, 0}, {0, 0}},
    {"dxt chain point", SYS, VID, DXT(1), DXT(1), 16, 16, 5, 5, 1, {4, 4, 12, 12}, {6, 10}},
    {"dxt chain from more", SYS, VID, DXT(1), DXT(1), 16, 16, 5, 3, 0, {0, 0, 0, 0}, {0, 0}},
    {"dxt chain from fewer", SYS, VID, DXT(1), DXT(1), 16, 16, 3, 5, 0, {0, 0, 0, 0}, {0, 0}},
};

void entry(void) {
    void *d3d = NULL;
    SURFACE *target = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddloadxt: start\r\n");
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
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        run(&KINDS[i]);
    }
    put("ddloadxt: exit\r\n");
    ExitProcess(42);
}
