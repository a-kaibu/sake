
/*
 * DirectInput 8 のキーボードとマウスの GetDeviceData と、バッファの大きさと軸の形式の SetProperty・GetProperty。
 *
 * ウィンドウが前面にないときは、入力を送らずに now=other と書いて 3 で終わる。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEYS_DEVICE = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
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



static OBJECTFORMAT mouse_objects[7];
static OBJECTFORMAT key_objects[256];
static DATAFORMAT c_mouse, c_keys;

static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

/* dinput.h の c_dfDIMouse と c_dfDIKeyboard。 */
static void formats(void) {
    static const GUID *const axes[3] = {&XAXIS, &YAXIS, &ZAXIS};
    DWORD i;
    for (i = 0; i < 7; i++) {
        mouse_objects[i].guid = i < 3 ? axes[i] : NULL;
        mouse_objects[i].offset = i < 3 ? i * 4 : 12 + (i - 3);
        mouse_objects[i].type = i < 3 ? (i == 2 ? 0x80FFFF03u : 0x00FFFF03u) : (i < 5 ? 0x00FFFF0Cu : 0x80FFFF0Cu);
        mouse_objects[i].flags = 0;
    }
    c_mouse.size = sizeof c_mouse;
    c_mouse.object_size = sizeof mouse_objects[0];
    c_mouse.flags = 2;
    c_mouse.data_size = 16;
    c_mouse.count = 7;
    c_mouse.objects = mouse_objects;
    for (i = 0; i < 256; i++) {
        key_objects[i].guid = &KEY;
        key_objects[i].offset = i;
        key_objects[i].type = 0x8000000Cu | (i << 8);
        key_objects[i].flags = 0;
    }
    c_keys.size = sizeof c_keys;
    c_keys.object_size = sizeof key_objects[0];
    c_keys.flags = 2;
    c_keys.data_size = 256;
    c_keys.count = 256;
    c_keys.objects = key_objects;
}

typedef struct {
    DWORD size, header, object, how, data, high;
} PROPDW;

typedef struct {
    DWORD ofs, data, time, seq, app;
} DATA;

typedef HRESULT(WINAPI *GETPROP)(void *self, const void *id, void *header);
typedef HRESULT(WINAPI *SETPROP)(void *self, const void *id, const void *header);
typedef HRESULT(WINAPI *GETDATA)(void *self, DWORD object_size, DATA *data, DWORD *count, DWORD flags);

static void number(const char *before, DWORD v) {
    put(before);
    put_hex(v);
}

static void result(const char *name, HRESULT hr) {
    put(name);
    number(" ", (DWORD)hr);
    put("\r\n");
}

static void set_prop(const char *name, void *d, DWORD id, DWORD size, DWORD header, DWORD object, DWORD how, DWORD data) {
    PROPDW p;
    p.size = size;
    p.header = header;
    p.object = object;
    p.how = how;
    p.data = data;
    p.high = data;
    result(name, SLOT(d, 6, SETPROP)(d, (const void *)id, &p));
}

static void get_prop(const char *name, void *d, DWORD id, DWORD size, DWORD header, DWORD object, DWORD how) {
    PROPDW p;
    HRESULT hr;
    p.size = size;
    p.header = header;
    p.object = object;
    p.how = how;
    p.data = 0x55555555u;
    p.high = 0x55555555u;
    hr = SLOT(d, 5, GETPROP)(d, (const void *)id, &p);
    put(name);
    number(" ", (DWORD)hr);
    number(" data ", p.data);
    number(" high ", p.high);
    put("\r\n");
}

static DWORD last_seq, last_time, axis_last[3];
static BOOL axis_seen[3];
static BOOL absolute_axes;

static void data(const char *name, void *d, DWORD object_size, BOOL with_data, DWORD capacity, BOOL with_count, DWORD flags) {
    static DATA items[64];
    DWORD count = capacity, i;
    HRESULT hr;
    for (i = 0; i < 64; i++) {
        items[i].ofs = 0x55555555u;
    }
    hr = SLOT(d, 10, GETDATA)(d, object_size, with_data ? items : NULL, with_count ? &count : NULL, flags);
    put(name);
    number(" ", (DWORD)hr);
    if (with_count) {
        number(" count ", count);
    }
    put("\r\n");
    if (hr < 0 || !with_count || !with_data) {
        return;
    }
    for (i = 0; i < count && i < 64; i++) {
        DATA *e = object_size == 16 ? (DATA *)((BYTE *)items + 16 * i) : &items[i];
        number("    ofs ", e->ofs);
        if (absolute_axes && e->ofs < 12) {
            if (axis_seen[e->ofs / 4]) {
                number(" moved ", e->data - axis_last[e->ofs / 4]);
            } else {
                put(" first");
                axis_seen[e->ofs / 4] = TRUE;
            }
            axis_last[e->ofs / 4] = e->data;
        } else {
            number(" data ", e->data);
        }
        number(" dseq ", e->seq - last_seq);
        number(" later ", e->time >= last_time);
        if (object_size == 20) {
            number(" app ", e->app);
        }
        put("\r\n");
        last_seq = e->seq;
        last_time = e->time;
    }
}


