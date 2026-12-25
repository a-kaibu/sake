/*
 * Direct3D 2・5・6 の装置を作る答えと、DirectDraw・IDirect3D・描画先の参照の数。Direct3D 2 の装置は面の QueryInterface で得る。
 */
#include "ddpix.h"
#include "d3dim.h"

#define TARGET 0x2000u

/* 版ごとの DirectDraw の番号。 */
static const DWORD OF[3] = {3, 2, 1};
static const struct known DEVICES[] = {
    {"ramp", {0xf2086b20u, 0x259f, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}}},
    {"rgb", {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}}},
    {"mmx", {0x881949a1u, 0xd6f3, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"hal", {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}}},
    {"tnl", {0xf5049e78u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}}},
    {"ref", {0x50936643u, 0x13e9, 0x11d1, {0x89, 0xaa, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"null", {0x8767df22u, 0xbacc, 0x11d1, {0x89, 0x69, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}}},
    {"other", {0x12345678u, 0, 0, {0, 0, 0, 0, 0, 0, 0, 0}}},
};
static const struct form COLOR = IS_RGB32;
static const struct form PALETTED = IS_PAL8;

static void *root3d;
static void *target;

static HRESULT device_of(DWORD version, const GUID *guid, void *surface, void **device) {
    *device = (void *)0x5a5a5a5a;
    if (version == 0) {
        return ((CALL3)SLOT(surface, 0))(surface, guid, device);
    }
    if (version == 1) {
        return (*(const DIRECT3D2VTBL *const *)root3d)->create_device(root3d, guid, surface, device);
    }
    return (*(const DIRECT3D3VTBL *const *)root3d)->create_device(root3d, guid, surface, device, NULL);
}

static void counts_of(void) {
    word("dd", refs(dd[3]));
    word("dd2", refs(dd[2]));
    word("dd4", refs(dd[1]));
    word("root", refs(root3d));
    word("target", refs(target));
}

static HRESULT target_of(DWORD version, const struct form *form, DWORD caps) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 16, 0, {caps, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    return make(OF[version], &wanted, &target);
}

/* 作った装置が答えるインターフェイス。 */
static void asked(DWORD version, void *device) {
    static const struct known ASKED[] = {
        {"unknown", {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}}},
        {"device", {0x64108800u, 0x957d, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
        {"device2", {0x93281501u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
        {"device3", {0xb0ab3b60u, 0x33d7, 0x11d1, {0xa9, 0x81, 0x00, 0xc0, 0x4f, 0xd7, 0xb1, 0x74}}},
        {"surface", {0x6c14db81u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}}},
        {"d3d2", {0x6aae1ec1u, 0x662a, 0x11d0, {0x88, 0x9d, 0x00, 0xaa, 0x00, 0xbb, 0xb7, 0x6a}}},
    };
    DWORD i;
    for (i = 0; i < sizeof ASKED / sizeof ASKED[0]; i++) {
        void *got = (void *)0x5a5a5a5a;
        HRESULT hr = ((CALL3)SLOT(device, 0))(device, &ASKED[i].iid, &got);
        put("    ");
        put(ASKED[i].name);
        word("hr", (DWORD)hr);
        if (hr == 0) {
            word("same", got == device);
            word("surface", got == target);
            word("refs", refs(got));
            word("left", release(got));
        } else {
            word("out", (DWORD)got);
        }
        put("\r\n");
    }
    if (version != 0) {
        void *owner = NULL;
        put("    owner");
        word("hr", (DWORD)(version == 1 ? ON(DEVICE2, device, get_direct3d) : ON(DEVICE3, device, get_direct3d))(device, &owner));
        word("same", owner == root3d);
        word("left", release(owner));
        put("\r\n");
    }
}

static void one(DWORD version, DWORD which, const struct form *form, DWORD caps, DWORD detail) {
    void *device;
    HRESULT hr = target_of(version, form, caps);
    put("  ");
    put(DEVICES[which].name);
    word("caps", caps);
    if (hr != 0) {
        word("target", (DWORD)hr);
        put("\r\n");
        return;
    }
    hr = device_of(version, &DEVICES[which].iid, target, &device);
    word("hr", (DWORD)hr);
    if (hr != 0) {
        word("out", (DWORD)device);
    } else {
        word("refs", refs(device));
    }
    counts_of();
    put("\r\n");
    if (hr == 0) {
        if (detail) {
            asked(version, device);
        }
        put("    end");
        word("device", release(device));
        counts_of();
        put("\r\n");
    }
    release(target);
}

static void version_of(DWORD version) {
    DWORD i;
    put(D3DS[version].name);
    put("\r\n");
    ((CALL3)SLOT(dd[OF[version]], 0))(dd[OF[version]], &D3DS[version].iid, &root3d);
    for (i = 0; i < sizeof DEVICES / sizeof DEVICES[0]; i++) {
        one(version, i, &COLOR, PLAIN | SYSTEM | TARGET, 1);
        one(version, i, &COLOR, PLAIN | SYSTEM, 0);
        one(version, i, &PALETTED, PLAIN | SYSTEM | TARGET, 0);
        one(version, i, &COLOR, PLAIN | VIDEO | TARGET, 0);
    }
    if (version == 2) {
        void *device = (void *)0x5a5a5a5a;
        target_of(version, &COLOR, PLAIN | SYSTEM | TARGET);
        put("  outer");
        word("hr", (DWORD)(*(const DIRECT3D3VTBL *const *)root3d)->create_device(root3d, &DEVICES[1].iid, target, &device, &target));
        word("out", (DWORD)device);
        put("\r\n");
        release(target);
    }
    release(root3d);
}

void entry(void) {
    DWORD version;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6make: start\r\n");
    open_all(OLD);
    for (version = 0; version < 3; version++) {
        version_of(version);
    }
    end_all();
    put("d3d6make: exit\r\n");
    ExitProcess(42);
}
