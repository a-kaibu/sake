/*
 * GetRawInputBuffer。前面のポップアップにマウスとキーボードを登録し、SendInput の入力を溜めてから、大きさの問い合わせ・読み出し・
 * 足りない大きさの答えと、書かれた語と、その後に残るメッセージを書く。32 ビットのプログラムは WOW64 で動く。x64 は入力の
 * 無いときの答えだけを確かめる (RegisterRawInputDevices の無い幅の確認)。前面でなければ入力を送らずに終わる。
 */
#include "out.h"
#ifndef __x86_64__
#include "input.h"

typedef struct { unsigned short page, usage; DWORD flags; HWND target; } RAWDEVICE;

IMPORT BOOL WINAPI RegisterRawInputDevices(const RAWDEVICE *devices, UINT count, UINT size);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
#else
#include "user.h"
#endif

IMPORT UINT WINAPI GetRawInputBuffer(void *data, UINT *size, UINT header);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define HEADER ((UINT)(8 + 2 * sizeof(void *)))

static __attribute__((aligned(16))) DWORD room[128];

static void word(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 入れ物の大きさ `given` (NULL の入れ物なら `into` が 0) で呼んで、答えと書かれた語を書く。 */
static void ask(const char *name, int into, UINT given, UINT header) {
    UINT size = given, got, i, last = 0;
    for (i = 0; i < 128; i++) {
        room[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    got = GetRawInputBuffer(into ? room : NULL, &size, header);
    put("  ");
    put(name);
    word(" returned", got);
    word(" size", size);
    word(" error", GetLastError());
    put("\r\n");
    for (i = 0; i < 128; i++) {
        if (room[i] != 0xCCCCCCCCu) {
            last = i + 1;
        }
    }
    if (last) {
        put("   ");
        for (i = 0; i < last; i++) {
            put(" ");
            put_hex(room[i]);
        }
        put("\r\n");
    }
}

static void empty(void) {
    ask("size", 0, 77, HEADER);
    ask("read", 1, 512, HEADER);
    ask("zero_room", 1, 0, HEADER);
    ask("header", 0, 77, HEADER + 1);
    SetLastError(MARK);
    put("  no_size returned=");
    put_hex(GetRawInputBuffer(NULL, NULL, HEADER));
    line(" error", GetLastError());
}

#ifndef __x86_64__
static HWND window;
static HANDLE idle;

static void key(INPUT *input, WORD vk, WORD scan, DWORD flags) {
    input->type = INPUT_KEYBOARD;
    input->u.ki.vk = vk;
    input->u.ki.scan = scan;
    input->u.ki.flags = flags;
    input->u.ki.time = 0;
    input->u.ki.extra = 0x55;
}

static void mouse(INPUT *input, LONG dx, LONG dy, DWORD flags) {
    input->type = INPUT_MOUSE;
    input->u.mi.dx = dx;
    input->u.mi.dy = dy;
    input->u.mi.mouse_data = 0;
    input->u.mi.flags = flags;
    input->u.mi.time = 0;
    input->u.mi.extra = 0x66;
}

static void settle(void) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

/* 残ったメッセージの番号。移動の合図 (WM_MOUSEMOVE) はポインタの揺れで増えるので書かない。 */
static void left(void) {
    MSG msg;
    put("  left");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message == 0x00FFu || (msg.message >= WM_KEYFIRST && msg.message <= WM_KEYLAST)) {
            put(" ");
            put_hex(msg.message);
        }
        DispatchMessageA(&msg);
    }
    put("\r\n");
}

static void status(void) {
    WaitForSingleObject(idle, 200);
    word("  status", GetQueueStatus(0x0400u));
    word(" again", GetQueueStatus(0x0400u));
    put("\r\n");
}

static void queued(void) {
    static INPUT inputs[4];
    WNDCLASSA wc = {0};
    RAWDEVICE raw[2];
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeRawBuffer";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeRawBuffer", "raw", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    settle();
    SetForegroundWindow(window);
    settle();
    if (GetForegroundWindow() != window) {
        static INPUT alt[2];
        key(&alt[0], 0x12, 0x38, 0);
        key(&alt[1], 0x12, 0x38, 2);
        SendInput(2, alt, sizeof(INPUT));
        SetForegroundWindow(window);
        settle();
    }
    SetFocus(window);
    SetCursorPos(150, 160);
    settle();
    if (GetForegroundWindow() != window) {
        put("not.foreground\r\n");
        ExitProcess(43);
    }
    raw[0].page = 1;
    raw[0].usage = 2;
    raw[0].flags = 0;
    raw[0].target = window;
    raw[1] = raw[0];
    raw[1].usage = 6;
    line("register", (DWORD)RegisterRawInputDevices(raw, 2, 12));
    settle();

    put("[one]\r\n");
    mouse(&inputs[0], 1, 1, 1);
    SendInput(1, inputs, sizeof(INPUT));
    status();
    ask("size", 0, 77, HEADER);
    ask("size_again", 0, 0, HEADER);
    ask("header", 1, 512, HEADER + 1);
    ask("read", 1, 512, HEADER);
    word("  status", GetQueueStatus(0x0400u));
    put("\r\n");
    ask("read_again", 1, 512, HEADER);
    left();

    put("[three]\r\n");
    mouse(&inputs[0], 2, 3, 1);
    key(&inputs[1], 0x71, 0x3C, 0);
    key(&inputs[2], 0x71, 0x3C, 2);
    SendInput(3, inputs, sizeof(INPUT));
    status();
    ask("size", 0, 77, HEADER);
    ask("read", 1, 512, HEADER);
    left();

    put("[short]\r\n");
    mouse(&inputs[0], 4, 5, 1);
    key(&inputs[1], 0x71, 0x3C, 0);
    key(&inputs[2], 0x71, 0x3C, 2);
    SendInput(3, inputs, sizeof(INPUT));
    status();
    ask("eight", 1, 8, HEADER);
    ask("forty_eight", 1, 48, HEADER);
    ask("forty_eight_again", 1, 48, HEADER);
    ask("forty_eight_more", 1, 48, HEADER);
    left();
}
#endif

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* ウィンドウを作る前の準備 (他の user32 の関数より先に画面の大きさを聞く)。 */
    GetSystemMetrics(0);
    put("[empty]\r\n");
    empty();
#ifndef __x86_64__
    queued();
#endif
    ExitProcess(42);
}
