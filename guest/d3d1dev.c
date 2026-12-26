/*
 * IDirect3DDevice (Direct3D の最初の装置) の行列・場面・初期化・能力の答え。装置は面の QueryInterface で得る。行列の番号は
 * そのまま書き、割り当ての順と、消した番号の再利用を見る。
 */
#include "ddpix.h"
#include "d3dim.h"

int _fltused = 0;

static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const struct form COLOR = IS_RGB32;

#define DEV(method) ON(DEVICE1, device, method)

static void *root3d;
static void *target;
static void *device;
static float matrix[16];

static void say(const char *name, HRESULT hr) {
    put("  ");
    put(name);
    word("hr", (DWORD)hr);
}

static void end_line(void) {
    put("\r\n");
}

static void fill(float value) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        matrix[i] = value + (float)(int)i;
    }
}

static void dump(void) {
    const DWORD *words = (const DWORD *)(const void *)matrix;
    DWORD i;
    for (i = 0; i < 16; i++) {
        put(" ");
        put_hex(words[i]);
    }
}

static void get(const char *name, DWORD handle) {
    HRESULT hr;
    fill(100.0f);
    hr = DEV(get_matrix)(device, handle, matrix);
    say(name, hr);
    word("handle", handle);
    dump();
    end_line();
}

static void set(const char *name, DWORD handle, float value) {
    fill(value);
    say(name, DEV(set_matrix)(device, handle, matrix));
    word("handle", handle);
    end_line();
}

static DWORD create(const char *name) {
    DWORD handle = 0x5a5a5a5a;
    say(name, DEV(create_matrix)(device, &handle));
    word("handle", handle);
    end_line();
    return handle;
}

static void matrices(void) {
    DWORD first;
    DWORD second;
    DWORD third;
    first = create("create");
    second = create("create");
    get("fresh", first);
    set("set", first, 1.0f);
    set("set", second, 2.0f);
    get("get", first);
    get("get", second);
    set("set zero", 0, 3.0f);
    get("get zero", 0);
    set("set unknown", 0x1234, 3.0f);
    get("get unknown", 0x1234);
    say("delete", DEV(delete_matrix)(device, first));
    end_line();
    get("get deleted", first);
    set("set deleted", first, 4.0f);
    say("delete again", DEV(delete_matrix)(device, first));
    end_line();
    say("delete unknown", DEV(delete_matrix)(device, 0x1234));
    end_line();
    say("delete zero", DEV(delete_matrix)(device, 0));
    end_line();
    third = create("create after delete");
    get("reused", third);
    get("kept", second);
}

static void scenes(void) {
    say("end before begin", DEV(end_scene)(device));
    end_line();
    say("begin", DEV(begin_scene)(device));
    end_line();
    say("begin twice", DEV(begin_scene)(device));
    end_line();
    say("end", DEV(end_scene)(device));
    end_line();
    say("end twice", DEV(end_scene)(device));
    end_line();
}

static void others(void) {
    void *owner = NULL;
    say("initialize", DEV(initialize)(device, root3d, &SOFT_RGB, NULL));
    end_line();
    say("direct3d", DEV(get_direct3d)(device, &owner));
    word("same", owner == root3d);
    if (owner != NULL) {
        word("left", release(owner));
    }
    end_line();
}

void entry(void) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 16, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    HRESULT hr;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1dev: start\r\n");
    open_all(OLD);
    for (i = 0; i < 7; i++) {
        wanted.format[i] = COLOR.format[i];
    }
    hr = ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root3d);
    say("root", hr);
    end_line();
    hr = make(3, &wanted, &target);
    say("target", hr);
    end_line();
    hr = ((CALL3)SLOT(target, 0))(target, &SOFT_RGB, &device);
    say("device", hr);
    end_line();
    if (hr != 0) {
        ExitProcess(1);
    }
    matrices();
    scenes();
    others();
    word("device", release(device));
    word("target", release(target));
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1dev: exit\r\n");
    ExitProcess(42);
}
