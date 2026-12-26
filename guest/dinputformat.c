/*
 * DirectInput 8 のキーボードとマウスへ自作のデータの形式 (DIDATAFORMAT) を据える時の答えと、状態の並び方の測定。
 * 据えられた形式ごとに、キーを押した状態とマウスを動かした状態を GetDeviceState で読み、書かれたバイトを出す。
 *
 * ウィンドウが前面にないときは、入力を送らずに now=other と書いて 3 で終わる。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

#define ANY_AXIS 0x00FFFF03u
#define ANY_BUTTON 0x00FFFF0Cu
#define OPTIONAL 0x80000000u
#define INSTANCE(n) ((DWORD)(n) << 8)

static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEYS_DEVICE = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEYGUID = {0x55728220, 0xd33c, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID BUTTONGUID = {0xa36d02f0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

IMPORT HRESULT WINAPI DirectInput8Create(HINSTANCE instance, DWORD version, const GUID *iid, void **out, void *outer);

static const GUID INPUT8A = {0xbf798030, 0x483a, 0x4da2, {0xaa, 0x99, 0x5d, 0x64, 0xed, 0x36, 0x97, 0x00}};

static HANDLE idle;
static HWND front;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 入力の配達を待ち、届いたメッセージを配る。 */
static void settle(void) {
    MSG msg;
    int i;
    for (i = 0; i < 5; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        WaitForSingleObject(idle, 10);
    }
}

/* 入力を送る前に、受け取るのが自分のウィンドウだと確かめる。 */
static void require_front(void) {
    if (GetForegroundWindow() != front) {
        put("now=other\r\n");
        ExitProcess(3);
    }
}

static void send(LONG dx, LONG dy, DWORD data, DWORD flags) {
    INPUT input;
    require_front();
    input.type = INPUT_MOUSE;
    input.u.mi.dx = dx;
    input.u.mi.dy = dy;
    input.u.mi.mouse_data = data;
    input.u.mi.flags = flags;
    input.u.mi.time = 0;
    input.u.mi.extra = 0;
    if (SendInput(1, &input, sizeof input) != 1) {
        put("send failed\r\n");
    }
    settle();
}

/*
 * ウィンドウを見せて前面にし、前面になったことを確かめる。入力を受けていないプロセスは前面を取れない (CI の Windows のコンソールの
 * ウィンドウが前面のまま残る) ので、取れなければ Alt を一度押して離し、入力を送ったプロセスになってからもう一度前面にする。
 */
static void bring(HWND window) {
    static INPUT alt[2];
    ShowWindow(window, SW_SHOWNORMAL);
    SetForegroundWindow(window);
    settle();
    if (GetForegroundWindow() != window) {
        alt[0].type = alt[1].type = INPUT_KEYBOARD;
        alt[0].u.ki.vk = alt[1].u.ki.vk = 0x12;
        alt[0].u.ki.scan = alt[1].u.ki.scan = 0x38;
        alt[1].u.ki.flags = KEYEVENTF_KEYUP;
        SendInput(2, alt, sizeof(INPUT));
        SetForegroundWindow(window);
        settle();
    }
    front = window;
    require_front();
}


#define STATE 40

/* 形式の一つのオブジェクト。guid は 0 が NULL、他は guids の番号。 */
typedef struct {
    BYTE guid;
    DWORD offset;
    DWORD type;
    DWORD flags;
} PART;

static const GUID *const guids[7] = {NULL, &XAXIS, &YAXIS, &ZAXIS, &KEYGUID, &BUTTONGUID, &MOUSE};

static void key(WORD scan, WORD vk, BOOL down) {
    INPUT input;
    BYTE *bytes = (BYTE *)&input;
    DWORD i;
    require_front();
    for (i = 0; i < sizeof input; i++) {
        bytes[i] = 0;
    }
    input.type = INPUT_KEYBOARD;
    input.u.ki.vk = vk;
    input.u.ki.scan = scan;
    input.u.ki.flags = down ? 0 : KEYEVENTF_KEYUP;
    if (SendInput(1, &input, sizeof input) != 1) {
        put("send failed\r\n");
    }
    settle();
}

