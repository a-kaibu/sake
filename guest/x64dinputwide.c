/*
 * DirectInput 8 で、番地の幅により形の変わる所の測定: 出力先に書くバイト数、データの形式の構造体の大きさ、緩衝の記録の大きさ、
 * DIPROP_APPDATA (DIPROPPOINTER)。出力先は 0xDD で埋めて全バイトを書き出し、番地そのものは出さない。
 */
#include "out.h"
#include "dinput.h"

typedef HRESULT(WINAPI *GETPROP)(void *self, const void *id, void *header);
typedef HRESULT(WINAPI *SETPROP)(void *self, const void *id, const void *header);
typedef HRESULT(WINAPI *GETDATA)(void *self, DWORD object_size, void *data, DWORD *count, DWORD flags);
typedef HRESULT(WINAPI *CREATEEFFECT)(void *self, const GUID *guid, const void *effect, void **out, void *outer);
typedef HRESULT(WINAPI *FORCESTATE)(void *self, DWORD *out);

static const GUID IID_UNKNOWN_HERE = {0x12345678, 0x1234, 0x1234, {1, 2, 3, 4, 5, 6, 7, 8}};
static OBJECTFORMAT objects[256];
static DATAFORMAT keyboard_format;
static unsigned long long slot;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void result(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void bytes(const char *name, const void *at, DWORD size) {
    DWORD i;
    put(name);
    for (i = 0; i < size; i++) {
        put(" ");
        put_hex(((const BYTE *)at)[i]);
    }
    put("\r\n");
}

static void **fill(void) {
    slot = 0xddddddddddddddddULL;
    SetLastError(MARK);
    return (void **)&slot;
}

/* 得た番地は実行ごとに変わるので、0 かと上の 4 バイトが書かれたかだけを出す。 */
static void *taken(const char *name) {
    put(name);
    put(" null=");
    put_hex(slot == 0);
    put(" high_untouched=");
    put_hex((DWORD)(slot >> 32) == 0xddddddddu);
    put("\r\n");
    return (void *)slot;
}

static void format(const char *name, void *device, DWORD size, DWORD object_size) {
    DATAFORMAT value = keyboard_format;
    value.size = size;
    value.object_size = object_size;
    SetLastError(MARK);
    result(name, SLOT(device, 11, SETFORMAT)(device, &value));
}

static void data(const char *name, void *device, DWORD object_size) {
    static BYTE items[64 * 24];
    DWORD count = 16;
    SetLastError(MARK);
    result(name, SLOT(device, 10, GETDATA)(device, object_size, items, &count, 0));
    line("  count", count);
}

static void property(const char *name, void *device, DWORD id, DWORD size, DWORD header, BOOL set) {
    static DWORD p[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        p[i] = 0xddddddddu;
    }
    p[0] = size;
    p[1] = header;
    p[2] = 0x1E;
    p[3] = 1; /* DIPH_BYOFFSET */
    if (set) {
        p[4] = 0x55667788u;
        p[5] = 0x11223344u;
    }
    SetLastError(MARK);
    result(name, set ? SLOT(device, 6, SETPROP)(device, (const void *)(unsigned long long)id, p) : SLOT(device, 5, GETPROP)(device, (const void *)(unsigned long long)id, p));
    if (!set) {
        bytes("  bytes", p, sizeof p);
    }
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module;
    HWND window;
    void *input;
    void *device;
    void *self;
    DWORD i;
    static const DWORD buffer[5] = {20, 16, 0, 0, 16};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64dinputwide: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = module;
    wc.class_name = "SakeDinputWide";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputWide", "SakeDinputWide", 0x02CA0000u, 0, 0, 640, 480, NULL, NULL, module, NULL);
    line("window", window != NULL);

    result("create.version_0700", DirectInput8Create(module, 0x0700u, &IID_DI8A, fill(), NULL));
    bytes("  out", &slot, 8);
    result("create.unknown", DirectInput8Create(module, DIRECTINPUT_VERSION, &IID_UNKNOWN_HERE, fill(), NULL));
    bytes("  out", &slot, 8);
    result("create", DirectInput8Create(module, DIRECTINPUT_VERSION, &IID_DI8A, fill(), NULL));
    input = taken("  out");
    result("query.unknown", SLOT(input, 0, QIFN)(input, &IID_UNKNOWN_HERE, fill()));
    bytes("  out", &slot, 8);
    result("query.same", SLOT(input, 0, QIFN)(input, &IID_DI8A, fill()));
    self = taken("  out");
    line("  same", self == input);
    line("  release", SLOT(input, 2, REFFN)(input));
    result("device.bad_guid", SLOT(input, 3, CREATEDEVICE)(input, &KEY, fill(), NULL));
    bytes("  out", &slot, 8);
    result("device", SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, fill(), NULL));
    device = taken("  out");

    for (i = 0; i < 256; i++) {
        objects[i].guid = &KEY;
        objects[i].offset = i;
        objects[i].type = 0x8000000Cu | (i << 8);
        objects[i].flags = 0;
    }
    keyboard_format.flags = 2u;
    keyboard_format.data_size = 256u;
    keyboard_format.count = 256u;
    keyboard_format.objects = objects;
    line("sizeof.format", sizeof keyboard_format);
    line("sizeof.object", sizeof objects[0]);
    format("format.narrow_size", device, 24, sizeof objects[0]);
    format("format", device, sizeof keyboard_format, sizeof objects[0]);

    SetLastError(MARK);
    result("buffer", SLOT(device, 6, SETPROP)(device, (const void *)1ULL, buffer));
    SetLastError(MARK);
    result("coop", SLOT(device, 13, SETCOOP)(device, window, 10u));
    property("appdata.set.20", device, 22, 20, 16, TRUE);
    property("appdata.set.24", device, 22, 24, 16, TRUE);
    property("appdata.get.20", device, 22, 20, 16, FALSE);
    property("appdata.get.24", device, 22, 24, 16, FALSE);
    SetLastError(MARK);
    result("acquire", SLOT(device, 7, PLAIN)(device));
    data("data.16", device, 16);
    data("data.20", device, 20);
    data("data.24", device, 24);
    property("appdata.get.acquired", device, 22, 24, 16, FALSE);
    result("effect", SLOT(device, 18, CREATEEFFECT)(device, &KEY, NULL, fill(), NULL));
    bytes("  out", &slot, 8);
    fill();
    result("force_state", SLOT(device, 22, FORCESTATE)(device, (DWORD *)&slot));
    bytes("  out", &slot, 8);
    SetLastError(MARK);
    result("unacquire", SLOT(device, 8, PLAIN)(device));
    line("device.release", SLOT(device, 2, REFFN)(device));
    line("input.release", SLOT(input, 2, REFFN)(input));
    line("destroy", (DWORD)DestroyWindow(window));
    put("x64dinputwide: end\r\n");
    ExitProcess(42);
}