static void go(LONG x, LONG y) {
    send(x * 64 + 32, (y * 65536 + 32768) / 768, 0, 0x8001u);
}

/* マウスの事象を一通り: 動き (x と y を一度に)・ホイール・左ボタンの押し離し。 */
static void mouse_events(void) {
    go(120, 105);
    go(123, 110);
    send(0, 0, 240, MOUSEEVENTF_WHEEL);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
}

static void rel_move(void) {
    send(6, 0, 0, 0x0001u);
}

static void keys(void) {
    key(0x1E, 0x41, TRUE);
    key(0x30, 0x42, TRUE);
    key(0x1E, 0x41, TRUE);
    key(0x1E, 0x41, FALSE);
    key(0x30, 0x42, FALSE);
}

static void *device_of(void *input, const GUID *guid) {
    void *d = NULL;
    SLOT(input, 3, CREATEDEVICE)(input, guid, &d, NULL);
    return d;
}

/* オブジェクトを位置で引いたときに、E_NOTIMPL (ある) を返す位置と、NOTFOUND でも E_NOTIMPL でもない位置を並べる。 */
static void offsets(const char *name, void *d, DWORD limit) {
    PROPDW p;
    DWORD i;
    HRESULT hr;
    put(name);
    for (i = 0; i < limit; i++) {
        p.size = 20;
        p.header = 16;
        p.object = i;
        p.how = 1;
        p.data = 0;
        hr = SLOT(d, 5, GETPROP)(d, (const void *)1, &p);
        if ((DWORD)hr != 0x80070002u) {
            number(" ", i);
            if ((DWORD)hr != 0x80004001u) {
                number(":", (DWORD)hr);
            }
        }
    }
    put("\r\n");
}

static void by_ids(void *d, BOOL mouse) {
    static const DWORD mouse_ids[8] = {0x001, 0x101, 0x201, 0x304, 0x404, 0x504, 0x604, 0x704};
    static const DWORD key_ids[4] = {0x104, 0x1E04, 0x3004, 0x8004};
    DWORD i;
    for (i = 0; i < (mouse ? 8u : 4u); i++) {
        DWORD id = mouse ? mouse_ids[i] : key_ids[i];
        number("id ", id);
        get_prop("", d, 1, 20, 16, id, 2);
        number("id ", id);
        set_prop(" mode", d, 2, 20, 16, id, 2, 1);
    }
}

static void property_checks(void *d, BOOL mouse) {
    get_prop("buffer.get.default", d, 1, 20, 16, 0, 0);
    get_prop("mode.get.default", d, 2, 20, 16, 0, 0);
    set_prop("buffer.set.bad_size", d, 1, 19, 16, 0, 0, 8);
    set_prop("buffer.set.bad_header", d, 1, 20, 12, 0, 0, 8);
    get_prop("buffer.get.bad_size", d, 1, 24, 16, 0, 0);
    get_prop("buffer.get.bad_header", d, 1, 20, 12, 0, 0);
    set_prop("buffer.set.by_offset", d, 1, 20, 16, 0, 1, 8);
    set_prop("buffer.set.object", d, 1, 20, 16, 4, 0, 8);
    set_prop("buffer.set.bad_how", d, 1, 20, 16, 0, 3, 8);
    offsets("offsets", d, mouse ? 24 : 256);
    by_ids(d, mouse);
    set_prop("buffer.set.zero", d, 1, 20, 16, 0, 0, 0);
    set_prop("buffer.set", d, 1, 20, 16, 0, 0, 8);
    set_prop("buffer.set.again", d, 1, 20, 16, 0, 0, 8);
    get_prop("buffer.get", d, 1, 20, 16, 0, 0);
    set_prop("buffer.set.huge", d, 1, 20, 16, 0, 0, 0xFFFFFFFFu);
    get_prop("buffer.get.huge", d, 1, 20, 16, 0, 0);
    set_prop("mode.set.bad", d, 2, 20, 16, 0, 0, 2);
    set_prop("mode.set.abs", d, 2, 20, 16, 0, 0, 0);
    set_prop("mode.set.abs.again", d, 2, 20, 16, 0, 0, 0);
    get_prop("mode.get", d, 2, 20, 16, 0, 0);
    result("format.after_abs", SLOT(d, 11, SETFORMAT)(d, mouse ? &c_mouse : &c_keys));
    get_prop("mode.get.after_format", d, 2, 20, 16, 0, 0);
    get_prop("buffer.get.after_format", d, 1, 20, 16, 0, 0);
    set_prop("mode.set.rel", d, 2, 20, 16, 0, 0, 1);
}

