/*
 * 入力の縦断シナリオ (C4): 見えるポップアップを前面にしてフォーカスを与え、SendInput で
 * キー (仮想キー、Shift との組み合わせ、Unicode の文字) とマウス (ボタン、ホイール) を送り、
 * ウィンドウの手続きと取り出したメッセージ、キーの状態 (GetKeyState・GetAsyncKeyState)、
 * TranslateMessage が作る文字を書く。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書く。ハンドルとポインタの引数は値を書かず、
 * このウィンドウか・0 か・それ以外かだけを書く。時刻も書かない。
 */
#include "out.h"
#include "input.h"

static HWND window;
static HANDLE idle;

static HWND other_window;
static DWORD depth;
/* 真なら、手続きは WM_ACTIVATE と WM_IME_SETCONTEXT を DefWindowProcA へ渡さない。 */
static int swallow;

static void put_handle(const char *name, DWORD value) {
    put(name);
    put(value == 0 ? "=0" : value == (DWORD)window ? "=self" : value == (DWORD)other_window ? "=peer" : "=other");
}

/* WINDOWPOS の hwndInsertAfter。前面へ出すとき、デスクトップの最も前の (WS_EX_TOPMOST の)
 * ウィンドウの最後を指すか、それが無ければ HWND_TOP (0) である。CI の Windows には別のプロセスの
 * 最も前のウィンドウがあり (実機: 0x00060128)、sake のデスクトップには無い。どちらもこのアプリの
 * 普通のウィンドウの全ての前なので、0 と別のプロセスのハンドルは "top" と書く。 */
static void put_after(DWORD value) {
    put(" after");
    if (value == 0) {
        put("=top");
    } else if (value == (DWORD)window) {
        put("=self");
    } else if (value == (DWORD)other_window) {
        put("=peer");
    } else if (value == 1) {
        put("=bottom");
    } else if (value == 0xFFFFFFFF) {
        put("=topmost");
    } else if (value == 0xFFFFFFFE) {
        put("=notopmost");
    } else {
        put("=top");
    }
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_point(const char *name, LPARAM lparam) {
    put(name);
    put("=");
    put_hex((DWORD)(short)(lparam & 0xFFFF));
    put(",");
    put_hex((DWORD)(short)((lparam >> 16) & 0xFFFF));
}

static void key_state(void) {
    put_value(" shift", (DWORD)(WORD)GetKeyState(0x10));
    put_value(" a", (DWORD)(WORD)GetKeyState(0x41));
    put_value(" lbutton", (DWORD)(WORD)GetKeyState(0x01));
}

static void put_pos(const WINDOWPOS *pos) {
    put_handle(" hwnd", (DWORD)pos->hwnd);
    put_after((DWORD)pos->insert_after);
    put_value(" x", (DWORD)pos->x);
    put_value(" y", (DWORD)pos->y);
    put_value(" cx", (DWORD)pos->cx);
    put_value(" cy", (DWORD)pos->cy);
    put_value(" flags", pos->flags);
}

/* 環境 (シェル、テキストサービス) が送るメッセージ。実行する機械で変わるので書かない。 */
static int environmental(UINT msg) {
    return msg == WM_GETICON || msg >= 0xC000u;
}

static void message(const char *where, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (environmental(msg)) {
        return;
    }
    put(where);
    put_value(" depth", depth);
    put_value(" msg", msg);
    if (msg >= WM_KEYFIRST && msg <= WM_KEYLAST) {
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        key_state();
    } else if (msg == WM_MOUSEWHEEL) {
        put_value(" wparam", wparam);
        put_point(" screen", lparam);
        key_state();
    } else if (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST) {
        put_value(" wparam", wparam);
        put_point(" at", lparam);
        key_state();
    } else {
        switch (msg) {
        case WM_SETFOCUS:
        case WM_KILLFOCUS:
            put_handle(" wparam", wparam);
            put_value(" lparam", (DWORD)lparam);
            break;
        case WM_ACTIVATE:
        case WM_NCACTIVATE:
            put_value(" wparam", wparam);
            put_handle(" lparam", (DWORD)lparam);
            break;
        case WM_ACTIVATEAPP:
            put_value(" wparam", wparam);
            put(lparam == 0 ? " lparam=0" : (DWORD)lparam == GetCurrentThreadId() ? " lparam=thread" : " lparam=other");
            break;
        case WM_SETCURSOR:
        case WM_MOUSEACTIVATE:
            put_handle(" wparam", wparam);
            put_value(" lparam", (DWORD)lparam);
            break;
        case WM_CONTEXTMENU:
            put_handle(" wparam", wparam);
            put_point(" screen", lparam);
            break;
        case WM_NCHITTEST:
            put_point(" screen", lparam);
            break;
        case WM_WINDOWPOSCHANGING:
        case WM_WINDOWPOSCHANGED:
            put_pos((const WINDOWPOS *)lparam);
            break;
        case WM_ERASEBKGND:
            put(wparam != 0 ? " wparam=dc" : " wparam=0");
            break;
        case WM_SHOWWINDOW:
        case WM_NCPAINT:
        case WM_IME_SETCONTEXT:
        case WM_IME_NOTIFY:
            put_value(" wparam", wparam);
            put_value(" lparam", (DWORD)lparam);
            break;
        default:
            put_value(" wparam", wparam);
            break;
        }
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    message("proc", msg, wparam, lparam);
    if (msg == WM_DESTROY) {
        PostQuitMessage(7);
        return 0;
    }
    if (swallow && (msg == WM_ACTIVATE || msg == WM_IME_SETCONTEXT)) {
        return 0;
    }
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    if (!environmental(msg)) {
        put("proc.result");
        put_value(" depth", depth);
        put_value(" msg", msg);
        put_value(" value", (DWORD)result);
        put("\r\n");
    }
    return result;
}

/* 入力が届くのを `millis` ミリ秒待ってから、列のメッセージを全て取り出して配る。 */
static void pump_after(DWORD millis, const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, millis);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.hwnd != window || environmental(msg.message)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
            continue;
        }
        put("get");
        put_handle(" hwnd", (DWORD)msg.hwnd);
        put(" msg=");
        put_hex(msg.message);
        put(" pt=");
        put_hex((DWORD)msg.pt.x);
        put(",");
        put_hex((DWORD)msg.pt.y);
        put("\r\n");
        line("translate", (DWORD)TranslateMessage(&msg));
        DispatchMessageA(&msg);
    }
}

