/*
 * 登録した生の入力の WM_INPUT の縦断シナリオ (体験版 35b2 の Unity が使う)。
 *
 * 見えるポップアップを前面にし、RegisterRawInputDevices でマウスとキーボードを登録して、SendInput と SetCursorPos の入力で
 * 取り出したメッセージの順と、GetRawInputData の大きさと中身を書く。登録していない種類の入力、フォーカスを追う登録
 * (受け手が NULL)、取り除かない PeekMessageA、旗 RIDEV_NOLEGACY、GetQueueStatus の QS_RAWINPUT も確かめる。
 * SetMessageExtraInfo の値を消す取り出しも書く。前面でなければ入力を送らずに終わる。
 *
 * 相対の移動の後の位置はポインタの速さの設定で変わるので書かない。動きを送らない段では、ポインタの揺れの WM_MOUSEMOVE も
 * 書かない。キーは IME が受け取らない F2 と左の矢印を使う。
 */
#include "out.h"
#include "input.h"

typedef struct { unsigned short page, usage; DWORD flags; HWND target; } RAWDEVICE;

IMPORT BOOL WINAPI RegisterRawInputDevices(const RAWDEVICE *devices, UINT count, UINT size);
IMPORT UINT WINAPI GetRawInputData(HANDLE input, UINT command, void *data, UINT *size, UINT header);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT LPARAM WINAPI GetMessageExtraInfo(void);
IMPORT LPARAM WINAPI SetMessageExtraInfo(LPARAM value);

#define WM_INPUT 0x00FFu

static HWND window;
static HANDLE idle;
static int quiet = 1;