static void buffered(void *d, BOOL mouse, void *window) {
    data("data.no_format", d, 20, TRUE, 16, TRUE, 0);
    result("format", SLOT(d, 11, SETFORMAT)(d, mouse ? &c_mouse : &c_keys));
    result("coop", SLOT(d, 13, SETCOOP)(d, window, 2u | 4u));
    data("data.idle", d, 20, TRUE, 16, TRUE, 0);
    property_checks(d, mouse);
    set_prop("buffer.zero", d, 1, 20, 16, 0, 0, 0);
    result("acquire.unbuffered", SLOT(d, 7, PLAIN)(d));
    data("data.unbuffered", d, 20, TRUE, 16, TRUE, 0);
    set_prop("buffer.acquired", d, 1, 20, 16, 0, 0, 8);
    set_prop("mode.acquired", d, 2, 20, 16, 0, 0, 1);
    get_prop("buffer.get.acquired", d, 1, 20, 16, 0, 0);
    result("unacquire", SLOT(d, 8, PLAIN)(d));

    set_prop("buffer.8", d, 1, 20, 16, 0, 0, 8);
    go(120, 105);
    result("acquire", SLOT(d, 7, PLAIN)(d));
    data("data.empty", d, 20, TRUE, 16, TRUE, 0);
    if (mouse) {
        mouse_events();
    } else {
        keys();
    }
    data("data.bad_size", d, 24, TRUE, 16, TRUE, 0);
    data("data.size16", d, 16, TRUE, 16, TRUE, 0);
    data("data.bad_flags", d, 20, TRUE, 16, TRUE, 2);
    data("data.peek.two", d, 20, TRUE, 2, TRUE, 1);
    data("data.peek.null", d, 20, FALSE, 0xFFFFFFFFu, TRUE, 1);
    data("data.two", d, 20, TRUE, 2, TRUE, 0);
    data("data.zero", d, 20, TRUE, 0, TRUE, 0);
    data("data.rest", d, 20, TRUE, 16, TRUE, 0);
    data("data.after", d, 20, TRUE, 16, TRUE, 0);
    if (mouse) {
        mouse_events();
        mouse_events();
    } else {
        keys();
        keys();
        keys();
    }
    data("data.overflow.peek", d, 20, TRUE, 16, TRUE, 1);
    data("data.overflow.null", d, 20, FALSE, 0, TRUE, 0);
    data("data.overflow", d, 20, TRUE, 16, TRUE, 0);
    data("data.overflow.after", d, 20, TRUE, 16, TRUE, 0);
    if (mouse) {
        mouse_events();
        mouse_events();
    } else {
        keys();
        keys();
        keys();
    }
    data("data.flush", d, 20, FALSE, 0xFFFFFFFFu, TRUE, 0);
    data("data.flushed", d, 20, TRUE, 16, TRUE, 0);
    if (mouse) {
        rel_move();
        rel_move();
    } else {
        key(0x1E, 0x41, TRUE);
        key(0x1E, 0x41, FALSE);
    }
    data("data.relative", d, 20, TRUE, 16, TRUE, 0);
    if (mouse) {
        send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    } else {
        key(0x1E, 0x41, TRUE);
    }
    result("unacquire.held", SLOT(d, 8, PLAIN)(d));
    data("data.unacquired", d, 20, TRUE, 16, TRUE, 0);
    result("acquire.again", SLOT(d, 7, PLAIN)(d));
    data("data.again", d, 20, TRUE, 16, TRUE, 0);
    if (mouse) {
        send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    } else {
        key(0x1E, 0x41, FALSE);
    }
    data("data.release", d, 20, TRUE, 16, TRUE, 0);
    result("unacquire.last", SLOT(d, 8, PLAIN)(d));

    set_prop("mode.abs", d, 2, 20, 16, 0, 0, 0);
    go(120, 105);
    result("acquire.abs", SLOT(d, 7, PLAIN)(d));
    absolute_axes = mouse;
    if (mouse) {
        rel_move();
        rel_move();
        send(0, 0, 240, MOUSEEVENTF_WHEEL);
        send(0, 0, 240, MOUSEEVENTF_WHEEL);
    } else {
        keys();
    }
    data("data.abs", d, 20, TRUE, 16, TRUE, 0);
    absolute_axes = FALSE;
    result("unacquire.abs", SLOT(d, 8, PLAIN)(d));
    set_prop("mode.back", d, 2, 20, 16, 0, 0, 1);

}

