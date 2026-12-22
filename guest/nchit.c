/*
 * クライアントの外の当たり: ウィンドウの手続きが WM_NCHITTEST に HTCLIENT 以外を返したときのマウスの入力。
 * 枠の無いウィンドウを HTCAPTION で掴んで動かすゲームや、HTTRANSPARENT で下のウィンドウへ通すゲームがある。
 *
 * 別のスレッドのポップアップ `under` と、その真上にこのスレッドのポップアップ `top` を出し、top の手続きが返す
 * 当たりを変えながら SetCursorPos でマウスを動かし、SendInput で左のボタンを二度押して離し、ホイールを回す。手続きが受け取った
 * メッセージと、取り出したメッセージを書く。クライアントの外のボタンのメッセージは DefWindowProcA へ渡さない
 * (HTCAPTION で動かす輪に入らないように)。WM_SETCURSOR は渡して、その戻り値を書く。
 *
 * under の手続きが受け取ったマウスのメッセージと WM_NCHITTEST の数は、最後に書く (別のスレッドの出力は
 * 順序が決まらないので、その場では書かない)。ハンドルの引数は top・under・0・それ以外かだけを書く。時刻は書かない。
 */
#include "out.h"
#include "input.h"

#define WM_NCMOUSEMOVE 0x00A0u
#define WM_NCLBUTTONDOWN 0x00A1u
#define WM_NCLBUTTONUP 0x00A2u
#define WM_NCLBUTTONDBLCLK 0x00A3u
#define MA_NOACTIVATE 3
#define INFINITE 0xFFFFFFFFu
#define HTERROR 0xFFFFFFFEu
#define HTTRANSPARENT 0xFFFFFFFFu
#define HTNOWHERE 0u
#define HTCLIENT 1u
#define HTCAPTION 2u
#define HTBORDER 18u

static HWND top;
static HWND under;
static HANDLE idle;
/* top の手続きが WM_NCHITTEST に返す当たり。 */
static DWORD hit = HTCLIENT;
/* 真の間だけ、手続きが受け取ったメッセージを書く (ウィンドウを出す・壊すときの活性化の移り方は、別のスレッドの
 * ウィンドウとの間の、このゲストで見ないことなので書かない)。 */
static int logging;

