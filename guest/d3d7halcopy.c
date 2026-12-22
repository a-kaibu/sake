/*
 * Direct3D 7 の HAL の装置で、同じ大きさのテクスチャを画面座標の四角 (三角形のストリップ、XYZRHW と uv 一組) で描画先へ写す
 * (体験版 9ecfad46086a の吉里吉里2 の描画)。画素の中心がテクセルの中心に当たる描き方だけを測るので、GPU の補間の細かさは関わらない。
 *
 * 描画先とテクスチャは Lock して読み書きする。描いた後の描画先を、当てはまるはずの値 (四角の中はテクセル、外は前の値) と
 * 比べて、合わない画素の数と初めの一つを書く。RGB Emulation は同じ四角を最近傍の標本化で描き、2 のべきでない大きさのテクスチャを拒む。
 * 上の 8 ビット (X) は形式に無いので別に集める。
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
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *TWO)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *THREE)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD kind, DWORD fvf, void *vertices, DWORD count, DWORD flags);

typedef struct {
    float x;
    float y;
    float z;
    float rhw;
    float u;
    float v;
} VERTEX;

/* 面の大きさ。RGB Emulation は 2 のべきの大きさのテクスチャだけを描くので、装置ごとに変える。 */
static LONG wide_all;
static LONG high_all;
#define WIDTH wide_all
#define HEIGHT high_all
/* 描く前の描画先の画素。上の 8 ビットも、テクスチャの 0x5a と描く前の 0x77 のどちらでもない値が書かれるかを見る。 */
#define BEFORE 0x77102030u

static DDSURFACEDESC2 desc;
static VERTEX quad[4];

static DWORD texel(DWORD x, DWORD y) {
    return 0x5a000000u | (x * 0x060000u) | (y * 0x0a00u) | ((x * 7 + y * 13) & 0xff);
}

static SURFACE *surface(DD *dd, DWORD caps, int with_format) {
    SURFACE *made = NULL;
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = sizeof desc;
    desc.flags = with_format ? 0x1007 : 7;
    desc.width = (DWORD)WIDTH;
    desc.height = (DWORD)HEIGHT;
    desc.caps.caps = caps;
    if (with_format) {
        desc.format.size = 32;
        desc.format.flags = 0x40;
        desc.format.bit_count = 32;
        desc.format.red_mask = 0xff0000;
        desc.format.green_mask = 0xff00;
        desc.format.blue_mask = 0xff;
    }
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

static void fill_texture(SURFACE *texture) {
    BYTE *bits = lock(texture, 0x21);
    LONG x, y;
    for (y = 0; y < HEIGHT; y++) {
        for (x = 0; x < WIDTH; x++) {
            ((DWORD *)(bits + (DWORD)y * (DWORD)desc.pitch))[x] = texel((DWORD)x, (DWORD)y);
        }
    }
    line("texture.unlock", (DWORD)texture->vtbl->unlock(texture, NULL));
}

static void fill_target(SURFACE *target) {
    BYTE *bits = lock(target, 0x21);
    LONG x, y;
    for (y = 0; y < HEIGHT; y++) {
        for (x = 0; x < WIDTH; x++) {
            ((DWORD *)(bits + (DWORD)y * (DWORD)desc.pitch))[x] = BEFORE;
        }
    }
    target->vtbl->unlock(target, NULL);
}

/* テクスチャの (left, top) から wide x high のテクセルを、描画先の (at_x, at_y) へ写す四角。頂点は左上・右上・左下・右下。 */
static void place(LONG at_x, LONG at_y, LONG left, LONG top, LONG wide, LONG high) {
    int i;
    for (i = 0; i < 4; i++) {
        LONG dx = (i & 1) ? wide : 0;
        LONG dy = (i & 2) ? high : 0;
        quad[i].x = (float)(at_x + dx) - 0.5f;
        quad[i].y = (float)(at_y + dy) - 0.5f;
        quad[i].z = 1.0f;
        quad[i].rhw = 1.0f;
        quad[i].u = (float)(left + dx) / (float)WIDTH;
        quad[i].v = (float)(top + dy) / (float)HEIGHT;
    }
}

static void check(SURFACE *target, LONG at_x, LONG at_y, LONG left, LONG top, LONG wide, LONG high) {
    BYTE *bits = lock(target, 0x11);
    DWORD wrong = 0, drawn = 0, first = 0, first_at = 0, high_or = 0, high_and = 0xffffffffu, outside = 0;
    LONG x, y;
    for (y = 0; y < HEIGHT; y++) {
        for (x = 0; x < WIDTH; x++) {
            DWORD found = ((DWORD *)(bits + (DWORD)y * (DWORD)desc.pitch))[x];
            int inside = x >= at_x && x < at_x + wide && y >= at_y && y < at_y + high;
            DWORD want = inside ? texel((DWORD)(x - at_x + left), (DWORD)(y - at_y + top)) : BEFORE;
            if (!inside) {
                outside = found >> 24;
            } else {
                high_or |= found >> 24;
                high_and &= found >> 24;
            }
            if ((found & 0xffffff) != (BEFORE & 0xffffff)) {
                drawn++;
            }
            if (((found ^ want) & 0xffffff) != 0) {
                if (wrong == 0) {
                    first = found;
                    first_at = (DWORD)y << 16 | (DWORD)x;
                }
                wrong++;
            }
        }
    }
    target->vtbl->unlock(target, NULL);
    line("  drawn", drawn);
    line("  wrong", wrong);
    if (wrong != 0) {
        line("  first.at", first_at);
        line("  first", first);
    }
    line("  high.or", high_or);
    line("  high.and", high_and);
    line("  outside", outside);
}

static void draw(const char *name, void *device, SURFACE *target, DWORD flags, LONG at_x, LONG at_y, LONG left, LONG top, LONG wide, LONG high) {
    fill_target(target);
    place(at_x, at_y, left, top, wide, high);
    line(name, (DWORD)((PLAIN)SLOT(device, 5))(device));
    line("  draw", (DWORD)((DRAW)SLOT(device, 25))(device, 5, 0x104, quad, 4, flags));
    line("  end", (DWORD)((PLAIN)SLOT(device, 6))(device));
    check(target, at_x, at_y, left, top, wide, high);
}

/* 吉里吉里2 が描く前に据える状態の答えと、読み戻した値。 */
static void set_state(void *device, DWORD state, DWORD value) {
    DWORD back = 0x5a5a5a5a;
    put("state ");
    put_hex(state);
    line("", (DWORD)((TWO)SLOT(device, 20))(device, state, value));
    line("  get", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD *))SLOT(device, 21))(device, state, &back));
    line("  value", back);
}

