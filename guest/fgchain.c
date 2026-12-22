/*
 * 他のプロセスの見えるウィンドウが前面のときに、見えるポップアップを作る縦断シナリオ (user32 の CreateWindowExA の
 * WS_VISIBLE と前面・活性化、shell32 の ShellExecuteExA の runas、kernel32 の CreateProcessA)。体験版 c02c の Inno Setup の
 * 鎖と同じ形: 子 trial.tmp (A) が見えるポップアップを前面に出したまま、自分の起動役 trial.exe (B) を runas で起こし直して
 * MsgWaitForMultipleObjects で待つ。B は親の無い STATIC を作って次の trial.tmp (C) を CreateProcessA で起こして待つ。C は
 * A と同じクラスと様式 (guest/createvis.c と同じ 0x94CA0000、位置 (512, 384)、大きさ 0) の見えるポップアップを作る。
 * CI の実機では UAC の確認は出ずに管理者で起こる。
 *
 * A は自分の見えるポップアップを作って取り出し終えてから書き始め、runas の答えと、待つ間に自分のウィンドウが受けた
 * メッセージ (書き方は guest/createvis.c と同じ。他のプロセスのウィンドウとスレッドを指す引数は 0・自分・他の印だけ) と、
 * 待ちの答えと B の終了コード (C が 7 で終われば 5) を書く。C は作る間と後に取り出すメッセージと、前面・活性・焦点か
 * (state) と、壊す間と後のメッセージを実行ファイルの隣の fgchain.child.txt に書き、終了コード 7 で終わる。A は最後にそれを写して消す。
 *
 * 他のスレッドから送られた WM_GETTEXT・WM_GETTEXTLENGTH・WM_GETICON (タスクバーなどの外の道具が題やアイコンを読みに来る。UAC の確認を待つ間は
 * 続けて来る。来る数と時と、そのときの
 * 最後のエラーが実行ごとに違う) は書かず、最後のエラーを戻して答える。取り出したメッセージは自分のウィンドウ宛てのものだけ
 * 書く (IME のウィンドウなど他のウィンドウ宛ての 0x60・WM_TIMER は来る数が実行ごとに違う。書かないものを渡した後は、
 * 最後のエラーを戻す)。WM_IME_NOTIFY は、利用者の IME の設定で来るかどうかが違う (CI の実機では来ない) ので書かず、最後のエラーを
 * 戻して答える。
 */
#include "out.h"
#include "user.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

typedef struct {
    DWORD size;
    DWORD mask;
    HANDLE hwnd;
    const char *verb;
    const char *file;
    const char *parameters;
    const char *directory;
    int show;
    HANDLE instance;
    void *id_list;
    const char *class_name;
    void *class_key;
    DWORD hot_key;
    HANDLE icon;
    HANDLE process;
} EXECUTEINFO;

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI ShellExecuteExA(EXECUTEINFO *info);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT DWORD WINAPI MsgWaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD ms, DWORD mask);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);

#define WS_TRIAL 0x94CA0000u
#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define TRIAL_MASK 0x800540u
#define INFINITE_WAIT 0xFFFFFFFFu
#define QS_ALLINPUT 0x04FFu
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define CREATE_ALWAYS 2u
#define OPEN_EXISTING 3u
#define WM_ACTIVATE 0x0006u
#define WM_SETFOCUS 0x0007u
#define WM_KILLFOCUS 0x0008u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_GETTEXT_MESSAGE 0x000Du
#define WM_GETTEXTLENGTH_MESSAGE 0x000Eu

IMPORT BOOL WINAPI InSendMessage(void);
#define WM_NCCREATE 0x0081u
#define WM_IME_NOTIFY 0x0282u

static const char *who = "a";
static char exe[260];
static char report[280];
static char command[400];