static void hex(BYTE b) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    text[0] = digits[b >> 4];
    text[1] = digits[b & 15];
    text[2] = 0;
    put(text);
}

static void number(const char *before, DWORD v) {
    put(before);
    put_hex(v);
}

/* 状態を読み、0 でも見張りの 0x55 でもないバイトと、書かれた範囲を出す。 */
static DWORD skip;

static void read_state(const char *name, void *device, DWORD size) {
    BYTE bytes[STATE];
    HRESULT hr;
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0x55;
    }
    hr = SLOT(device, 9, GETSTATE)(device, size, bytes);
    put(name);
    number(" ", (DWORD)hr);
    put(" ");
    for (i = skip; i < size + 2 && i < sizeof bytes; i++) {
        hex(bytes[i]);
    }
    put("\r\n");
}

/* 画素 (x, y) の真ん中を指す MOUSEEVENTF_ABSOLUTE の動き (画面は 1024x768)。押すボタンが他の窓に届かないようにする。 */
static void go(LONG x, LONG y) {
    send(x * 64 + 32, (y * 65536 + 32768) / 768, 0, 0x8001u);
}

static void apply(void *device, BOOL mouse, const char *name, DWORD flags, DWORD data_size, const PART *parts, DWORD count) {
    static OBJECTFORMAT objects[260];
    DATAFORMAT format;
    HRESULT hr;
    DWORD i;
    for (i = 0; i < count; i++) {
        objects[i].guid = guids[parts[i].guid];
        objects[i].offset = parts[i].offset;
        objects[i].type = parts[i].type;
        objects[i].flags = parts[i].flags;
    }
    format.size = sizeof format;
    format.object_size = sizeof objects[0];
    format.flags = flags;
    format.data_size = data_size;
    format.count = count;
    format.objects = objects;
    SetLastError(MARK);
    hr = SLOT(device, 11, SETFORMAT)(device, &format);
    put(name);
    number(" set ", (DWORD)hr);
    number(" error ", GetLastError());
    put("\r\n");
    if (hr != 0 || data_size > STATE) {
        return;
    }
    if (mouse) {
        go(120, 105);
    }
    number("  acquire ", (DWORD)SLOT(device, 7, PLAIN)(device));
    put("\r\n");
    if (mouse) {
        read_state("  idle", device, data_size);
        go(123, 110);
        send(0, 0, 240, MOUSEEVENTF_WHEEL);
        send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
        send(0, 0, 0, MOUSEEVENTF_RIGHTDOWN);
        send(0, 0, 0, 0x0020u);
        read_state("  moved", device, data_size);
        read_state("  again", device, data_size);
        send(0, 0, 0, MOUSEEVENTF_LEFTUP);
        send(0, 0, 0, MOUSEEVENTF_RIGHTUP);
        send(0, 0, 0, 0x0040u);
    } else {
        read_state("  idle", device, data_size);
        key(0x01, 0x1B, TRUE);
        key(0x02, 0x31, TRUE);
        key(0x1E, 0x41, TRUE);
        key(0x30, 0x42, TRUE);
        read_state("  held", device, data_size);
        key(0x01, 0x1B, FALSE);
        key(0x02, 0x31, FALSE);
        key(0x1E, 0x41, FALSE);
        key(0x30, 0x42, FALSE);
    }
    read_state("  wrong_size", device, data_size + 4);
    number("  unacquire ", (DWORD)SLOT(device, 8, PLAIN)(device));
    put("\r\n");
}

#define RUN(device, mouse, name, flags, size, ...) \
    do { \
        static const PART parts_[] = {__VA_ARGS__}; \
        apply(device, mouse, name, flags, size, parts_, sizeof parts_ / sizeof parts_[0]); \
    } while (0)