static void set_stage(void *device, DWORD state, DWORD value) {
    DWORD back = 0x5a5a5a5a;
    put("stage ");
    put_hex(state);
    line("", (DWORD)((THREE)SLOT(device, 37))(device, 0, state, value));
    line("  get", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD *))SLOT(device, 36))(device, 0, state, &back));
    line("  value", back);
}

static void defaults(void *device) {
    DWORD state, stage, back;
    HRESULT hr;
    for (state = 0; state < 256; state++) {
        back = 0x5a5a5a5a;
        hr = ((HRESULT(WINAPI *)(void *, DWORD, DWORD *))SLOT(device, 21))(device, state, &back);
        if (hr == 0) {
            put("  rs ");
            put_hex(state);
            line("", back);
        }
    }
    for (stage = 0; stage < 2; stage++) {
        for (state = 0; state < 25; state++) {
            back = 0x5a5a5a5a;
            hr = ((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD *))SLOT(device, 36))(device, stage, state, &back);
            if (hr == 0) {
                put("  tss ");
                put_hex(stage << 16 | state);
                line("", back);
            }
        }
    }
}

static void device(const char *name, DD *dd, void *d3d, const GUID *guid, DWORD target_caps, DWORD texture_caps, LONG wide, LONG high, int linear) {
    void *made = NULL;
    SURFACE *target;
    SURFACE *texture;
    put(name);
    put("\r\n");
    wide_all = wide;
    high_all = high;
    target = surface(dd, target_caps, 0);
    line("device", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &made));
    if (made == NULL) {
        ExitProcess(46);
    }
    defaults(made);
    texture = surface(dd, texture_caps, 1);
    fill_texture(texture);
    line("settexture", (DWORD)((TWO)SLOT(made, 35))(made, 0, (DWORD)texture));
    set_state(made, 137, 0);
    set_state(made, 27, 0);
    set_state(made, 15, 0);
    set_state(made, 22, 1);
    set_stage(made, 16, linear ? 2 : 1);
    set_stage(made, 17, linear ? 2 : 1);
    set_stage(made, 18, linear ? 3 : 1);
    set_stage(made, 12, 3);
    draw("whole", made, target, 1, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("nowait", made, target, 0, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("flag2", made, target, 2, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("flag4", made, target, 4, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("flag8", made, target, 8, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("flag10", made, target, 0x10, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("flag80000000", made, target, 0x80000000u, 0, 0, 0, 0, WIDTH, HEIGHT);
    draw("part", made, target, 1, 3, 5, 8, 4, 20, 10);
    draw("off.left", made, target, 1, -4, -2, 0, 0, WIDTH, HEIGHT);
    draw("off.right", made, target, 1, 30, 12, 0, 0, WIDTH, HEIGHT);
    set_stage(made, 16, 1);
    set_stage(made, 17, 1);
    set_stage(made, 18, 1);
    draw("point", made, target, 1, 0, 0, 0, 0, WIDTH, HEIGHT);
    set_state(made, 22, 2);
    draw("cull.cw", made, target, 1, 0, 0, 0, 0, WIDTH, HEIGHT);
    set_state(made, 22, 3);
    draw("cull.ccw", made, target, 1, 0, 0, 0, 0, WIDTH, HEIGHT);
    fill_target(target);
    place(0, 0, 0, 0, WIDTH, HEIGHT);
    line("without.scene", (DWORD)((DRAW)SLOT(made, 25))(made, 5, 0x104, quad, 4, 1));
    check(target, 0, 0, 0, 0, WIDTH, HEIGHT);
    line("unset", (DWORD)((TWO)SLOT(made, 35))(made, 0, 0));
    line("release", (DWORD)((PLAIN)SLOT(made, 2))(made));
    line("texture.release", texture->vtbl->release(texture));
    line("target.release", target->vtbl->release(target));
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7halcopy: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    device("hal", dd, d3d, &GUID_HAL, 0x6000, 0x10005000, 40, 24, 1);
    device("rgb", dd, d3d, &GUID_RGB, 0x2800, 0x1800, 32, 16, 0);
    device("rgb.wide", dd, d3d, &GUID_RGB, 0x2800, 0x1800, 64, 8, 0);
    device("rgb.odd.height", dd, d3d, &GUID_RGB, 0x2800, 0x1800, 32, 24, 0);
    device("rgb.odd.width", dd, d3d, &GUID_RGB, 0x2800, 0x1800, 40, 16, 0);
    device("rgb.odd", dd, d3d, &GUID_RGB, 0x2800, 0x1800, 40, 24, 0);
    put("d3d7halcopy: exit\r\n");
    ExitProcess(42);
}
