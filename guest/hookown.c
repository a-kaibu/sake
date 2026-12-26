/*
 * 自分のスレッドに掛けるウィンドウのフック (SetWindowsHookExA) の引数と返り値、呼ばれる順と渡る値。
 *
 * 隠れたウィンドウだけを使い、前面や入力に依らない。呼ばれた順に一行ずつ書く。
 */
#include "out.h"
#include "user.h"

typedef void *HHOOK;
typedef LRESULT(CALLBACK *HOOKPROC)(int code, WPARAM wparam, LPARAM lparam);

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT HHOOK WINAPI SetWindowsHookExA(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT BOOL WINAPI UnhookWindowsHookEx(HHOOK hook);
IMPORT LRESULT WINAPI CallNextHookEx(HHOOK hook, int code, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);

#define MARK 1234u
#define WH_GETMESSAGE 3
#define WH_CALLWNDPROC 4
#define WH_CBT 5
#define WH_CALLWNDPROCRET 12
#define WM_APP 0x8000u

typedef struct {
    LPARAM lparam;
    WPARAM wparam;
    UINT message;
    HWND hwnd;
} CWPSTRUCT;

typedef struct {
    LRESULT result;
    LPARAM lparam;
    WPARAM wparam;
    UINT message;
    HWND hwnd;
} CWPRETSTRUCT;

typedef struct {
    CREATESTRUCTA *create;
    HWND after;
} CBT_CREATEWNDA;

static HWND window;
static DWORD thread;
static BOOL refusing;
static BOOL swallowing;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void say(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    field("returned", value);
    field("error", error);
    put("\r\n");
}

static const char *who(HWND hwnd) {
    return hwnd == NULL ? "null" : hwnd == window ? "window" : "other";
}

static LRESULT WINAPI procedure(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg >= WM_APP) {
        put("  proc");
        field("message", msg);
        field("wparam", wparam);
        field("lparam", (DWORD)lparam);
        put("\r\n");
        return 0x77;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK before(int code, WPARAM wparam, LPARAM lparam) {
    CWPSTRUCT *cwp = (CWPSTRUCT *)lparam;
    put("  callwndproc");
    field("code", (DWORD)code);
    field("wparam", wparam);
    put(" ");
    put(who(cwp->hwnd));
    field("message", cwp->message);
    put("\r\n");
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK after(int code, WPARAM wparam, LPARAM lparam) {
    CWPRETSTRUCT *cwp = (CWPRETSTRUCT *)lparam;
    put("  callwndprocret");
    field("code", (DWORD)code);
    field("wparam", wparam);
    put(" ");
    put(who(cwp->hwnd));
    field("message", cwp->message);
    field("result", (DWORD)cwp->result);
    put("\r\n");
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK fetched(int code, WPARAM wparam, LPARAM lparam) {
    MSG *msg = (MSG *)lparam;
    if (msg->message >= WM_APP) {
        put("  getmessage");
        field("code", (DWORD)code);
        field("wparam", wparam);
        put(" ");
        put(who(msg->hwnd));
        field("message", msg->message);
        put("\r\n");
        if (swallowing) {
            msg->message = WM_APP + 9;
        }
    }
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK computed(int code, WPARAM wparam, LPARAM lparam) {
    put("  cbt");
    field("code", (DWORD)code);
    put(" ");
    put(who((HWND)wparam));
    if (code == 3) {
        CBT_CREATEWNDA *made = (CBT_CREATEWNDA *)lparam;
        window = (HWND)wparam;
        field("x", (DWORD)made->create->x);
        field("cx", (DWORD)made->create->cx);
        field("style", (DWORD)made->create->style);
        field("after", (DWORD)made->after);
        made->create->x = 33;
    } else {
        field("lparam", (DWORD)lparam);
    }
    put("\r\n");
    if (refusing) {
        return 1;
    }
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK first(int code, WPARAM wparam, LPARAM lparam) {
    put("  first\r\n");
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK second(int code, WPARAM wparam, LPARAM lparam) {
    put("  second\r\n");
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK stops(int code, WPARAM wparam, LPARAM lparam) {
    (void)code;
    (void)wparam;
    (void)lparam;
    put("  stops\r\n");
    return 0;
}

static HHOOK hook(const char *name, int id, HOOKPROC function, HINSTANCE module, DWORD on) {
    HHOOK got;
    SetLastError(MARK);
    got = SetWindowsHookExA(id, function, module, on);
    say(name, got != NULL);
    return got;
}

static void unhook(const char *name, HHOOK got) {
    SetLastError(MARK);
    say(name, UnhookWindowsHookEx(got));
}

static HWND make(void) {
    return CreateWindowExA(0, "SakeHookClass", "", WS_POPUP, 10, 20, 30, 40, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void sent(const char *name) {
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    say("  send", (DWORD)SendMessageA(window, WM_APP + 1, 5, 6));
}

static void pumped(const char *name) {
    MSG msg;
    put(name);
    put(":\r\n");
    PostMessageA(window, WM_APP + 2, 7, 8);
    SetLastError(MARK);
    say("  peek.keep", PeekMessageA(&msg, NULL, WM_APP, 0xBFFF, 0));
    say("  peek.take", PeekMessageA(&msg, NULL, WM_APP, 0xBFFF, PM_REMOVE));
    field("  got", msg.message);
    put("\r\n");
    DispatchMessageA(&msg);
    PostThreadMessageA(thread, WM_APP + 3, 0, 0);
    say("  peek.thread", PeekMessageA(&msg, NULL, WM_APP, 0xBFFF, PM_REMOVE));
}

__declspec(noreturn) void entry(void) {
    WNDCLASSA wc;
    HHOOK a, b, c;
    HWND made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hookown: start\r\n");
    thread = GetCurrentThreadId();
    wc.style = 0;
    wc.proc = procedure;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeHookClass";
    RegisterClassA(&wc);
    window = make();

    put("arguments:\r\n");
    hook("  null.function", WH_GETMESSAGE, NULL, NULL, thread);
    hook("  id.below", -2, fetched, NULL, thread);
    hook("  id.above", 15, fetched, NULL, thread);
    hook("  global.no.module", WH_GETMESSAGE, fetched, NULL, 0);
    hook("  thread.unknown", WH_GETMESSAGE, fetched, NULL, 0x7FFFFFF0u);
    unhook("  unhook.null", NULL);
    unhook("  unhook.junk", (HHOOK)0x12345678u);
    SetLastError(MARK);
    say("  next.outside", (DWORD)CallNextHookEx(NULL, 0, 0, 0));

    a = hook("callwndproc", WH_CALLWNDPROC, before, NULL, thread);
    b = hook("callwndprocret", WH_CALLWNDPROCRET, after, NULL, thread);
    sent("sent");
    unhook("  unhook", a);
    unhook("  unhook.again", a);
    unhook("  unhook", b);

    a = hook("getmessage", WH_GETMESSAGE, fetched, NULL, thread);
    pumped("pumped");
    swallowing = TRUE;
    pumped("replaced");
    swallowing = FALSE;
    unhook("  unhook", a);

    a = hook("chain.first", WH_GETMESSAGE, first, NULL, thread);
    b = hook("chain.second", WH_GETMESSAGE, second, NULL, thread);
    pumped("chain");
    c = hook("chain.stops", WH_GETMESSAGE, stops, NULL, thread);
    pumped("stopped");
    unhook("  unhook", c);
    unhook("  unhook", a);
    pumped("one");
    unhook("  unhook", b);

    made = window;
    a = hook("cbt", WH_CBT, computed, NULL, thread);
    put("create:\r\n");
    SetLastError(MARK);
    window = NULL;
    made = make();
    say("  created", made != NULL && made == window);
    {
        RECT rect;
        GetWindowRect(made, &rect);
        field("  left", (DWORD)rect.left);
        put("\r\n");
    }
    put("destroy:\r\n");
    SetLastError(MARK);
    say("  destroyed", DestroyWindow(made));
    refusing = TRUE;
    put("refused:\r\n");
    window = NULL;
    SetLastError(MARK);
    made = make();
    say("  created", made != NULL);
    refusing = FALSE;
    unhook("  unhook", a);
    ExitProcess(42);
}