static void mouse_table(void *d) {
    RUN(d, TRUE, "m.xy_button", 2, 12, {1, 0, ANY_AXIS, 0}, {2, 4, ANY_AXIS, 0}, {0, 8, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.buttons", 2, 4, {0, 0, ANY_BUTTON, 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0}, {0, 3, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.reversed", 2, 16, {2, 0, ANY_AXIS, 0}, {1, 4, ANY_AXIS, 0}, {0, 9, ANY_BUTTON, 0}, {0, 8, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.null_axes", 2, 12, {0, 8, ANY_AXIS, 0}, {0, 4, ANY_AXIS, 0}, {0, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "m.same_offset", 2, 4, {1, 0, ANY_AXIS, 0}, {2, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "m.same_button_offset", 2, 4, {0, 0, ANY_BUTTON, 0}, {0, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.overlap", 2, 8, {1, 0, ANY_AXIS, 0}, {0, 2, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.misaligned", 2, 8, {1, 2, ANY_AXIS, 0});
    RUN(d, TRUE, "m.size6", 2, 6, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "m.size0", 2, 0, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "m.button_size2", 2, 2, {0, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.outside", 2, 4, {1, 4, ANY_AXIS, 0});
    RUN(d, TRUE, "m.outside_optional", 2, 4, {3, 4, ANY_AXIS | OPTIONAL, 0});
    RUN(d, TRUE, "m.x_twice", 2, 8, {1, 0, ANY_AXIS, 0}, {1, 4, ANY_AXIS, 0});
    RUN(d, TRUE, "m.x_twice_optional", 2, 8, {1, 0, ANY_AXIS, 0}, {1, 4, ANY_AXIS | OPTIONAL, 0});
    RUN(d, TRUE, "m.four_axes", 2, 16, {0, 0, ANY_AXIS, 0}, {0, 4, ANY_AXIS, 0}, {0, 8, ANY_AXIS, 0}, {0, 12, ANY_AXIS, 0});
    RUN(d, TRUE, "m.four_axes_optional", 2, 16, {0, 0, ANY_AXIS, 0}, {0, 4, ANY_AXIS, 0}, {0, 8, ANY_AXIS, 0}, {0, 12, ANY_AXIS | OPTIONAL, 0});
    RUN(d, TRUE, "m.nine_buttons", 2, 12, {0, 0, ANY_BUTTON, 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0}, {0, 3, ANY_BUTTON, 0},
        {0, 4, ANY_BUTTON, 0}, {0, 5, ANY_BUTTON, 0}, {0, 6, ANY_BUTTON, 0}, {0, 7, ANY_BUTTON, 0}, {0, 8, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.instance_axis", 2, 8, {0, 0, 0x02 | INSTANCE(1), 0}, {0, 4, 0x02 | INSTANCE(0), 0});
    RUN(d, TRUE, "m.instance_button", 2, 4, {0, 0, 0x04 | INSTANCE(1), 0}, {0, 1, 0x04 | INSTANCE(0), 0});
    RUN(d, TRUE, "m.instance_missing", 2, 4, {0, 0, 0x02 | INSTANCE(5), 0});
    RUN(d, TRUE, "m.abs_type", 2, 4, {1, 0, 0x00FFFF01, 0});
    RUN(d, TRUE, "m.rel_type", 2, 4, {1, 0, 0x00FFFF02, 0});
    RUN(d, TRUE, "m.type0", 2, 4, {1, 0, 0x00FFFF00, 0});
    RUN(d, TRUE, "m.type_axis_button", 2, 4, {0, 0, 0x00FFFF0F, 0}, {0, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.key_guid", 2, 4, {4, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.key_guid_optional", 2, 4, {4, 0, ANY_BUTTON | OPTIONAL, 0}, {0, 1, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.button_guid", 2, 4, {5, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.other_guid", 2, 4, {6, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.x_as_button", 2, 4, {1, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.aspect", 2, 4, {1, 0, ANY_AXIS, 0x100});
    RUN(d, TRUE, "m.object_flags", 2, 4, {1, 0, ANY_AXIS, 0x200});
    skip = 4;
    RUN(d, TRUE, "m.absolute", 1, 8, {1, 0, ANY_AXIS, 0}, {0, 4, ANY_BUTTON, 0});
    RUN(d, TRUE, "m.no_axis_flag", 0, 8, {1, 0, ANY_AXIS, 0}, {0, 4, ANY_BUTTON, 0});
    skip = 0;
    RUN(d, TRUE, "m.both_flags", 3, 4, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "m.flag4", 4, 4, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "m.optional_only", 2, 4, {4, 0, ANY_BUTTON | OPTIONAL, 0});
    RUN(d, TRUE, "m.second_optional", 2, 8, {1, 0, ANY_AXIS | OPTIONAL, 0}, {4, 6, ANY_BUTTON | OPTIONAL, 0});
    apply(d, TRUE, "m.empty", 2, 4, NULL, 0);
}

static void keyboard_table(void *d) {
    RUN(d, FALSE, "k.instances", 2, 4, {4, 0, 0x0C | INSTANCE(0x1E), 0}, {4, 1, 0x0C | INSTANCE(0x01), 0}, {4, 2, 0x04 | INSTANCE(0x30), 0});
    RUN(d, FALSE, "k.any", 2, 4, {0, 0, ANY_BUTTON, 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0}, {0, 3, ANY_BUTTON, 0});
    RUN(d, FALSE, "k.any_key_guid", 2, 4, {4, 3, ANY_BUTTON, 0}, {4, 1, ANY_BUTTON, 0});
    RUN(d, FALSE, "k.mixed", 2, 4, {0, 0, 0x0C | INSTANCE(0x02), 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0});
    RUN(d, FALSE, "k.same_instance", 2, 4, {4, 0, 0x0C | INSTANCE(0x1E), 0}, {4, 1, 0x0C | INSTANCE(0x1E), 0});
    RUN(d, FALSE, "k.same_instance_optional", 2, 4, {4, 0, 0x0C | INSTANCE(0x1E), 0}, {4, 1, 0x8000000Cu | INSTANCE(0x1E), 0});
    RUN(d, FALSE, "k.missing_instance", 2, 4, {4, 0, 0x0C | INSTANCE(0xFF), 0});
    RUN(d, FALSE, "k.missing_optional", 2, 4, {4, 0, 0x0C | INSTANCE(0xFF) | OPTIONAL, 0}, {4, 1, 0x0C | INSTANCE(0x1E), 0});
    RUN(d, FALSE, "k.axis", 2, 4, {1, 0, ANY_AXIS, 0});
    RUN(d, FALSE, "k.axis_optional", 2, 8, {1, 0, ANY_AXIS | OPTIONAL, 0}, {4, 5, 0x0C | INSTANCE(0x30), 0});
    RUN(d, FALSE, "k.absolute", 1, 4, {4, 0, 0x0C | INSTANCE(0x1E), 0});
    RUN(d, FALSE, "k.noflags", 0, 4, {4, 0, 0x0C | INSTANCE(0x1E), 0});
    RUN(d, FALSE, "k.toggle", 2, 4, {0, 0, 0x00FFFF08, 0});
    RUN(d, FALSE, "k.lower_wins", 2, 4, {4, 0, 0x0C | INSTANCE(0x1F), 0}, {4, 0, 0x0C | INSTANCE(0x1E), 0});
    RUN(d, FALSE, "k.higher_first", 2, 4, {4, 0, 0x0C | INSTANCE(0x1E), 0}, {4, 0, 0x0C | INSTANCE(0x1F), 0});
    RUN(d, FALSE, "k.idle_below", 2, 4, {4, 0, 0x0C | INSTANCE(0x2F), 0}, {4, 0, 0x0C | INSTANCE(0x30), 0});
    RUN(d, FALSE, "k.idle_below_reversed", 2, 4, {4, 0, 0x0C | INSTANCE(0x30), 0}, {4, 0, 0x0C | INSTANCE(0x2F), 0});
    RUN(d, FALSE, "k.wide", 2, 32, {4, 31, 0x0C | INSTANCE(0x1E), 0}, {4, 17, 0x0C | INSTANCE(0x30), 0});
}


/* 絶対の軸の値は実行ごとに違うので、最初の読みからの差だけを出す。 */
static void deltas(void *device, const char *name, LONG *first) {
    LONG state[4] = {0};
    HRESULT hr = SLOT(device, 9, GETSTATE)(device, sizeof state, state);
    DWORD i;
    put(name);
    number(" ", (DWORD)hr);
    for (i = 0; i < 3; i++) {
        number(" ", (DWORD)(state[i] - first[i]));
    }
    put("\r\n");
}

static void absolute(void *d) {
    static const PART parts[3] = {{1, 0, ANY_AXIS, 0}, {2, 4, ANY_AXIS, 0}, {3, 8, ANY_AXIS, 0}};
    static OBJECTFORMAT objects[3];
    DATAFORMAT format;
    LONG first[4] = {0};
    DWORD i;
    for (i = 0; i < 3; i++) {
        objects[i].guid = guids[parts[i].guid];
        objects[i].offset = parts[i].offset;
        objects[i].type = parts[i].type;
        objects[i].flags = 0;
    }
    format.size = sizeof format;
    format.object_size = sizeof objects[0];
    format.flags = 1;
    format.data_size = 16;
    format.count = 3;
    format.objects = objects;
    number("abs set ", (DWORD)SLOT(d, 11, SETFORMAT)(d, &format));
    put("\r\n");
    go(120, 105);
    SLOT(d, 7, PLAIN)(d);
    SLOT(d, 9, GETSTATE)(d, sizeof first, first);
    go(123, 110);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    deltas(d, "abs.moved", first);
    SLOT(d, 8, PLAIN)(d);
    go(130, 117);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    SLOT(d, 7, PLAIN)(d);
    deltas(d, "abs.reacquired", first);
    go(131, 119);
    deltas(d, "abs.moved_again", first);
    SLOT(d, 8, PLAIN)(d);
    format.flags = 2;
    SLOT(d, 11, SETFORMAT)(d, &format);
    SLOT(d, 7, PLAIN)(d);
    go(135, 123);
    SLOT(d, 8, PLAIN)(d);
    format.flags = 1;
    SLOT(d, 11, SETFORMAT)(d, &format);
    SLOT(d, 7, PLAIN)(d);
    deltas(d, "abs.after_relative", first);
    SLOT(d, 8, PLAIN)(d);
}

/* 一つのオブジェクトだけの必須の形式を、インスタンス 0 から 255 で据えて、受けたものを 1 で出す。 */
static void instances(void *d, const char *name, DWORD type) {
    OBJECTFORMAT object;
    DATAFORMAT format;
    DWORD i;
    put(name);
    put(" ");
    object.guid = NULL;
    object.offset = 0;
    object.flags = 0;
    format.size = sizeof format;
    format.object_size = sizeof object;
    format.flags = 2;
    format.data_size = 4;
    format.count = 1;
    format.objects = &object;
    for (i = 0; i < 256; i++) {
        object.type = type | INSTANCE(i);
        put(SLOT(d, 11, SETFORMAT)(d, &format) == 0 ? "1" : "0");
    }
    put("\r\n");
}

/* 良い形式の後で頭の誤った形式を据え、前の形式が残るかを取得と読み取りで見る。 */
static void lost(void *d, const char *name, DWORD flags, DWORD data_size, DWORD struct_size, DWORD count) {
    static OBJECTFORMAT object;
    DATAFORMAT format;
    object.guid = &XAXIS;
    object.offset = 0;
    object.type = ANY_AXIS;
    object.flags = 0;
    format.size = sizeof format;
    format.object_size = sizeof object;
    format.flags = 2;
    format.data_size = 4;
    format.count = 1;
    format.objects = &object;
    SLOT(d, 11, SETFORMAT)(d, &format);
    format.size = struct_size;
    format.flags = flags;
    format.data_size = data_size;
    format.count = count;
    format.objects = NULL;
    put(name);
    number(" set ", (DWORD)SLOT(d, 11, SETFORMAT)(d, &format));
    number(" acquire ", (DWORD)SLOT(d, 7, PLAIN)(d));
    put("\r\n");
    SLOT(d, 8, PLAIN)(d);
}

static void mouse_more(void *d) {
    RUN(d, TRUE, "n.y_then_x", 2, 4, {2, 0, ANY_AXIS, 0}, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "n.x_then_button", 2, 4, {1, 0, ANY_AXIS, 0}, {0, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "n.button_then_x", 2, 4, {0, 0, ANY_BUTTON, 0}, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "n.button_in_axis", 2, 4, {0, 1, ANY_BUTTON, 0}, {2, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "n.five_buttons", 2, 8, {0, 0, ANY_BUTTON, 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0}, {0, 3, ANY_BUTTON, 0}, {0, 4, ANY_BUTTON, 0});
    RUN(d, TRUE, "n.six_buttons", 2, 8, {0, 0, ANY_BUTTON, 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0}, {0, 3, ANY_BUTTON, 0}, {0, 4, ANY_BUTTON, 0},
        {0, 5, ANY_BUTTON, 0});
    RUN(d, TRUE, "n.eight_buttons", 2, 8, {0, 0, ANY_BUTTON, 0}, {0, 1, ANY_BUTTON, 0}, {0, 2, ANY_BUTTON, 0}, {0, 3, ANY_BUTTON, 0}, {0, 4, ANY_BUTTON, 0},
        {0, 5, ANY_BUTTON, 0}, {0, 6, ANY_BUTTON, 0}, {0, 7, ANY_BUTTON, 0});
    RUN(d, TRUE, "n.unmatched_outside", 2, 4, {4, 100, ANY_BUTTON | OPTIONAL, 0});
    RUN(d, TRUE, "n.unmatched_edge", 2, 4, {4, 4, ANY_BUTTON | OPTIONAL, 0});
    RUN(d, TRUE, "n.unmatched_misaligned", 2, 8, {4, 2, ANY_AXIS | OPTIONAL, 0});
    RUN(d, TRUE, "n.unmatched_axis_outside", 2, 4, {4, 2, ANY_AXIS | OPTIONAL, 0});
    RUN(d, TRUE, "n.button_outside_optional", 2, 4, {0, 4, ANY_BUTTON | OPTIONAL, 0});
    RUN(d, TRUE, "n.axis_button_guidless_at2", 2, 8, {0, 2, 0x00FFFF0F, 0});
    RUN(d, TRUE, "n.button_guid_any_type_at3", 2, 8, {5, 3, 0x00FFFF0F, 0});
    RUN(d, TRUE, "n.relaxis1", 2, 4, {0, 0, 0x01 | INSTANCE(1), 0});
    RUN(d, TRUE, "n.relaxis2", 2, 4, {0, 0, 0x01 | INSTANCE(2), 0});
    RUN(d, TRUE, "n.button3", 2, 4, {0, 0, 0x04 | INSTANCE(3), 0}, {0, 1, 0x04 | INSTANCE(4), 0}, {0, 2, 0x04 | INSTANCE(5), 0});
    RUN(d, TRUE, "n.size1", 2, 1, {0, 0, ANY_BUTTON, 0});
    RUN(d, TRUE, "n.velocity_optional", 2, 4, {1, 0, ANY_AXIS | OPTIONAL, 0x200});
    RUN(d, TRUE, "n.velocity_button", 2, 4, {0, 0, ANY_BUTTON, 0x200});
    RUN(d, TRUE, "n.position_button", 2, 4, {0, 0, ANY_BUTTON, 0x100});
    RUN(d, TRUE, "n.flags_1", 2, 4, {0, 0, ANY_BUTTON, 1});
    apply(d, TRUE, "n.big", 2, 0x10000, NULL, 0);
    apply(d, TRUE, "n.empty0", 2, 0, NULL, 0);
    RUN(d, TRUE, "o.idle_then_pressed", 2, 4, {0, 0, 0x04 | INSTANCE(6), 0}, {0, 0, 0x04 | INSTANCE(3), 0});
    RUN(d, TRUE, "o.pressed_then_idle", 2, 4, {0, 0, 0x04 | INSTANCE(3), 0}, {0, 0, 0x04 | INSTANCE(6), 0});
    RUN(d, TRUE, "o.toggle", 2, 4, {0, 0, 0x00FFFF08, 0});
    RUN(d, TRUE, "o.push", 2, 4, {0, 0, 0x00FFFF04, 0});
    RUN(d, TRUE, "o.attr_ffactuator", 2, 4, {0, 0, ANY_BUTTON | 0x01000000, 0});
    RUN(d, TRUE, "o.attr_fftrigger", 2, 4, {0, 0, ANY_BUTTON | 0x02000000, 0});
    RUN(d, TRUE, "o.attr_vendor", 2, 4, {0, 0, ANY_BUTTON | 0x04000000, 0});
    RUN(d, TRUE, "o.attr_alias", 2, 4, {0, 0, ANY_BUTTON | 0x08000000, 0});
    RUN(d, TRUE, "o.attr_output", 2, 4, {0, 0, ANY_BUTTON | 0x10000000, 0});
    RUN(d, TRUE, "o.attr_high", 2, 4, {0, 0, ANY_BUTTON | 0x20000000, 0});
    RUN(d, TRUE, "o.type_high_instance", 2, 4, {0, 0, 0x0C | 0x00FFFF00, 0}, {0, 1, 0x0C | 0x00FF0000, 0});
    RUN(d, TRUE, "o.attr_40", 2, 4, {0, 0, ANY_BUTTON | 0x40000000, 0});
    lost(d, "l.flags", 3, 4, sizeof(DATAFORMAT), 0);
    lost(d, "l.size", 2, 6, sizeof(DATAFORMAT), 0);
    lost(d, "l.struct", 2, 4, 12, 0);
    lost(d, "l.null_objects", 2, 4, sizeof(DATAFORMAT), 1);
    lost(d, "l.huge", 2, 0x7ffffffc, sizeof(DATAFORMAT), 0);
    lost(d, "l.huge_negative", 2, 0xfffffffc, sizeof(DATAFORMAT), 0);
    RUN(d, TRUE, "n.good", 2, 4, {1, 0, ANY_AXIS, 0});
    RUN(d, TRUE, "n.bad", 2, 8, {1, 2, ANY_AXIS, 0});
    number("n.kept.acquire ", (DWORD)SLOT(d, 7, PLAIN)(d));
    put("\r\n");
    read_state("n.kept", d, 4);
    SLOT(d, 8, PLAIN)(d);
}

/* 種を決めた乱数で作る形式。 */
static DWORD seed = 0x2545f491u;

static DWORD pick(DWORD n) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed % n;
}

static void random_formats(void *d, BOOL mouse, DWORD rounds) {
    static const DWORD sizes[8] = {4, 8, 12, 16, 20, 16, 8, 6};
    static const DWORD kinds[8] = {ANY_AXIS, ANY_BUTTON, ANY_BUTTON, 0x04 | INSTANCE(0), 0x02 | INSTANCE(1), 0x04 | INSTANCE(1), 0x00FFFF02, 0x0C | INSTANCE(0x1E)};
    PART parts[6];
    DWORD round, i, count, size;
    char name[8];
    for (round = 0; round < rounds; round++) {
        size = sizes[pick(8)];
        count = 1 + pick(5);
        for (i = 0; i < count; i++) {
            static const BYTE mice[8] = {0, 0, 0, 1, 2, 3, 0, 1};
            static const BYTE keys[8] = {0, 0, 4, 4, 4, 0, 4, 1};
            parts[i].guid = mouse ? mice[pick(8)] : keys[pick(8)];
            parts[i].type = mouse ? kinds[pick(7)] : (pick(2) ? ANY_BUTTON : (0x0C | INSTANCE(1 + pick(0x30))));
            if (pick(3) == 0) {
                parts[i].type |= OPTIONAL;
            }
            parts[i].offset = pick(4) == 0 ? pick(size + 2) : 4 * pick(size / 4 + 1);
            parts[i].flags = 0;
            number("  part ", parts[i].guid);
            number(" ", parts[i].offset);
            number(" ", parts[i].type);
            put("\r\n");
        }
        name[0] = mouse ? 'm' : 'k';
        name[1] = 'r';
        name[2] = (char)('0' + round / 10);
        name[3] = (char)('0' + round % 10);
        name[4] = 0;
        number("random size ", size);
        put("\r\n");
        apply(d, mouse, name, 2, size, parts, count);
    }
}

static void *device_of(void *input, const GUID *guid, HWND window) {
    void *device = NULL;
    SLOT(input, 3, CREATEDEVICE)(input, guid, &device, NULL);
    line("device", device != NULL);
    if (device == NULL) {
        ExitProcess(2);
    }
    line("coop", (DWORD)SLOT(device, 13, SETCOOP)(device, window, 2u | 4u));
    return device;
}

IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);

/* 同じ絶対の移動を、DirectInput 5 と 8 のマウスで読み比べる。 */
static void both(void *old, void *new_) {
    static const PART parts[2] = {{1, 0, ANY_AXIS, 0}, {2, 4, ANY_AXIS, 0}};
    static OBJECTFORMAT objects[2];
    DATAFORMAT format;
    LONG a[2], b[2];
    DWORD i;
    for (i = 0; i < 2; i++) {
        objects[i].guid = guids[parts[i].guid];
        objects[i].offset = parts[i].offset;
        objects[i].type = parts[i].type;
        objects[i].flags = 0;
    }
    format.size = sizeof format;
    format.object_size = sizeof objects[0];
    format.flags = 2;
    format.data_size = 8;
    format.count = 2;
    format.objects = objects;
    go(120, 105);
    SLOT(old, 11, SETFORMAT)(old, &format);
    SLOT(new_, 11, SETFORMAT)(new_, &format);
    SLOT(old, 7, PLAIN)(old);
    SLOT(new_, 7, PLAIN)(new_);
    SLOT(old, 9, GETSTATE)(old, 8, a);
    SLOT(new_, 9, GETSTATE)(new_, 8, b);
    go(127, 111);
    SLOT(old, 9, GETSTATE)(old, 8, a);
    SLOT(new_, 9, GETSTATE)(new_, 8, b);
    number("both.old ", (DWORD)a[0]);
    number(" ", (DWORD)a[1]);
    number(" new ", (DWORD)b[0]);
    number(" ", (DWORD)b[1]);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL;
    void *device;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputFormat";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputFormat", "format", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("input", (DWORD)DirectInput8Create(wc.instance, 0x800u, &INPUT8A, &input, NULL));
    if (input == NULL) {
        ExitProcess(1);
    }
    bring(window);
    device = device_of(input, &MOUSE, window);
    mouse_table(device);
    mouse_more(device);
    absolute(device);
    instances(device, "mouse.any", 0x0Fu);
    instances(device, "mouse.relaxis", 0x01);
    instances(device, "mouse.button", 0x04);
    {
        void *classic = NULL, *old = NULL;
        DirectInputCreateA(wc.instance, 0x500u, &classic, NULL);
        SLOT(classic, 3, CREATEDEVICE)(classic, &MOUSE, &old, NULL);
        SLOT(old, 13, SETCOOP)(old, window, 2u | 4u);
        both(old, device);
    }
    random_formats(device, TRUE, 60);
    device = device_of(input, &KEYS_DEVICE, window);
    keyboard_table(device);
    instances(device, "key.button", 0x0C);
    random_formats(device, FALSE, 30);
    put("dinputformat: end\r\n");
    ExitProcess(42);
}
