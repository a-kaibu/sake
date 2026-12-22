/*
 * DirectInput 7 (DINPUT.dll) の縦の測定 (体験版 4025 の使い方): DirectInputCreateEx の行列 (版・IID・NULL)、照会と参照の数、
 * CreateDeviceEx (IDirectInputDevice7A など) の行列、キーボードの SetDataFormat・SetCooperativeLevel
 * (DISCL_NONEXCLUSIVE | DISCL_FOREGROUND | DISCL_NOWINKEY) と、隠れたウィンドウでの Acquire・GetDeviceState・Unacquire。
 *
 * 出力には、実行のたびに変わる値 (アドレス) と、機械につながった装置で変わる値を含めない。キーもマウスも送らない。
 */
#include "out.h"
#include "dinput.h"

typedef HRESULT(WINAPI *CREATEDEVICEEX)(void *self, const GUID *guid, const GUID *iid, void **out, void *outer);

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID DI1A = {0x89521360, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DI1W = {0x89521361, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DI2A = {0x5944e662, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DI2W = {0x5944e663, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DI7A = {0x9a4cb684, 0x236d, 0x11d3, {0x8e, 0x9d, 0x00, 0xc0, 0x4f, 0x68, 0x44, 0xae}};
static const GUID DI7W = {0x9a4cb685, 0x236d, 0x11d3, {0x8e, 0x9d, 0x00, 0xc0, 0x4f, 0x68, 0x44, 0xae}};
static const GUID DEV1A = {0x5944e680, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DEV1W = {0x5944e681, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DEV2A = {0x5944e682, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DEV2W = {0x5944e683, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID DEV7A = {0x57d7c6bc, 0x2356, 0x11d3, {0x8e, 0x9d, 0x00, 0xc0, 0x4f, 0x68, 0x44, 0xae}};
static const GUID DEV7W = {0x57d7c6bd, 0x2356, 0x11d3, {0x8e, 0x9d, 0x00, 0xc0, 0x4f, 0x68, 0x44, 0xae}};
static OBJECTFORMAT objects[256];
static DATAFORMAT keyboard_format;
static BYTE state[260];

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

static void made(const char *name, HRESULT hr, const void *got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put(" out=");
    put_hex(got == NULL ? 0u : (got == (const void *)0x1234 ? 2u : 1u));
    put("\r\n");
    SetLastError(MARK);
}

static void create(const char *name, HINSTANCE instance, DWORD version, const GUID *iid) {
    void *got = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = DirectInputCreateEx(instance, version, iid, &got, NULL);
    made(name, hr, got);
    if (hr == 0) {
        line("  release", SLOT(got, 2, REFFN)(got));
    }
}

static void query(const char *name, void *self, const GUID *iid) {
    void *got = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(self, 0, QIFN)(self, iid, &got);
    made(name, hr, got);
    if (hr == 0) {
        line("  same", got == self);
        line("  vtable", *(void **)got == *(void **)self);
        line("  release", SLOT(got, 2, REFFN)(got));
    }
}

static void device_ex(const char *name, void *input, const GUID *guid, const GUID *iid) {
    void *got = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(input, 9, CREATEDEVICEEX)(input, guid, iid, &got, NULL);
    made(name, hr, got);
    if (hr == 0) {
        line("  release", SLOT(got, 2, REFFN)(got));
    }
}

static void get_state(const char *name, void *device, DWORD size) {
    DWORD i;
    DWORD changed = 0;
    HRESULT hr;
    for (i = 0; i < sizeof state; i++) {
        state[i] = 0x55;
    }
    SetLastError(MARK);
    hr = SLOT(device, 9, GETSTATE)(device, size, state);
    result(name, hr);
    for (i = 0; i < sizeof state; i++) {
        if (state[i] != 0x55) {
            changed++;
        }
    }
    line("  written", changed);
}

static void simple(const char *name, void *device, int slot) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, slot, PLAIN)(device);
    result(name, hr);
}

static void cooperate(const char *name, void *device, HWND hwnd, DWORD flags) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, 13, SETCOOP)(device, hwnd, flags);
    result(name, hr);
}

static void format(const char *name, void *device, const DATAFORMAT *value) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, 11, SETFORMAT)(device, value);
    result(name, hr);
}

/* 体験版の装置の作り方と、NOWINKEY を足した協調レベルの組。 */
static void *device_steps(void *input, HWND window) {
    void *device = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(input, 9, CREATEDEVICEEX)(input, &KEYBOARD, &DEV7A, &device, NULL);
    made("device", hr, device);
    if (hr != 0) {
        ExitProcess(2);
    }
    query("query.unknown", device, &IID_UNKNOWN);
    query("query.1a", device, &DEV1A);
    query("query.2a", device, &DEV2A);
    query("query.7a", device, &DEV7A);
    query("query.1w", device, &DEV1W);
    query("query.2w", device, &DEV2W);
    query("query.7w", device, &DEV7W);
    query("query.8a", device, &IID_DEV8A);
    query("query.input", device, &DI7A);
    get_state("fresh.state", device, 256u);
    simple("fresh.acquire", device, 7);
    format("format", device, &keyboard_format);
    cooperate("coop.nowinkey", device, window, 0x10u);
    cooperate("coop.nowinkey_foreground", device, window, 0x14u);
    cooperate("coop.nowinkey_nonexclusive", device, window, 0x12u);
    cooperate("coop.nowinkey_background", device, window, 0x1Au);
    cooperate("coop.nowinkey_exclusive_background", device, window, 0x19u);
    cooperate("coop.nowinkey_no_window", device, NULL, 0x16u);
    cooperate("coop.nowinkey_no_window_background", device, NULL, 0x1Au);
    cooperate("coop.bit_20", device, window, 0x26u);
    cooperate("coop.trial", device, window, 0x16u);
    simple("hidden.acquire", device, 7);
    get_state("hidden.state", device, 256u);
    simple("hidden.unacquire", device, 8);
    return device;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL;
    void *keyboard;
    void *device;
    HRESULT hr;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinput7: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = module;
    wc.class_name = "SakeDinput7";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinput7", "SakeDinput7", WS_POPUP, 100, 100, 200, 150, NULL, NULL, module, NULL);
    line("window", window != NULL);
    for (i = 0; i < 256; i++) {
        objects[i].guid = &KEY;
        objects[i].offset = i;
        objects[i].type = 0x8000000Cu | (i << 8);
        objects[i].flags = 0;
    }
    keyboard_format.size = sizeof keyboard_format;
    keyboard_format.object_size = sizeof objects[0];
    keyboard_format.flags = 2u;
    keyboard_format.data_size = 256u;
    keyboard_format.count = 256u;
    keyboard_format.objects = objects;

    create("create.7a", module, 0x0700u, &DI7A);
    create("create.7w", module, 0x0700u, &DI7W);
    create("create.2a", module, 0x0700u, &DI2A);
    create("create.2w", module, 0x0700u, &DI2W);
    create("create.1a", module, 0x0700u, &DI1A);
    create("create.1w", module, 0x0700u, &DI1W);
    create("create.unknown", module, 0x0700u, &IID_UNKNOWN);
    create("create.8a", module, 0x0700u, &IID_DI8A);
    create("create.device_iid", module, 0x0700u, &DEV7A);
    create("create.version_0", module, 0u, &DI7A);
    create("create.version_1", module, 1u, &DI7A);
    create("create.version_0300", module, 0x0300u, &DI7A);
    create("create.version_0500", module, 0x0500u, &DI7A);
    create("create.version_050a", module, 0x050Au, &DI7A);
    create("create.version_0600", module, 0x0600u, &DI7A);
    create("create.version_06ff", module, 0x06ffu, &DI7A);
    create("create.version_0701", module, 0x0701u, &DI7A);
    create("create.version_0800", module, 0x0800u, &DI7A);
    create("create.version_max", module, 0xffffffffu, &DI7A);
    create("create.no_instance", NULL, 0x0700u, &DI7A);
    create("create.no_instance_old", NULL, 0x0500u, &DI7A);
    create("create.no_instance_bad_iid", NULL, 0x0700u, &DEV7A);
    SetLastError(MARK);
    result("create.no_out", DirectInputCreateEx(module, 0x0700u, &DI7A, NULL, NULL));

    SetLastError(MARK);
    hr = DirectInputCreateEx(module, 0x0700u, &DI7A, &input, NULL);
    result("input", hr);
    if (hr != 0) {
        ExitProcess(1);
    }
    line("input.addref", SLOT(input, 1, REFFN)(input));
    line("input.release", SLOT(input, 2, REFFN)(input));
    query("input.query.unknown", input, &IID_UNKNOWN);
    query("input.query.1a", input, &DI1A);
    query("input.query.2a", input, &DI2A);
    query("input.query.7a", input, &DI7A);
    query("input.query.1w", input, &DI1W);
    query("input.query.2w", input, &DI2W);
    query("input.query.7w", input, &DI7W);
    query("input.query.8a", input, &IID_DI8A);

    device_ex("device.7a", input, &KEYBOARD, &DEV7A);
    device_ex("device.7w", input, &KEYBOARD, &DEV7W);
    device_ex("device.2a", input, &KEYBOARD, &DEV2A);
    device_ex("device.1a", input, &KEYBOARD, &DEV1A);
    device_ex("device.unknown", input, &KEYBOARD, &IID_UNKNOWN);
    device_ex("device.8a", input, &KEYBOARD, &IID_DEV8A);
    device_ex("device.input_iid", input, &KEYBOARD, &DI7A);
    device_ex("device.bad_guid", input, &KEY, &DEV7A);
    device_ex("device.bad_both", input, &KEY, &DI7A);
    device_ex("device.no_guid", input, NULL, &DEV7A);
    SetLastError(MARK);
    result("device.no_out", SLOT(input, 9, CREATEDEVICEEX)(input, &KEYBOARD, &DEV7A, NULL, NULL));
    device = (void *)0x1234;
    SetLastError(MARK);
    hr = SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &device, NULL);
    made("device.plain", hr, device);
    if (hr == 0) {
        query("device.plain.7a", device, &DEV7A);
        line("device.plain.release", SLOT(device, 2, REFFN)(device));
    }

    keyboard = device_steps(input, window);
    line("keyboard.release", SLOT(keyboard, 2, REFFN)(keyboard));
    line("input.release", SLOT(input, 2, REFFN)(input));
    line("destroy", (DWORD)DestroyWindow(window));
    put("dinput7: exit\r\n");
    ExitProcess(42);
}