static int depth;
static HICON class_icon;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT || msg == WM_IME_NOTIFY) {
        entered = GetLastError();
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        SetLastError(entered);
        return result;
    }
    if ((msg == WM_GETTEXT_MESSAGE || msg == WM_GETTEXTLENGTH_MESSAGE || msg == 0x007Fu) && InSendMessage()) {
        entered = GetLastError();
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        SetLastError(entered);
        return result;
    }
    entered = GetLastError();
    indent();
    put(who);
    put(" proc");
    put_value(" msg", msg);
    put_value(" error", entered);
    if (msg == WM_SETFOCUS || msg == WM_KILLFOCUS) {
        /* 前と次の焦点のウィンドウ (他のプロセスのものもある): 0、自分、他。 */
        put_value(" wparam_kind", wparam == 0 ? 0u : ((HWND)wparam == hwnd ? 1u : 2u));
    } else if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
        put_value(" wparam", wparam);
    }
    if (msg == WM_SETCURSOR) {
        put_value(" wparam_same", (HWND)wparam == hwnd);
    }
    switch (msg) {
    case WM_NCCALCSIZE:
        before = *(RECT *)lparam;
        put_rect(" before", &before);
        break;
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_hex((DWORD)pos->y);
        put(",");
        put_hex((DWORD)pos->cx);
        put(",");
        put_hex((DWORD)pos->cy);
        put_value(" flags", pos->flags);
        put_value(" after", pos->after == NULL ? 0u : (pos->after == hwnd ? 1u : 2u));
        break;
    }
    case WM_ACTIVATEAPP:
        /* lParam は他のスレッドの ID (実行ごとに違う)。 */
        break;
    case 0x0086u:
    case WM_ACTIVATE:
        /* WM_NCACTIVATE と WM_ACTIVATE の lParam は他のウィンドウ (他のプロセスのものもある): 0、自分、他。 */
        put_value(" lparam_kind", lparam == 0 ? 0u : ((HWND)lparam == hwnd ? 1u : 2u));
        break;
    case WM_NCCREATE:
    case WM_CREATE:
    case WM_ERASEBKGND:
    case WM_PAINT:
    case 0x0094u:
    case 0x0095u:
        break;
    default:
        if (msg != WM_NCCALCSIZE) {
            put_value(" lparam", (DWORD)lparam);
        }
        break;
    }
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    indent();
    put(who);
    put(" ret");
    put_value(" msg", msg);
    if (msg == 0x007Fu) {
        put_value(" result_zero", result == 0);
        put_value(" result_class", (HICON)result == class_icon);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

static void drain(HWND window) {
    MSG msg;
    DWORD entered;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.hwnd == window) {
            put(who);
            put_value(" peek", msg.message);
            put_value(" same", msg.hwnd == window);
            put("\r\n");
        }
        entered = GetLastError();
        depth++;
        DispatchMessageA(&msg);
        depth--;
        if (msg.hwnd != window) {
            SetLastError(entered);
        }
    }
}

static void state(HWND window) {
    RECT got;
    put(who);
    put_value(" state visible", (DWORD)IsWindowVisible(window));
    put_value(" foreground", GetForegroundWindow() == window);
    put_value(" focus", GetFocus() == window);
    put("\r\n");
    SetLastError(MARK);
    GetWindowRect(window, &got);
    put(who);
    put_rect(" rects window", &got);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" error", GetLastError());
    put("\r\n");
}

static HWND create(HINSTANCE module, DWORD style) {
    HWND window;
    put(who);
    put(" create.call\r\n");
    SetLastError(MARK);
    depth++;
    window = CreateWindowExA(0, "SakeFgChain", "SakeFgChain", style, 512, 384, 0, 0, NULL, NULL, module, NULL);
    depth--;
    put(who);
    put_value(" window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    return window;
}


/* 実行ファイルのパスと、その隣の fgchain.child.txt のパス。 */
static void paths(void) {
    DWORD n = GetModuleFileNameA(NULL, exe, sizeof exe);
    DWORD dir = 0;
    DWORD i;
    const char *name = "fgchain.child.txt";
    for (i = 0; i < n; i++) {
        report[i] = exe[i];
        if (exe[i] == '\\') {
            dir = i + 1;
        }
    }
    for (i = 0; name[i] != 0; i++) {
        report[dir + i] = name[i];
    }
    report[dir + i] = 0;
}

static BOOL has(const char *line, const char *word) {
    DWORD i;
    DWORD j;
    for (i = 0; line[i] != 0; i++) {
        for (j = 0; word[j] != 0 && line[i + j] == word[j]; j++) {
        }
        if (word[j] == 0) {
            return TRUE;
        }
    }
    return FALSE;
}

static void register_class(HINSTANCE module) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFgChain";
    RegisterClassA(&wc);
}

