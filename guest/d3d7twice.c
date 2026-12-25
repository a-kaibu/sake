/*
 * 一つの DirectDraw の本体に IDirect3D7 を何度も問い合わせたときの、オブジェクトの同一性と参照の数 (体験版 9ecf は描画の装置を
 * 作り直すたびに問い合わせる)。描画の装置が生きている間と放した後の、本体・IDirect3D7・描画先の参照の数も書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

#define LAST_ERROR 0x4D2u

typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *CREATE_DEVICE)(void *self, const GUID *guid, SURFACE *target, void **device);

static DWORD add_ref(void *object) {
    return ((REFFN)(*(void ***)object)[1])(object);
}

static DWORD release(void *object) {
    return ((REFFN)(*(void ***)object)[2])(object);
}

/* `object` の参照の数 (AddRef と Release を一つずつ呼んで見る)。 */
static void count(const char *name, void *object) {
    DWORD raised = add_ref(object);
    line(name, raised);
    line(name, release(object));
}

static void *query(const char *name, void *object) {
    void *found = NULL;
    HRESULT hr;
    SetLastError(LAST_ERROR);
    hr = ((QIFN)(*(void ***)object)[0])(object, &IID_D3D7, &found);
    line(name, (DWORD)hr);
    line("  error", GetLastError());
    if (found == NULL) {
        ExitProcess(44);
    }
    return found;
}

static void counts(const char *name, void *dd, void *d3d, void *target) {
    put(name);
    put("\r\n");
    count("  dd", dd);
    count("  d3d", d3d);
    count("  target", target);
}

/* 装置を二つ作って放す間の参照の数。 */
static void devices(DD *dd, void *d3d) {
    static DDSURFACEDESC2 desc;
    SURFACE *target = NULL;
    void *one = NULL;
    void *two = NULL;
    void *held = NULL;
    desc.size = sizeof desc;
    desc.flags = 0x1007;
    desc.width = 16;
    desc.height = 16;
    desc.caps.caps = 0x2840;
    desc.format.size = 32;
    desc.format.flags = 0x40;
    desc.format.bit_count = 32;
    desc.format.red_mask = 0xff0000;
    desc.format.green_mask = 0xff00;
    desc.format.blue_mask = 0xff;
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("target", (DWORD)dd->vtbl->create_surface(dd, &desc, &target, NULL));
    if (target == NULL) {
        ExitProcess(45);
    }
    counts("before", dd, d3d, target);
    line("device.one", (DWORD)((CREATE_DEVICE)(*(void ***)d3d)[4])(d3d, &GUID_RGB, target, &one));
    if (one == NULL) {
        ExitProcess(46);
    }
    counts("with.one", dd, d3d, target);
    count("  one", one);
    line("device.two", (DWORD)((CREATE_DEVICE)(*(void ***)d3d)[4])(d3d, &GUID_RGB, target, &two));
    if (two == NULL) {
        ExitProcess(47);
    }
    counts("with.two", dd, d3d, target);
    line("get_direct3d", (DWORD)((HRESULT(WINAPI *)(void *, void **))(*(void ***)one)[7])(one, &held));
    line("  same", (DWORD)(held == d3d));
    counts("with.held", dd, d3d, target);
    line("release.held", release(held));
    line("release.one", release(one));
    counts("without.one", dd, d3d, target);
    line("release.two", release(two));
    counts("without.two", dd, d3d, target);
    line("release.target", release(target));
}

void entry(void) {
    void *dd = NULL;
    void *first;
    void *second;
    void *third;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("create", (DWORD)DirectDrawCreateEx(NULL, &dd, &IID_DD7, NULL));
    if (dd == NULL) {
        ExitProcess(43);
    }
    count("dd.fresh", dd);
    first = query("first", dd);
    count("d3d.first", first);
    count("dd.first", dd);
    second = query("second", dd);
    line("second.same", (DWORD)(second == first));
    count("d3d.second", second);
    count("dd.second", dd);
    line("release.second", release(second));
    line("release.first", release(first));
    count("dd.released", dd);
    /* 使う側の参照が尽きても、本体が持つ同じオブジェクトが返る。 */
    third = query("third", dd);
    line("third.same", (DWORD)(third == first));
    count("d3d.third", third);
    devices((DD *)dd, third);
    count("dd.devices", dd);
    line("release.third", release(third));
    line("release.dd", release(dd));
    ExitProcess(42);
}