static void word(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void raw_data(HANDLE input) {
    DWORD data[16];
    UINT size = 77, got, i;
    SetLastError(1234u);
    got = GetRawInputData(input, 0x10000003u, NULL, &size, 16);
    word("    query", got);
    word(" size", size);
    word(" error", GetLastError());
    put("\r\n");
    size = 15;
    SetLastError(1234u);
    got = GetRawInputData(input, 0x10000003u, data, &size, 16);
    word("    short", got);
    word(" size", size);
    word(" error", GetLastError());
    put("\r\n");
    for (i = 0; i < 16; i++) {
        data[i] = 0xCCCCCCCCu;
    }
    size = sizeof data;
    SetLastError(1234u);
    got = GetRawInputData(input, 0x10000003u, data, &size, 16);
    word("    input", got);
    word(" size", size);
    word(" error", GetLastError());
    put("\r\n     ");
    for (i = 0; i < 13; i++) {
        put(" ");
        put_hex(data[i]);
    }
    put("\r\n");
    size = 77;
    SetLastError(1234u);
    got = GetRawInputData(input, 0x10000005u, NULL, &size, 16);
    word("    header.query", got);
    word(" size", size);
    for (i = 0; i < 16; i++) {
        data[i] = 0xCCCCCCCCu;
    }
    size = 16;
    got = GetRawInputData(input, 0x10000005u, data, &size, 16);
    word(" header", got);
    word(" size", size);
    word(" error", GetLastError());
    put("\r\n     ");
    for (i = 0; i < 5; i++) {
        put(" ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!quiet && (msg == WM_INPUT || (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST) || (msg >= WM_KEYFIRST && msg <= WM_KEYLAST))) {
        word("  proc", msg);
        word(" wparam", wparam);
        put("\r\n");
    }
    if (msg == WM_INPUT) {
        LRESULT result;
        SetLastError(1234u);
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        word("    default", (DWORD)result);
        word(" error", GetLastError());
        put("\r\n");
        return result;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void settle(void) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

/* `moves` は、動きを送った段か (0 なら WM_MOUSEMOVE を書かない)、位置が決まっているか (2)。 */
static void drain(const char *phase, int moves, int peek) {
    MSG msg;
    HANDLE previous = NULL;
    UINT mask = moves ? 0x0407u : 0x0405u;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    word("  status", GetQueueStatus(mask));
    word(" again", GetQueueStatus(mask));
    put("\r\n");
    if (peek) {
        BOOL some = PeekMessageA(&msg, window, WM_INPUT, WM_INPUT, PM_NOREMOVE);
        word("  peek", (DWORD)some);
        if (some) {
            HANDLE first = (HANDLE)msg.lparam;
            word(" msg", msg.message);
            put("\r\n");
            raw_data(first);
            some = PeekMessageA(&msg, window, WM_INPUT, WM_INPUT, PM_NOREMOVE);
            word("  peek", (DWORD)some);
            word(" same", (HANDLE)msg.lparam == first);
        }
        put("\r\n");
    }
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        quiet = msg.message == WM_MOUSEMOVE && !moves;
        if (quiet) {
            DispatchMessageA(&msg);
            continue;
        }
        if (msg.message == WM_INPUT || (msg.message >= WM_MOUSEFIRST && msg.message <= WM_MOUSELAST) || (msg.message >= WM_KEYFIRST && msg.message <= WM_KEYLAST)) {
            word("  get", msg.message);
            word(" self", msg.hwnd == window);
            word(" wparam", msg.wparam);
            if (moves == 2) {
                word(" x", (DWORD)msg.pt.x);
                word(" y", (DWORD)msg.pt.y);
            }
            word(" extra", (DWORD)GetMessageExtraInfo());
            put("\r\n");
            if (previous) {
                UINT size = 77;
                SetLastError(1234u);
                word("    previous", GetRawInputData(previous, 0x10000003u, NULL, &size, 16));
                word(" error", GetLastError());
                put("\r\n");
                previous = NULL;
            }
            if (msg.message == WM_INPUT) {
                raw_data((HANDLE)msg.lparam);
                previous = (HANDLE)msg.lparam;
            }
        }
        DispatchMessageA(&msg);
        if (msg.message == WM_INPUT) {
            UINT size = 77;
            SetLastError(1234u);
            word("    after", GetRawInputData((HANDLE)msg.lparam, 0x10000003u, NULL, &size, 16));
            word(" error", GetLastError());
            put("\r\n");
        }
    }
    quiet = 1;
}

static void key(INPUT *input, WORD vk, WORD scan, DWORD flags) {
    input->type = INPUT_KEYBOARD;
    input->u.ki.vk = vk;
    input->u.ki.scan = scan;
    input->u.ki.flags = flags;
    input->u.ki.time = 0;
    input->u.ki.extra = 0x55;
}

static void mouse(INPUT *input, LONG dx, LONG dy, DWORD flags, DWORD data) {
    input->type = INPUT_MOUSE;
    input->u.mi.dx = dx;
    input->u.mi.dy = dy;
    input->u.mi.mouse_data = data;
    input->u.mi.flags = flags;
    input->u.mi.time = 0;
    input->u.mi.extra = 0x66;
}

static void device(unsigned short usage, DWORD flags, HWND target) {
    RAWDEVICE raw;
    raw.page = 1;
    raw.usage = usage;
    raw.flags = flags;
    raw.target = target;
    line("register", (DWORD)RegisterRawInputDevices(&raw, 1, 12));
}

static int ready(void) {
    if (GetForegroundWindow() == window) {
        return 1;
    }
    put("not.foreground\r\n");
    return 0;
}

/*
 * 窓を前面にする。入力を受けていないプロセスは前面を取れない (CI の Windows のコンソールの窓が前面のまま残る) ので、取れなければ
 * Alt を一度押して離し、入力を送ったプロセスになってからもう一度前面にする。
 */
static void bring(void) {
    static INPUT alt[2];
    SetForegroundWindow(window);
    settle();
    if (GetForegroundWindow() == window) {
        return;
    }
    key(&alt[0], 0x12, 0x38, 0);
    key(&alt[1], 0x12, 0x38, 2);
    SendInput(2, alt, sizeof(INPUT));
    SetForegroundWindow(window);
    settle();
}

static void extra(void) {
    MSG msg;
    settle();
    SetMessageExtraInfo(0x1234);
    PeekMessageA(&msg, window, WM_APP, WM_APP, PM_REMOVE);
    line("extra.nothing", (DWORD)GetMessageExtraInfo());
    PostMessageA(window, WM_APP, 1, 2);
    PeekMessageA(&msg, window, WM_APP, WM_APP, PM_NOREMOVE);
    line("extra.noremove", (DWORD)GetMessageExtraInfo());
    SetMessageExtraInfo(0x1234);
    SendMessageA(window, WM_APP + 1, 0, 0);
    line("extra.sent", (DWORD)GetMessageExtraInfo());
    PeekMessageA(&msg, window, WM_APP, WM_APP, PM_REMOVE);
    line("extra.remove", (DWORD)GetMessageExtraInfo());
    SetMessageExtraInfo(0x1234);
    SetTimer(window, 5, 10, NULL);
    WaitForSingleObject(idle, 50);
    line("extra.timer.got", (DWORD)PeekMessageA(&msg, window, WM_TIMER, WM_TIMER, PM_REMOVE));
    line("extra.timer", (DWORD)GetMessageExtraInfo());
    KillTimer(window, 5);
}

void entry(void) {
    WNDCLASSA wc = {0};
    static INPUT inputs[8];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("rawmsg: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeRawMessage";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeRawMessage", "raw", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    settle();
    bring();
    SetFocus(window);
    SetCursorPos(150, 160);
    settle();
    extra();
    settle();
    if (!ready()) {
        ExitProcess(43);
    }
    device(2, 0, window);
    mouse(&inputs[0], 1, 1, 1, 0);
    SendInput(1, inputs, sizeof(INPUT));
    drain("mouse.move", 1, 1);
    SetCursorPos(170, 180);
    drain("cursor.set", 2, 0);
    SetCursorPos(170, 180);
    drain("cursor.set.same", 2, 0);
    mouse(&inputs[0], 0, 0, 2, 0);
    mouse(&inputs[1], 0, 0, 4, 0);
    SendInput(2, inputs, sizeof(INPUT));
    drain("mouse.left", 0, 0);
    mouse(&inputs[0], 0, 0, 0x800, (DWORD)-120);
    SendInput(1, inputs, sizeof(INPUT));
    drain("mouse.wheel", 0, 0);
    SetCursorPos(600, 600);
    drain("cursor.outside", 2, 0);
    mouse(&inputs[0], 1, 1, 1, 0);
    SendInput(1, inputs, sizeof(INPUT));
    drain("mouse.outside", 1, 0);
    SetCursorPos(150, 160);
    drain("cursor.back", 2, 0);
    if (!ready()) {
        ExitProcess(43);
    }
    key(&inputs[0], 0x71, 0x3C, 0);
    key(&inputs[1], 0x71, 0x3C, 2);
    SendInput(2, inputs, sizeof(INPUT));
    drain("key.unregistered", 0, 0);
    device(6, 0, NULL);
    SendInput(2, inputs, sizeof(INPUT));
    drain("key", 0, 0);
    key(&inputs[0], 0x25, 0, 1);
    key(&inputs[1], 0x25, 0, 3);
    SendInput(2, inputs, sizeof(INPUT));
    drain("key.extended", 0, 0);
    key(&inputs[0], 0x71, 0, 0);
    key(&inputs[1], 0x71, 0, 0);
    key(&inputs[2], 0x71, 0, 2);
    SendInput(3, inputs, sizeof(INPUT));
    drain("key.repeat", 0, 0);
    key(&inputs[0], 0, 0x3042, 4);
    key(&inputs[1], 0, 0x3042, 6);
    SendInput(2, inputs, sizeof(INPUT));
    drain("key.unicode", 0, 0);
    device(2, 0x30, window);
    mouse(&inputs[0], 1, 1, 1, 0);
    mouse(&inputs[1], 0, 0, 8, 0);
    mouse(&inputs[2], 0, 0, 0x10, 0);
    SendInput(3, inputs, sizeof(INPUT));
    drain("mouse.nolegacy", 1, 0);
    device(2, 1, NULL);
    mouse(&inputs[0], 1, 1, 1, 0);
    SendInput(1, inputs, sizeof(INPUT));
    drain("mouse.removed", 1, 0);
    device(2, 0, window);
    mouse(&inputs[0], 1, 1, 1, 0);
    mouse(&inputs[1], 2, 1, 1, 0);
    mouse(&inputs[2], 3, 1, 1, 0);
    SendInput(3, inputs, sizeof(INPUT));
    drain("mouse.three", 1, 0);
    DestroyWindow(window);
    leave_keyboard_last();
    put("rawmsg: end\r\n");
    ExitProcess(42);
}