/* C: 見えるポップアップを作り、書いて壊す。 */
static void leaf(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND window;
    BOOL destroyed;
    DWORD error;
    who = "c";
    out = CreateFileA(report, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    register_class(module);
    window = create(module, WS_TRIAL);
    state(window);
    drain(window);
    state(window);
    put(who);
    put(" destroy.call\r\n");
    SetLastError(MARK);
    destroyed = DestroyWindow(window);
    error = GetLastError();
    put(who);
    put_value(" destroyed", (DWORD)destroyed);
    put_value(" error", error);
    put("\r\n");
    drain(window);
    CloseHandle(out);
    out = NULL;
    ExitProcess(7);
}

/* B: 親の無い STATIC を作り、C を起こして待つ。 */
static void middle(void) {
    static const char leaf_argument[] = " /leaf";
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD code = FILL;
    DWORD at = 0;
    DWORD i;
    CreateWindowExA(0, "STATIC", "fgchain", 0, 0, 0, 0, 0, NULL, NULL, GetModuleHandleA(NULL), NULL);
    command[at++] = '"';
    for (i = 0; exe[i] != 0; i++) {
        command[at++] = exe[i];
    }
    command[at++] = '"';
    for (i = 0; leaf_argument[i] != 0; i++) {
        command[at++] = leaf_argument[i];
    }
    command[at] = 0;
    startup.cb = sizeof startup;
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info)) {
        ExitProcess(1);
    }
    WaitForSingleObject(info.process, INFINITE_WAIT);
    GetExitCodeProcess(info.process, &code);
    ExitProcess(code == 7 ? 5u : 2u);
}

static void copy_report(void) {
    static char buffer[16384];
    DWORD got = 0;
    HANDLE file = CreateFileA(report, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    if (file == (HANDLE)0xFFFFFFFFu) {
        put("report missing\r\n");
        return;
    }
    ReadFile(file, buffer, sizeof buffer - 1, &got, NULL);
    CloseHandle(file);
    buffer[got] = 0;
    put(buffer);
    DeleteFileA(report);
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    const char *line_text = GetCommandLineA();
    EXECUTEINFO info;
    unsigned char *bytes = (unsigned char *)&info;
    HWND window;
    BOOL got;
    DWORD error;
    DWORD waited;
    DWORD code = FILL;
    DWORD i;
    paths();
    if (has(line_text, " /leaf")) {
        leaf();
    }
    if (has(line_text, " /mid")) {
        middle();
    }
    register_class(module);
    /* 自分のポップアップを作って取り出し終えるまでは書かない (guest/createvis.golden で測った列)。 */
    out = NULL;
    window = CreateWindowExA(0, "SakeFgChain", "SakeFgChain", WS_TRIAL, 512, 384, 0, 0, NULL, NULL, module, NULL);
    {
        MSG msg;
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fgchain: start\r\n");
    state(window);
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    info.size = sizeof info;
    info.mask = TRIAL_MASK;
    info.verb = "runas";
    info.file = exe;
    info.parameters = "/mid";
    info.show = 1;
    SetLastError(MARK);
    got = ShellExecuteExA(&info);
    error = GetLastError();
    put_value("runas returned", (DWORD)got);
    put_value(" error", error);
    put_value(" process.nonzero", info.process != NULL);
    put("\r\n");
    if (!got || info.process == NULL) {
        ExitProcess(42);
    }
    for (;;) {
        MSG msg;
        waited = MsgWaitForMultipleObjects(1, &info.process, FALSE, INFINITE_WAIT, QS_ALLINPUT);
        if (waited == 0) {
            break;
        }
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            if (msg.message < 0xC000u && msg.hwnd == window) {
                put(who);
                put_value(" peek", msg.message);
                put_value(" same", msg.hwnd == window);
                put("\r\n");
            }
            depth++;
            DispatchMessageA(&msg);
            depth--;
        }
    }
    GetExitCodeProcess(info.process, &code);
    put_value("waited", waited);
    put_value(" middle.code", code);
    put("\r\n");
    CloseHandle(info.process);
    state(window);
    copy_report();
    out = NULL;
    DestroyWindow(window);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fgchain: end\r\n");
    ExitProcess(42);
}
