/*
 * AttachThreadInput: 戻り値と最後のエラー、つないだ二つのスレッドのフォーカス・活性・キーの状態・キャプチャの共有。
 * 主のスレッドのウィンドウ a と、別のスレッドのウィンドウ b で測る。
 */
#include "winlog.h"
#include "win.h"

typedef short SHORT;
typedef unsigned char BYTE;

IMPORT BOOL WINAPI AttachThreadInput(DWORD from, DWORD to, BOOL attach);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetCapture(void);
IMPORT HWND WINAPI SetCapture(HWND hwnd);
IMPORT BOOL WINAPI ReleaseCapture(void);
IMPORT SHORT WINAPI GetKeyState(int key);
IMPORT BOOL WINAPI GetKeyboardState(BYTE *state);
IMPORT BOOL WINAPI SetKeyboardState(BYTE *state);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WM_APP 0x8000u
#define POPUP 0x80000000u
#define SHIFT 0x10

static HWND a, b;
static HINSTANCE module;
static HANDLE ready, quit;
static int logging;

static const char *named(HWND hwnd) {
    return hwnd == NULL ? "0" : hwnd == a ? "a" : hwnd == b ? "b" : "other";
}

static void put_who(const char *name, HWND hwnd) {
    put(name);
    put("=");
    put(named(hwnd));
}

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (logging && (message == 0x0006u || message == 0x0007u || message == 0x0008u || message == 0x0086u || message == 0x001Cu || message == 0x0215u)) {
        put("  ");
        put(named(hwnd));
        put_value(" msg", message);
        if (message == 0x0007u || message == 0x0008u || message == 0x0215u) {
            put_who(" other", (HWND)(message == 0x0215u ? (WPARAM)lparam : wparam));
        } else {
            put_value(" wparam", (DWORD)wparam);
        }
        put("\r\n");
    }
    if (message == WM_APP) {
        BYTE keys[256];
        int i;
        switch (wparam) {
        case 1:
            return (LRESULT)GetFocus();
        case 2:
            return (LRESULT)GetActiveWindow();
        case 3:
            return (LRESULT)SetFocus((HWND)lparam);
        case 4:
            return (LRESULT)(DWORD)(GetKeyState(SHIFT) & 0x8001);
        case 5:
            GetKeyboardState(keys);
            for (i = 0; i < 256; i++) {
                keys[i] = 0;
            }
            keys[SHIFT] = (BYTE)lparam;
            return (LRESULT)SetKeyboardState(keys);
        case 6:
            return (LRESULT)GetCapture();
        case 7:
            return (LRESULT)SetCapture((HWND)lparam);
        default:
            return 0;
        }
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static DWORD WINAPI windowed(void *unused) {
    MSG msg;
    (void)unused;
    b = CreateWindowExA(0, "SakeAttach", "b", POPUP, 300, 100, 100, 100, NULL, NULL, module, NULL);
    ShowWindow(b, 1);
    SetEvent(ready);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    return 0;
}

static DWORD WINAPI silent(void *unused) {
    (void)unused;
    SetEvent(ready);
    WaitForSingleObject(quit, 60000);
    return 0;
}

static LRESULT ask(DWORD command, LPARAM argument) {
    return SendMessageA(b, WM_APP, command, argument);
}

static void attach(const char *name, DWORD from, DWORD to, BOOL on) {
    BOOL done;
    DWORD error;
    SetLastError(MARK);
    done = AttachThreadInput(from, to, on);
    error = GetLastError();
    put(name);
    put_value(" result", (DWORD)done);
    put_value(" error", error);
    put("\r\n");
}

static void state(const char *name) {
    HWND mine = GetFocus(), active = GetActiveWindow(), held = GetCapture();
    HWND theirs = (HWND)ask(1, 0), their_active = (HWND)ask(2, 0), their_held = (HWND)ask(6, 0);
    put(name);
    put_who(" focus", mine);
    put_who(" active", active);
    put_who(" capture", held);
    put_who(" b-focus", theirs);
    put_who(" b-active", their_active);
    put_who(" b-capture", their_held);
    put("\r\n");
}

static void keys(const char *name) {
    put(name);
    put_value(" shift", (DWORD)(GetKeyState(SHIFT) & 0x8001));
    put_value(" b-shift", (DWORD)ask(4, 0));
    put("\r\n");
}

static void press(BYTE value) {
    BYTE held[256];
    int i;
    for (i = 0; i < 256; i++) {
        held[i] = 0;
    }
    held[SHIFT] = value;
    SetKeyboardState(held);
}

void entry(void) {
    WNDCLASSA wc = {0};
    DWORD me, other, quiet;
    HWND previous;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    module = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = module;
    wc.class_name = "SakeAttach";
    RegisterClassA(&wc);
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    quit = CreateEventA(NULL, TRUE, FALSE, NULL);
    me = GetCurrentThreadId();

    a = CreateWindowExA(0, "SakeAttach", "a", POPUP, 100, 100, 100, 100, NULL, NULL, module, NULL);
    ShowWindow(a, 1);
    attach("self", me, me, TRUE);
    attach("to-none", me, 0, TRUE);
    attach("from-none", 0, me, TRUE);
    attach("to-unknown", me, 0x7FFFFFF0u, TRUE);
    CreateThread(NULL, 0, (THREAD_START)silent, NULL, 0, &quiet);
    WaitForSingleObject(ready, 60000);
    attach("to-no-queue", me, quiet, TRUE);
    attach("from-no-queue", quiet, me, TRUE);

    CreateThread(NULL, 0, (THREAD_START)windowed, NULL, 0, &other);
    WaitForSingleObject(ready, 60000);
    SetFocus(a);
    ask(3, (LPARAM)b);
    attach("detach-never", other, me, FALSE);
    state("apart");
    press(0x80);
    keys("apart-pressed");
    press(0);

    logging = 1;
    attach("attach", other, me, TRUE);
    logging = 0;
    state("attached");
    press(0x80);
    keys("attached-pressed");
    press(0);
    ask(5, 0x80);
    keys("attached-pressed-b");
    ask(5, 0);

    logging = 1;
    put("focus-b\r\n");
    previous = SetFocus(b);
    put_who("focus-b previous", previous);
    put("\r\n");
    logging = 0;
    state("focused-b");
    logging = 1;
    put("b-focuses-a\r\n");
    previous = (HWND)ask(3, (LPARAM)a);
    put_who("b-focuses-a previous", previous);
    put("\r\n");
    logging = 0;
    state("focused-a");

    SetCapture(a);
    state("captured");
    logging = 1;
    put("b-captures\r\n");
    previous = (HWND)ask(7, (LPARAM)b);
    put_who("b-captures previous", previous);
    put("\r\n");
    logging = 0;
    state("captured-b");
    ReleaseCapture();
    state("released");

    attach("again", other, me, TRUE);
    attach("reverse", me, other, TRUE);
    attach("detach", other, me, FALSE);
    state("after-one-detach");
    attach("detach-again", other, me, FALSE);
    state("after-two-detach");
    attach("detach-reverse", me, other, FALSE);
    state("after-reverse-detach");
    press(0x80);
    keys("detached-pressed");
    press(0);

    /* つないだときにどちらの状態が残るか: 向きと、後から変えた方を替えて測る。 */
    {
        int from_other, b_last, i;
        for (i = 0; i < 4; i++) {
            from_other = i & 1;
            b_last = i >> 1;
            if (b_last) {
                SetFocus(a);
                ask(3, (LPARAM)b);
                press(0x80);
                ask(5, 0);
            } else {
                ask(3, (LPARAM)b);
                SetFocus(a);
                ask(5, 0x80);
                press(0);
            }
            put_value("case from-other", (DWORD)from_other);
            put_value(" b-last", (DWORD)b_last);
            put("\r\n");
            state("before");
            keys("before-keys");
            if (from_other) {
                AttachThreadInput(other, me, TRUE);
            } else {
                AttachThreadInput(me, other, TRUE);
            }
            state("joined");
            keys("joined-keys");
            if (from_other) {
                AttachThreadInput(other, me, FALSE);
            } else {
                AttachThreadInput(me, other, FALSE);
            }
            state("parted");
            keys("parted-keys");
            press(0);
            ask(5, 0);
        }
    }

    SetEvent(quit);
    put("end\r\n");
    ExitProcess(42);
}