static void keeps(void *d) {
    set_prop("keep.buffer", d, 1, 20, 16, 0, 0, 8);
    result("keep.acquire", SLOT(d, 7, PLAIN)(d));
    rel_move();
    result("keep.unacquire", SLOT(d, 8, PLAIN)(d));
    set_prop("keep.same", d, 1, 20, 16, 0, 0, 8);
    result("keep.acquire", SLOT(d, 7, PLAIN)(d));
    data("keep.after_same", d, 20, TRUE, 16, TRUE, 0);
    rel_move();
    result("keep.unacquire", SLOT(d, 8, PLAIN)(d));
    set_prop("keep.larger", d, 1, 20, 16, 0, 0, 16);
    result("keep.acquire", SLOT(d, 7, PLAIN)(d));
    data("keep.after_larger", d, 20, TRUE, 16, TRUE, 0);
    result("keep.unacquire", SLOT(d, 8, PLAIN)(d));
}

/* 絶対の軸の状態の、二度の読みの差。 */
static void absolute_state(void *d) {
    static BYTE first[16], second[16];
    HRESULT hr;
    set_prop("abs.mode", d, 2, 20, 16, 0, 0, 0);
    result("abs.acquire", SLOT(d, 7, PLAIN)(d));
    rel_move();
    hr = SLOT(d, 9, GETSTATE)(d, 16, first);
    number("abs.state.first ", (DWORD)hr);
    put("\r\n");
    rel_move();
    rel_move();
    hr = SLOT(d, 9, GETSTATE)(d, 16, second);
    number("abs.state.second ", (DWORD)hr);
    number(" moved.x ", *(DWORD *)second - *(DWORD *)first);
    put("\r\n");
    result("abs.unacquire", SLOT(d, 8, PLAIN)(d));
    result("abs.reacquire", SLOT(d, 7, PLAIN)(d));
    rel_move();
    hr = SLOT(d, 9, GETSTATE)(d, 16, second);
    number("abs.state.reacquired ", (DWORD)hr);
    number(" moved.x ", *(DWORD *)second - *(DWORD *)first);
    put("\r\n");
    result("abs.unacquire", SLOT(d, 8, PLAIN)(d));
    set_prop("abs.back", d, 2, 20, 16, 0, 0, 1);
}

static void state(const char *name, void *d, BOOL mouse) {
    static BYTE bytes[256];
    DWORD size = mouse ? 16 : 256, i;
    HRESULT hr = SLOT(d, 9, GETSTATE)(d, size, bytes);
    put(name);
    number(" ", (DWORD)hr);
    if (hr == 0) {
        for (i = 0; i < size; i++) {
            if (bytes[i] != 0) {
                number(" [", i);
                number("]=", bytes[i]);
            }
        }
    }
    put("\r\n");
}

static void both_reads(const char *name, void *d, BOOL mouse) {
    state(name, d, mouse);
    data(name, d, 20, TRUE, 16, TRUE, 0);
}

static void rel_moves(DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        rel_move();
    }
}

