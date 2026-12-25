/*
 * DirectDraw の本体から作ったものが、本体のどのインターフェイスの参照をいくつ持つか (体験版 9ecf は IDirectDraw7 の本体から
 * IDirectDraw2 と IDirect3D7 を得て、面・クリッパ・描画の装置を作り直す)。作るたびと放すたびに、それぞれのインターフェイスの参照の数を
 * 書き、最後に本体を面より先に放す順も測る。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD1 = {0x6c14db80, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DD2 = {0xb3a6f3e0, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_DD4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID GUID_TNL = {0xf5049e78, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID GUID_HAL = {0x84e63de0, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *THREE)(void *self, const void *a, void *b, void *c);
typedef HRESULT(WINAPI *CREATE)(void *self, DWORD a, void *b, void *c);

/* 本体のインターフェイス (v7・v1・v2・v4・IDirect3D7)。無いものは NULL。 */
static void *bodies[5];
static const char *const names[5] = {" dd7=", " dd1=", " dd2=", " dd4=", " d3d7="};
static DDSURFACEDESC2 desc;

static DWORD release(void *object) {
    return ((REFFN)(*(void ***)object)[2])(object);
}

/* 全てのインターフェイスの参照の数を一行に書く。 */
static void counts(const char *name) {
    int i;
    put(name);
    for (i = 0; i < 5; i++) {
        if (bodies[i] != NULL) {
            ((REFFN)(*(void ***)bodies[i])[1])(bodies[i]);
            put(names[i]);
            put_hex(release(bodies[i]));
        }
    }
    put("\r\n");
}

static void made(const char *name, HRESULT hr, void **object) {
    line(name, (DWORD)hr);
    if (*object == NULL) {
        ExitProcess(44);
    }
    counts("  counts");
}

static void gone(const char *name, void *object) {
    put(name);
    line(".release", release(object));
    counts("  counts");
}

static void prepare(DWORD size, DWORD flags, DWORD caps) {
    DWORD i;
    for (i = 0; i < sizeof desc / 4; i++) {
        ((DWORD *)&desc)[i] = 0;
    }
    desc.size = size;
    desc.flags = flags;
    desc.caps.caps = caps;
    if (flags & 2) {
        desc.width = 16;
        desc.height = 16;
    }
}

static void *surface(const char *name, int body, DWORD flags, DWORD caps) {
    void *object = NULL;
    prepare(body == 1 || body == 2 ? 108 : 124, flags, caps);
    made(name, ((THREE)(*(void ***)bodies[body])[6])(bodies[body], &desc, &object, NULL), &object);
    return object;
}

static void *ask(void *object, const GUID *iid) {
    void *found = NULL;
    ((HRESULT(WINAPI *)(void *, const GUID *, void **))(*(void ***)object)[0])(object, iid, &found);
    return found;
}

static void device(const char *name, const GUID *guid, void *target) {
    void *object = NULL;
    made(name, ((THREE)(*(void ***)bodies[4])[4])(bodies[4], guid, target, &object), &object);
    gone(name, object);
}

static void objects(int body) {
    static PALETTEENTRY entries[256];
    void *object = NULL;
    void *plain = surface("system", body, 7, 0x840);
    void *video = surface("video", body, 7, 0x4040);
    void *primary = surface("primary", body, 1, 0x200);
    made("clipper", ((CREATE)(*(void ***)bodies[body])[4])(bodies[body], 0, &object, NULL), &object);
    made("setclipper", ((HRESULT(WINAPI *)(void *, void *))(*(void ***)primary)[28])(primary, object), &object);
    gone("clipper", object);
    object = NULL;
    made("palette", ((HRESULT(WINAPI *)(void *, DWORD, void *, void *, void *))(*(void ***)bodies[body])[5])(bodies[body], 0x44, entries, &object, NULL), &object);
    gone("palette", object);
    object = NULL;
    made("duplicate", ((HRESULT(WINAPI *)(void *, void *, void *))(*(void ***)bodies[body])[7])(bodies[body], plain, &object), &object);
    gone("duplicate", object);
    gone("primary", primary);
    gone("video", video);
    gone("system", plain);
}

static void entry_body(void) {
    if (DirectDrawCreateEx(NULL, &bodies[0], &IID_DD7, NULL) != 0) {
        ExitProcess(43);
    }
    ((DD *)bodies[0])->vtbl->set_cooperative_level((DD *)bodies[0], NULL, 8);
    counts("fresh");
}

void entry(void) {
    void *target;
    void *object;
    DWORD vertex_buffer[4] = {16, 0x800, 0x1c4, 16};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddhold: start\r\n");
    entry_body();
    objects(0);
    bodies[4] = ask(bodies[0], &IID_D3D7);
    counts("d3d7");
    target = surface("target.system", 0, 7, 0x2840);
    device("rgb", &GUID_RGB, target);
    gone("target.system", target);
    target = surface("target.video", 0, 7, 0x6000);
    device("rgb.video", &GUID_RGB, target);
    device("hal", &GUID_HAL, target);
    device("tnl", &GUID_TNL, target);
    gone("target.video", target);
    object = NULL;
    made("vertexbuffer", ((HRESULT(WINAPI *)(void *, void *, void *, DWORD))(*(void ***)bodies[4])[5])(bodies[4], vertex_buffer, &object, 0), &object);
    gone("vertexbuffer", object);
    /* 本体を先に放し、IDirect3D7 だけで使う。 */
    target = surface("target.last", 0, 7, 0x2840);
    line("dd7.release", release(bodies[0]));
    bodies[0] = NULL;
    counts("  counts");
    device("rgb.last", &GUID_RGB, target);
    line("d3d7.release", release(bodies[4]));
    bodies[4] = NULL;
    line("target.last.release", release(target));

    entry_body();
    bodies[1] = ask(bodies[0], &IID_DD1);
    counts("dd1");
    bodies[2] = ask(bodies[0], &IID_DD2);
    counts("dd2");
    bodies[3] = ask(bodies[0], &IID_DD4);
    counts("dd4");
    line("dd1.again.same", (DWORD)(ask(bodies[0], &IID_DD1) == bodies[1]));
    counts("  counts");
    line("dd2.again.same", (DWORD)(ask(bodies[0], &IID_DD2) == bodies[2]));
    counts("  counts");
    line("dd4.again.same", (DWORD)(ask(bodies[0], &IID_DD4) == bodies[3]));
    counts("  counts");
    line("dd2.from.dd2.same", (DWORD)(ask(bodies[2], &IID_DD2) == bodies[2]));
    counts("  counts");
    line("dd7.from.dd2.same", (DWORD)(ask(bodies[2], &IID_DD7) == bodies[0]));
    counts("  counts");
    put("dd1:\r\n");
    objects(1);
    put("dd2:\r\n");
    objects(2);
    put("dd4:\r\n");
    objects(3);
    put("ddhold: exit\r\n");
    ExitProcess(42);
}
