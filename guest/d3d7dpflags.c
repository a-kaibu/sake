/*
 * Direct3D 7 の描画の旗 (D3DDP_*) を一つずつ DrawPrimitive と DrawIndexedPrimitive に渡した答えと、描かれたか。
 * ソフトウェア (RGB) と HAL の装置で、画面座標の頂点 (TLVERTEX) と視点の座標の頂点を測る。
 */
#include "out.h"
#include "ddraw.h"

int _fltused = 0;

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *driver, void **dd, const GUID *iid, void *outer);

static const GUID IID_DD7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

#define SLOT(object, at) ((*(void ***)(object))[at])
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *TWO)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *THREE)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *DRAW)(void *self, DWORD kind, DWORD fvf, void *vertices, DWORD count, DWORD flags);
typedef HRESULT(WINAPI *INDEXED)(void *self, DWORD kind, DWORD fvf, void *vertices, DWORD count, WORD *indices, DWORD index_count, DWORD flags);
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

/* 描いた画素の数と、上の 9 行の画素の並び (左の画素が下の桁)。 */
static void drawn(void) {
    BYTE *bits = lock(target, 0x11);
    DWORD x, y, count = 0;
    DWORD rows[SIDE];
    for (y = 0; y < SIDE; y++) {
        rows[y] = 0;
        for (x = 0; x < SIDE; x++) {
            if ((((DWORD *)(bits + y * (DWORD)desc.pitch))[x] & 0xffffff) != BEFORE) {
                count++;
                rows[y] |= 1u << x;
            }
        }
    }
    target->vtbl->unlock(target, NULL);
    put(" pixels=");
    put_hex(count);
    put(" rows=");
    for (y = 0; y < 9; y++) {
        put_hex(rows[y]);
        put(",");
    }
}

static const VERTEX PLACED[3] = {
    {0.0f, 0.0f, 0.5f, 1.0f, 0xff804020u, 0, 0.0f, 0.0f},
    {8.0f, 0.0f, 0.5f, 1.0f, 0xff804020u, 0, 0.0f, 0.0f},
    {0.0f, 8.0f, 0.5f, 1.0f, 0xff804020u, 0, 0.0f, 0.0f},
};

/* D3DFVF_XYZ | D3DFVF_DIFFUSE。変換の行列は単位のまま。 */
static const struct {
    float x, y, z;
    DWORD diffuse;
} SPACED[3] = {{-1.0f, 1.0f, 0.5f, 0xff204080u}, {0.0f, 1.0f, 0.5f, 0xff204080u}, {-1.0f, 0.0f, 0.5f, 0xff204080u}};

static void answer(const char *name, DWORD hr) {
    put(name);
    put(" hr=");
    put_hex(hr);
    drawn();
    put("\r\n");
}

static void wipe(void) {
    ((CLEAR)SLOT(device, 10))(device, 0, NULL, 1, BEFORE, 0x3f800000u, 0);
    ((PLAIN)SLOT(device, 5))(device);
}

typedef HRESULT(WINAPI *CREATE_BUFFER)(void *self, DWORD *desc, void **buffer, DWORD flags);
typedef HRESULT(WINAPI *LOCK_BUFFER)(void *self, DWORD flags, void **data, DWORD *size);
typedef HRESULT(WINAPI *DRAW_BUFFER)(void *self, DWORD kind, void *buffer, DWORD start, DWORD count, DWORD flags);
typedef HRESULT(WINAPI *INDEXED_BUFFER)(void *self, DWORD kind, void *buffer, DWORD start, DWORD count, WORD *indices, DWORD index_count, DWORD flags);

static void *d3d;
static WORD INDICES[3] = {0, 1, 2};

/* `bytes` バイトの頂点を 3 つ持つ頂点バッファ。 */
static void *buffer_of(DWORD fvf, const void *vertices, DWORD bytes) {
    DWORD given[4];
    void *buffer = NULL;
    BYTE *data = NULL;
    DWORD i;
    given[0] = 16;
    given[1] = 0x800;
    given[2] = fvf;
    given[3] = 3;
    line("buffer", (DWORD)((CREATE_BUFFER)SLOT(d3d, 5))(d3d, given, &buffer, 0));
    if (buffer == NULL) {
        ExitProcess(48);
    }
    line("lock", (DWORD)((LOCK_BUFFER)SLOT(buffer, 3))(buffer, 0, (void **)&data, NULL));
    for (i = 0; i < bytes; i++) {
        data[i] = ((const BYTE *)vertices)[i];
    }
    line("unlock", (DWORD)((PLAIN)SLOT(buffer, 4))(buffer));
    return buffer;
}