static void mouse_more(void *d) {
    set_prop("more.buffer", d, 1, 20, 16, 0, 0, 8);
    set_prop("more.mode", d, 2, 20, 16, 0, 0, 1);
    go(100, 100);
    result("more.acquire", SLOT(d, 7, PLAIN)(d));
    go(110, 100);
    both_reads("abs.first", d, TRUE);
    go(120, 100);
    both_reads("abs.second", d, TRUE);
    go(130, 105);
    both_reads("abs.third", d, TRUE);
    rel_move();
    both_reads("abs.then.rel", d, TRUE);
    go(140, 100);
    both_reads("abs.after.rel", d, TRUE);
    go(140, 100);
    both_reads("abs.same", d, TRUE);
    result("more.unacquire", SLOT(d, 8, PLAIN)(d));
    go(100, 100);
    result("more.reacquire", SLOT(d, 7, PLAIN)(d));
    go(101, 100);
    both_reads("abs.again.first", d, TRUE);
    go(102, 100);
    both_reads("abs.again.second", d, TRUE);
    rel_moves(7);
    data("full.seven", d, 20, TRUE, 16, TRUE, 0);
    rel_moves(8);
    data("over.zero", d, 20, TRUE, 0, TRUE, 0);
    data("over.after.zero", d, 20, TRUE, 16, TRUE, 0);
    rel_moves(8);
    data("over.peek", d, 20, TRUE, 3, TRUE, 1);
    data("over.peek.again", d, 20, TRUE, 3, TRUE, 1);
    data("over.read", d, 20, TRUE, 3, TRUE, 0);
    data("over.read.again", d, 20, TRUE, 16, TRUE, 0);
    rel_moves(8);
    state("over.state", d, TRUE);
    data("over.after.state", d, 20, TRUE, 16, TRUE, 0);
    result("more.unacquire", SLOT(d, 8, PLAIN)(d));
    set_prop("one.buffer", d, 1, 20, 16, 0, 0, 1);
    result("one.acquire", SLOT(d, 7, PLAIN)(d));
    rel_move();
    data("one.one", d, 20, TRUE, 16, TRUE, 0);
    rel_moves(2);
    data("one.two", d, 20, TRUE, 16, TRUE, 0);
    result("one.unacquire", SLOT(d, 8, PLAIN)(d));
    set_prop("two.buffer", d, 1, 20, 16, 0, 0, 2);
    result("two.acquire", SLOT(d, 7, PLAIN)(d));
    rel_move();
    data("two.one", d, 20, TRUE, 16, TRUE, 0);
    rel_moves(2);
    data("two.two", d, 20, TRUE, 16, TRUE, 0);
    result("two.unacquire", SLOT(d, 8, PLAIN)(d));
    go(120, 100);
    set_prop("held.buffer", d, 1, 20, 16, 0, 0, 8);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    result("held.acquire", SLOT(d, 7, PLAIN)(d));
    both_reads("held.down", d, TRUE);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    both_reads("held.up", d, TRUE);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    both_reads("held.again.down", d, TRUE);
    result("held.unacquire", SLOT(d, 8, PLAIN)(d));
    result("held.reacquire", SLOT(d, 7, PLAIN)(d));
    both_reads("held.reacquired", d, TRUE);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    both_reads("held.released", d, TRUE);
    result("held.unacquire", SLOT(d, 8, PLAIN)(d));
}

static void keys_more(void *d) {
    set_prop("more.buffer", d, 1, 20, 16, 0, 0, 8);
    key(0x1E, 0x41, TRUE);
    result("held.acquire", SLOT(d, 7, PLAIN)(d));
    both_reads("held.down", d, FALSE);
    key(0x1E, 0x41, FALSE);
    both_reads("held.up", d, FALSE);
    key(0x1E, 0x41, TRUE);
    both_reads("held.again.down", d, FALSE);
    result("held.unacquire", SLOT(d, 8, PLAIN)(d));
    result("held.reacquire", SLOT(d, 7, PLAIN)(d));
    both_reads("held.reacquired", d, FALSE);
    key(0x1E, 0x41, TRUE);
    both_reads("held.repeat", d, FALSE);
    key(0x1E, 0x41, FALSE);
    both_reads("held.released", d, FALSE);
    key(0x1E, 0x41, TRUE);
    key(0x1E, 0x41, FALSE);
    both_reads("held.tap", d, FALSE);
    result("held.unacquire", SLOT(d, 8, PLAIN)(d));
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputData";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputData", "buffer", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("input", (DWORD)DirectInput8Create(wc.instance, 0x800u, &INPUT8A, &input, NULL));
    if (input == NULL) {
        ExitProcess(1);
    }
    formats();
    bring(window);
    {
        void *mouse = device_of(input, &MOUSE), *keys_device = device_of(input, &KEYS_DEVICE);
        put("== mouse\r\n");
        buffered(mouse, TRUE, window);
        put("== keyboard\r\n");
        buffered(keys_device, FALSE, window);
        put("== mouse more\r\n");
        mouse_more(mouse);
        put("== keyboard more\r\n");
        keys_more(keys_device);
        put("== keep\r\n");
        keeps(mouse);
        put("== absolute state\r\n");
        absolute_state(mouse);
    }
    put("dinputdata: end\r\n");
    ExitProcess(42);
}