static void put_handle(const char *name, DWORD value) {
    put(name);
    put(value == 0 ? "=0" : value == (DWORD)top ? "=top" : value == (DWORD)under ? "=under" : "=other");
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

/* 環境 (シェル、テキストサービス) が送るメッセージ。実行する機械で変わるので書かない。 */
static int environmental(UINT msg) {
    return msg == WM_GETICON || msg >= 0xC000u;
}

static int pointed(UINT msg) {
    return msg == WM_NCHITTEST || msg == WM_MOUSEWHEEL || msg == WM_NCMOUSEMOVE || msg == WM_NCLBUTTONDOWN || msg == WM_NCLBUTTONUP ||
           msg == WM_NCLBUTTONDBLCLK || (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST);
}

static void message(const char *where, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(where);
    put_handle(" hwnd", (DWORD)hwnd);
    put_value(" msg", msg);
    if (msg == WM_SETCURSOR || msg == WM_MOUSEACTIVATE) {
        put_handle(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
    } else if (msg == WM_SETFOCUS || msg == WM_KILLFOCUS || msg == WM_ACTIVATE || msg == WM_NCACTIVATE) {
        put_value(" wparam", wparam & 0xFFFFu);
        put_handle(" lparam", (DWORD)lparam);
    } else if (pointed(msg)) {
        put_value(" wparam", wparam);
        put_point(" at", lparam);
    } else if (msg == WM_ACTIVATEAPP || msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED) {
        put_value(" wparam", msg == WM_ACTIVATEAPP ? wparam : 0);
    } else {
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
    }
    put("\r\n");
}

static HANDLE under_ready;
static HANDLE under_stop;
static volatile LONG under_hits;
static volatile LONG under_mouse;
static volatile LONG under_activates;

static LRESULT CALLBACK under_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_NCHITTEST) {
        under_hits++;
        return HTCLIENT;
    }
    if (msg == WM_MOUSEACTIVATE) {
        under_activates++;
        return MA_NOACTIVATE;
    }
    if ((msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST) || msg == WM_NCMOUSEMOVE || msg == WM_NCLBUTTONDOWN || msg == WM_NCLBUTTONUP) {
        under_mouse++;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 別のスレッドのウィンドウ: 出して前面にし、止める知らせまで配る。 */
static DWORD WINAPI under_thread(LPVOID parameter) {
    MSG msg;
    (void)parameter;
    under = CreateWindowExA(0, "SakeNcUnder", "under", WS_POPUP, 100, 100, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(under, SW_SHOWNORMAL);
    SetForegroundWindow(under);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SetEvent(under_ready);
    while (WaitForSingleObject(under_stop, 10) != 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
    }
    DestroyWindow(under);
    return 0;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (environmental(msg) || !logging) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    message("proc", hwnd, msg, wparam, lparam);
    if (msg == WM_NCHITTEST) {
        return hwnd == top ? (LRESULT)hit : (LRESULT)HTCLIENT;
    }
        if (msg == WM_NCMOUSEMOVE || msg == WM_NCLBUTTONDOWN || msg == WM_NCLBUTTONUP || msg == WM_NCLBUTTONDBLCLK) {
        return 0;
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_SETCURSOR || msg == WM_MOUSEACTIVATE) {
        put("proc.result");
        put_handle(" hwnd", (DWORD)hwnd);
        put_value(" msg", msg);
        put_value(" value", (DWORD)result);
        put("\r\n");
    }
    return result;
}

/* 入力が届くのを待ってから、列のメッセージを全て取り出して配る。 */
static void pump(const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        /* 他のウィンドウ (環境のもの) と、スレッドへのメッセージは書かない。 */
        if (logging && msg.hwnd == top && !environmental(msg.message)) {
            put("get");
            put_handle(" hwnd", (DWORD)msg.hwnd);
            put_value(" msg", msg.message);
            put_value(" wparam", msg.wparam);
            if (pointed(msg.message)) {
                put_point(" lparam", msg.lparam);
            } else {
                put_value(" lparam", (DWORD)msg.lparam);
            }
            put(" pt=");
            put_hex((DWORD)msg.pt.x);
            put(",");
            put_hex((DWORD)msg.pt.y);
            put("\r\n");
        }
        DispatchMessageA(&msg);
    }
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

/* 当たり `value` で、マウスを (150 + `step`, 160) へ動かし、左のボタンを二度押して離し (二度押しの時間の内)、ホイールを回す。 */
static void scenario(const char *name, DWORD value, DWORD step) {
    static INPUT inputs[4];
    hit = value;
    /* 前の場合の押しと二度押しにならないように、二度押しの時間より長く空ける。 */
    WaitForSingleObject(idle, 700);
    pump(name);
    line("move", (DWORD)SetCursorPos(150 + (int)step, 160));
    pump("after.move");
    mouse(&inputs[0], MOUSEEVENTF_LEFTDOWN, 0);
    line("send.down", SendInput(1, inputs, sizeof(INPUT)));
    pump("after.down");
    /* 捨てた押しでも同期のキーの状態が変わるか。 */
    line("down.lbutton", (DWORD)(GetKeyState(0x01) < 0));
    mouse(&inputs[0], MOUSEEVENTF_LEFTUP, 0);
    line("send.up", SendInput(1, inputs, sizeof(INPUT)));
    pump("after.up");
    line("up.lbutton", (DWORD)(GetKeyState(0x01) < 0));
    mouse(&inputs[0], MOUSEEVENTF_LEFTDOWN, 0);
    mouse(&inputs[1], MOUSEEVENTF_LEFTUP, 0);
    line("send.again", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.again");
    mouse(&inputs[0], MOUSEEVENTF_WHEEL, 120);
    line("send.wheel", SendInput(1, inputs, sizeof(INPUT)));
    pump("after.wheel");
}

void entry(void) {
    WNDCLASSA wc = {0};
    POINT cursor;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("nchit: start\r\n");
    /* Shift の切り替えの状態を変えないように二度 (後のゲスト keyboard が切り替えの状態を読む)。 */
    line("last_input", take_last_input());
    line("last_input.again", take_last_input());

    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeNcHit";
    line("class", RegisterClassA(&wc) != 0);
    wc.proc = under_proc;
    wc.class_name = "SakeNcUnder";
    line("class.under", RegisterClassA(&wc) != 0);
    under_ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    under_stop = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, under_thread, NULL, 0, NULL);
    WaitForSingleObject(under_ready, INFINITE);
    top = CreateWindowExA(0, "SakeNcHit", "top", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    line("windows", under != NULL && top != NULL);
    ShowWindow(top, SW_SHOWNORMAL);
    pump("after.show.top");
    line("foreground", (DWORD)SetForegroundWindow(top));
    pump("after.foreground");
    line("cursor.set", (DWORD)SetCursorPos(150, 160));
    pump("after.cursor");
    logging = 1;

    scenario("caption", HTCAPTION, 1);
    scenario("border", HTBORDER, 2);
    scenario("nowhere", HTNOWHERE, 3);
    scenario("error", HTERROR, 4);
    scenario("client", HTCLIENT, 5);
    scenario("transparent", HTTRANSPARENT, 6);

    logging = 0;
    line("cursor.get", (DWORD)GetCursorPos(&cursor));
    line("cursor.x", (DWORD)cursor.x);
    line("cursor.y", (DWORD)cursor.y);
    /* top はプロセスの終わりで壊れる (活性のまま他のスレッドのウィンドウがあるときの破棄はこのゲストで見ない)。 */
    SetEvent(under_stop);
    WaitForSingleObject(thread, INFINITE);
    line("under.hits", (DWORD)under_hits);
    line("under.mouse", (DWORD)under_mouse);
    line("under.activates", (DWORD)under_activates);
    put("nchit: exit\r\n");
    leave_keyboard_last();
    ExitProcess(42);
}