static void pump(const char *phase) {
    pump_after(200, phase);
}

static volatile LONG peer_state;
static HANDLE peer_go;
static DWORD peer_foreground;

static LRESULT CALLBACK peer_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 別のスレッドのウィンドウ: 前面になってこのスレッドのウィンドウを非活性にする。 */
static DWORD WINAPI peer(LPVOID parameter) {
    MSG msg;
    (void)parameter;
    other_window = CreateWindowExA(0, "SakePeer", "peer", WS_POPUP, 400, 100, 100, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(other_window, SW_SHOW);
    peer_foreground = (DWORD)SetForegroundWindow(other_window);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    peer_state = 1;
    while (WaitForSingleObject(peer_go, 10) != 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
    }
    DestroyWindow(other_window);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    peer_state = 2;
    return 0;
}

/* 別のスレッドが `state` になるまで待つ。このスレッドのメッセージはここでは配らず、続く
 * pump で配る (待ちの間に届く時機で出力が変わらないように)。 */
static void wait_peer(LONG state) {
    while (peer_state != state) {
        WaitForSingleObject(idle, 10);
    }
}

static void key(INPUT *input, WORD vk, WORD scan, DWORD flags) {
    input->type = INPUT_KEYBOARD;
    input->u.ki.vk = vk;
    input->u.ki.scan = scan;
    input->u.ki.flags = flags;
    input->u.ki.time = 0;
    input->u.ki.extra = 0;
}

static void mouse(INPUT *input, DWORD flags, DWORD data) {
    input->type = INPUT_MOUSE;
    input->u.mi.dx = 0;
    input->u.mi.dy = 0;
    input->u.mi.mouse_data = data;
    input->u.mi.flags = flags;
    input->u.mi.time = 0;
    input->u.mi.extra = 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    static INPUT inputs[8];
    POINT cursor;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("input: start\r\n");
    line("sizeof.input", sizeof(INPUT));

    wc.style = CS_DBLCLKS;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeInput";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeInput", "input", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);

    line("show", (DWORD)ShowWindow(window, SW_SHOWNORMAL));
    pump("after.show");
    line("foreground", (DWORD)SetForegroundWindow(window));
    pump("after.foreground");
    put_handle("focus.before", (DWORD)GetFocus());
    put("\r\n");
    put_handle("focus.set", (DWORD)SetFocus(window));
    put("\r\n");
    put_handle("focus.after", (DWORD)GetFocus());
    put("\r\n");
    put_handle("foreground.window", (DWORD)GetForegroundWindow());
    put("\r\n");
    pump("after.focus");

    line("cursor.set", (DWORD)SetCursorPos(150, 160));
    line("cursor.get", (DWORD)GetCursorPos(&cursor));
    line("cursor.x", (DWORD)cursor.x);
    line("cursor.y", (DWORD)cursor.y);
    pump("after.cursor");

    key(&inputs[0], 0x41, 0x1E, 0);
    key(&inputs[1], 0x41, 0x1E, KEYEVENTF_KEYUP);
    line("send.a", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.a");

    key(&inputs[0], 0x10, 0x2A, 0);
    key(&inputs[1], 0x41, 0x1E, 0);
    key(&inputs[2], 0x41, 0x1E, 0);
    key(&inputs[3], 0x41, 0x1E, KEYEVENTF_KEYUP);
    line("send.shift_a", SendInput(4, inputs, sizeof(INPUT)));
    pump("after.shift_a");
    line("async.shift", (DWORD)(WORD)GetAsyncKeyState(0x10));
    key(&inputs[0], 0x10, 0x2A, KEYEVENTF_KEYUP);
    line("send.shift_up", SendInput(1, inputs, sizeof(INPUT)));
    pump("after.shift_up");
    line("async.shift", (DWORD)(WORD)GetAsyncKeyState(0x10));

    key(&inputs[0], 0x2E, 0x53, KEYEVENTF_EXTENDEDKEY);
    key(&inputs[1], 0x2E, 0x53, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
    line("send.delete", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.delete");

    mouse(&inputs[0], MOUSEEVENTF_LEFTDOWN, 0);
    mouse(&inputs[1], MOUSEEVENTF_LEFTUP, 0);
    mouse(&inputs[2], MOUSEEVENTF_LEFTDOWN, 0);
    mouse(&inputs[3], MOUSEEVENTF_LEFTUP, 0);
    line("send.left", SendInput(4, inputs, sizeof(INPUT)));
    WaitForSingleObject(idle, 200);
    line("peek.keep", (DWORD)PeekMessageA(&msg, window, 0, 0, PM_NOREMOVE));
    line("peek.keep.msg", msg.message);
    pump("after.left");
    mouse(&inputs[0], MOUSEEVENTF_RIGHTDOWN, 0);
    mouse(&inputs[1], MOUSEEVENTF_RIGHTUP, 0);
    line("send.right", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.right");
    mouse(&inputs[0], MOUSEEVENTF_WHEEL, (DWORD)-120);
    line("send.wheel", SendInput(1, inputs, sizeof(INPUT)));
    pump("after.wheel");

    /* 最後の入力をキーボードにして終わる (後に動く測定の答えを変えない)。 */
    key(&inputs[0], 0, 'x', KEYEVENTF_UNICODE);
    key(&inputs[1], 0, 'x', KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    line("send.unicode", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.unicode");

    wc.style = 0;
    wc.proc = peer_proc;
    wc.class_name = "SakePeer";
    line("peer.class", RegisterClassA(&wc) != 0);
    peer_go = CreateEventA(NULL, TRUE, FALSE, NULL);
    {
        DWORD id;
        HANDLE thread = CreateThread(NULL, 0, peer, NULL, 0, &id);
        wait_peer(1);
        line("peer.foreground", peer_foreground);
        pump("after.peer");
        put_handle("peer.focus", (DWORD)GetFocus());
        put("\r\n");
        put_handle("peer.foreground.window", (DWORD)GetForegroundWindow());
        put("\r\n");
        swallow = 1;
        line("back.foreground", (DWORD)SetForegroundWindow(window));
        swallow = 0;
        /* 別のスレッドから前面を取り戻した後の WM_MOUSEMOVE はシステムが後から作り、混んだ機械では 200 ミリ秒に
         * 間に合わないことがある。 */
        pump_after(2000, "after.back");
        put_handle("back.focus", (DWORD)GetFocus());
        put("\r\n");
        SetEvent(peer_go);
        wait_peer(2);
        pump("after.peer.exit");
        WaitForSingleObject(thread, 1000);
        CloseHandle(thread);
    }
    line("show.again", (DWORD)ShowWindow(window, SW_SHOW));
    pump("after.show.again");
    line("peer.unregister", (DWORD)UnregisterClassA("SakePeer", wc.instance));

    line("send.bad_size", SendInput(1, inputs, sizeof(INPUT) - 1));
    line("send.bad_size.error", GetLastError());
    line("send.none", SendInput(0, inputs, sizeof(INPUT)));
    line("send.none.error", GetLastError());

    line("destroy", (DWORD)DestroyWindow(window));
    while (GetMessageA(&msg, NULL, 0, 0)) {
        DispatchMessageA(&msg);
    }
    line("quit", msg.wparam);
    line("unregister", (DWORD)UnregisterClassA("SakeInput", wc.instance));
    put("input: done\r\n");
    ExitProcess(42);
}