static void head(const char *name, DWORD flags) {
    put(name);
    put(" flags=");
    put_hex(flags);
    put("\r\n");
}

static void shown(const char *name, HRESULT hr) {
    ((PLAIN)SLOT(device, 6))(device);
    answer(name, (DWORD)hr);
}

/* 画面座標の頂点。索引の描画は、視点の座標の索引の描画の後だと CI の Windows が壊れた絵を描くので、先に全部測る。 */
static void placed(DWORD flags, void *buffer) {
    head("placed", flags);
    wipe();
    shown(" draw", ((DRAW)SLOT(device, 25))(device, 4, FVF, (void *)PLACED, 3, flags));
    wipe();
    shown(" indexed", ((INDEXED)SLOT(device, 26))(device, 4, FVF, (void *)PLACED, 3, INDICES, 3, flags));
    wipe();
    shown(" buffer", ((DRAW_BUFFER)SLOT(device, 31))(device, 4, buffer, 0, 3, flags));
    wipe();
    shown(" indexed buffer", ((INDEXED_BUFFER)SLOT(device, 32))(device, 4, buffer, 0, 3, INDICES, 3, flags));
}

/* 視点の座標の頂点。strided は画面座標の頂点を受け付けない。 */
static void spaced(DWORD flags, void *buffer) {
    struct {
        const void *data;
        DWORD stride;
    } streams[12];
    DWORD i;
    for (i = 0; i < 12; i++) {
        streams[i].data = NULL;
        streams[i].stride = 0;
    }
    streams[0].data = &SPACED[0].x;
    streams[0].stride = sizeof SPACED[0];
    streams[2].data = &SPACED[0].diffuse;
    streams[2].stride = sizeof SPACED[0];
    head("spaced", flags);
    wipe();
    shown(" draw", ((DRAW)SLOT(device, 25))(device, 4, 0x42, (void *)SPACED, 3, flags));
    wipe();
    shown(" strided", ((DRAW)SLOT(device, 29))(device, 4, 0x42, streams, 3, flags));
    wipe();
    shown(" indexed strided", ((INDEXED)SLOT(device, 30))(device, 4, 0x42, streams, 3, INDICES, 3, flags));
    wipe();
    shown(" buffer", ((DRAW_BUFFER)SLOT(device, 31))(device, 4, buffer, 0, 3, flags));
    wipe();
    shown(" indexed buffer", ((INDEXED_BUFFER)SLOT(device, 32))(device, 4, buffer, 0, 3, INDICES, 3, flags));
    wipe();
    shown(" indexed", ((INDEXED)SLOT(device, 26))(device, 4, 0x42, (void *)SPACED, 3, INDICES, 3, flags));
}

/* `moved` が 0 でなければ視点の座標の頂点も測る。HAL の装置の視点の座標の頂点は別のゲストで測る。 */
static void on(const char *name, const GUID *guid, DWORD caps, DWORD moved) {
    static const DWORD FLAGS[] = {0, 0x01, 0x02, 0x03, 0x04, 0x08, 0x10, 0x11, 0x1f, 0x20, 0x100, 0x80000000u};
    DWORD i;
    put(name);
    put("\r\n");
    target = surface(caps, SIDE, SIDE, 0x40, 32, 0xff0000, 0xff00, 0xff, 0);
    device = NULL;
    line("device", (DWORD)((CREATE_DEVICE)SLOT(d3d, 4))(d3d, guid, target, &device));
    if (device == NULL) {
        return;
    }
    ((TWO)SLOT(device, 20))(device, 137, 0);
    ((TWO)SLOT(device, 20))(device, 22, 1);
    ((TWO)SLOT(device, 20))(device, 7, 0);
    {
        void *near_buffer = buffer_of(FVF, PLACED, sizeof PLACED);
        void *far_buffer = buffer_of(0x42, SPACED, sizeof SPACED);
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            placed(FLAGS[i], near_buffer);
        }
        for (i = 0; moved != 0 && i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            spaced(FLAGS[i], far_buffer);
        }
        line("release near", (DWORD)((PLAIN)SLOT(near_buffer, 2))(near_buffer));
        line("release far", (DWORD)((PLAIN)SLOT(far_buffer, 2))(far_buffer));
    }
    line("release", (DWORD)((PLAIN)SLOT(device, 2))(device));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7dpflags: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    on("rgb", &GUID_RGB, 0x2800, 1);
    on("hal", &GUID_HAL, 0x6000, 0);
    put("d3d7dpflags: exit\r\n");
    ExitProcess(42);
}
