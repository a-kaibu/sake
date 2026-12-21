/*
 * MCI の mpegvideo で動画を子のウィンドウに映す縦の測定 (winmm の mciSendCommandA)。体験版 7766 (Liar-soft) が
 * ロゴの動画を映す順: 隠れた子のウィンドウを作り、MCI_OPEN (MCI_OPEN_TYPE | MCI_OPEN_ELEMENT、型 "mpegvideo")、
 * MCI_WINDOW (0x150000: 窓・状態・伸縮、状態 SW_HIDE)、MCI_PUT (0x50000: 行き先の長方形)、MCI_PLAY
 * (MCI_NOTIFY | MCI_FROM)、映す子の子のウィンドウへ GetWindow(GW_CHILD) と InvalidateRect、MM_MCINOTIFY、MCI_STOP、
 * MCI_CLOSE。動画は資源の MPEG-1 (160x120、45 枚、MP2 の音) を mciclip.mpg に書き出して使う。
 *
 * 各呼び出しの答えと最後のエラー、呼び出しの間に二つのウィンドウへ届いたメッセージ、映すウィンドウのクラス・様式・
 * 長方形・スレッドを書く。実行のたびに変わる値 (番地、ハンドル、時刻) は書かず、ハンドルはどのウィンドウかを書く。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI mciSendCommandA(DWORD id, UINT msg, DWORD flags, DWORD param);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HANDLE WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HINSTANCE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HANDLE info);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);

#define MARK 1234u
#define CLIP "mciclip.mpg"
#define MM_MCINOTIFY 0x03B9u

typedef struct {
    DWORD callback;
    DWORD device;
    LPCSTR type;
    LPCSTR element;
    LPCSTR alias;
} OPEN;

static HWND top;
static HWND child;
static HWND screen;
static DWORD device;
static int notified;
static int logging;

static const char *who(HWND hwnd) {
    return hwnd == top ? "top" : (hwnd == child ? "child" : "new");
}

/* ほかのプロセスや合成器の都合で届くことも届かないこともあるメッセージ (WM_GETTEXT・WM_GETTEXTLENGTH・WM_GETOBJECT・
 * WM_GETICON・WM_SYNCPAINT・0x164)。 */
static int foreign(UINT msg) {
    return msg == 0x000Du || msg == 0x000Eu || msg == 0x003Du || msg == 0x007Fu || msg == 0x0088u || msg == 0x0164u;
}

/* 引数のハンドルがどのウィンドウか。 */
static void put_who(DWORD value) {
    char text[64];
    HWND hwnd = (HWND)value;
    DWORD process = 0;
    if (value < 2) {
        put_hex(value);
        return;
    }
    if (hwnd == top || hwnd == child || hwnd == screen) {
        put(hwnd == top ? "top" : (hwnd == child ? "child" : "screen"));
        return;
    }
    if (GetWindowThreadProcessId(hwnd, &process) == 0) {
        put("gone");
        return;
    }
    if (process != GetCurrentProcessId()) {
        put("foreign");
        return;
    }
    text[0] = 0;
    GetClassNameA(hwnd, text, sizeof text);
    put("class:");
    put(text);
}

/* 実行のたびに変わらない引数 (番地は書かず、ハンドルはどのウィンドウか)。 */
static void details(UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0046u || msg == 0x0047u) {
        const DWORD *pos = (const DWORD *)lparam;
        DWORD i;
        put(" pos=");
        for (i = 2; i < 7; i++) {
            put_hex(pos[i]);
            put(i == 6 ? "" : ",");
        }
        put(" after=");
        put_who(pos[1]);
        return;
    }
    if (msg == 0x0014u || msg == 0x000Fu) {
        return;
    }
    put(" wparam=");
    if (msg == 0x0007u || msg == 0x0008u) {
        put_who(wparam);
    } else {
        put_hex(msg == 0x0085u ? (wparam < 2 ? wparam : 2u) : wparam);
    }
    if (msg == 0x001Cu) {
        put(" lparam_null=");
        put_hex(lparam == 0);
    } else if (msg == 0x0006u || msg == 0x0086u) {
        put(" lparam=");
        put_who((DWORD)lparam);
    } else {
        put(" lparam=");
        put_hex((DWORD)lparam);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == MM_MCINOTIFY) {
        notified++;
        put("notify to=");
        put(who(hwnd));
        put(" wparam=");
        put_hex(wparam);
        put(" same_device=");
        put_hex((DWORD)lparam == device);
        put("\r\n");
    } else if (logging && msg < 0xC000u && !foreign(msg)) {
        put("  to=");
        put(who(hwnd));
        put(" msg=");
        put_hex(msg);
        details(msg, wparam, lparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void drain(const char *name, DWORD span) {
    DWORD start = GetTickCount();
    MSG msg;
    if (name != NULL) {
        put(name);
        put(".drain\r\n");
    }
    do {
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
        Sleep(1);
    } while (GetTickCount() - start < span);
}

static DWORD send(const char *name, UINT msg, DWORD flags, void *param) {
    DWORD result;
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    result = mciSendCommandA(device, msg, flags, (DWORD)param);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return result;
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

/* 子のウィンドウの中の映すウィンドウ。 */
static void inner(const char *name) {
    char text[64];
    RECT rect;
    RECT base;
    HWND video = GetWindow(child, 5);
    screen = video;
    put(name);
    put(".inner found=");
    put_hex(video != NULL);
    put(" child_style=");
    put_hex((DWORD)GetWindowLongA(child, -16));
    put("\r\n");
    if (video == NULL) {
        return;
    }
    text[0] = 0;
    GetClassNameA(video, text, sizeof text);
    put("  class=");
    put(text);
    put(" style=");
    put_hex((DWORD)GetWindowLongA(video, -16));
    put(" ex=");
    put_hex((DWORD)GetWindowLongA(video, -20));
    put(" same_thread=");
    put_hex(GetWindowThreadProcessId(video, NULL) == GetWindowThreadProcessId(child, NULL));
    put(" parent=");
    put_hex(GetParent(video) == child);
    put(" more=");
    put_hex(GetWindow(video, 2) != NULL || GetWindow(video, 5) != NULL);
    GetWindowRect(video, &rect);
    GetWindowRect(child, &base);
    rect.left -= base.left;
    rect.right -= base.left;
    rect.top -= base.top;
    rect.bottom -= base.top;
    put_rect(" rect=", &rect);
    GetClientRect(video, &rect);
    put_rect(" client=", &rect);
    put("\r\n");
}

/* 前面・活性・フォーカスのウィンドウ。 */
static void standing(const char *name) {
    put(name);
    put(".standing foreground=");
    put_who((DWORD)GetForegroundWindow());
    put(" active=");
    put_who((DWORD)GetActiveWindow());
    put(" focus=");
    put_who((DWORD)GetFocus());
    put("\r\n");
}

static DWORD open_clip(const char *name, LPCSTR type, LPCSTR element) {
    OPEN open;
    DWORD result;
    open.callback = (DWORD)child;
    open.device = 0;
    open.type = type;
    open.element = element;
    open.alias = NULL;
    device = 0;
    result = send(name, 0x803, 0x2200, &open);
    put(name);
    line(".device", open.device);
    device = open.device;
    return result;
}

static void close_clip(const char *name) {
    DWORD param = 0;
    send(name, 0x804, 0, &param);
}

static void play(const char *name, DWORD wait) {
    DWORD window[4];
    DWORD area[5];
    DWORD from[3];
    DWORD start;
    DWORD param;
    if (open_clip(name, "mpegvideo", CLIP) != 0) {
        return;
    }
    inner(name);
    window[0] = (DWORD)child;
    window[1] = (DWORD)child;
    window[2] = 0;
    window[3] = 0;
    send("window", 0x841, 0x150000, window);
    inner("window");
    area[0] = 0;
    GetClientRect(child, (RECT *)&area[1]);
    send("put", 0x842, 0x50000, area);
    inner("put");
    from[0] = (DWORD)child;
    from[1] = 0;
    from[2] = 0;
    notified = 0;
    start = GetTickCount();
    if (send("play", 0x806, 5, from) == 0) {
        inner("play");
        InvalidateRect(GetWindow(child, 5), NULL, 1);
        put("playing.drain\r\n");
        while (notified == 0 && GetTickCount() - start < wait) {
            drain(NULL, 200);
        }
        start = GetTickCount() - start;
        line("early", start < 1200);
        line("late", start > 3000);
        inner("played");
        standing("played");
    }
    param = 0;
    send("stop", 0x808, 2, &param);
    drain("stop", 100);
    standing("stop");
    close_clip("close");
    standing("close");
    drain("close", 100);
    inner("close");
}

void entry(void) {
    HINSTANCE module;
    HANDLE info;
    HANDLE file;
    DWORD written = 0;
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mcivideo: start\r\n");
    module = GetModuleHandleA(NULL);
    info = FindResourceA(module, (LPCSTR)1, (LPCSTR)10);
    file = CreateFileA(CLIP, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, LockResource(LoadResource(module, info)), SizeofResource(module, info), &written, NULL);
    CloseHandle(file);
    line("clip", written);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMciVideo";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "SakeMciVideo", "mcivideo", 0x82CA0000u, 100, 80, 176, 159, NULL, NULL, module, NULL);
    child = CreateWindowExA(0, "SakeMciVideo", "MpgMovie", 0x42000020u, 0, 0, 160, 120, top, NULL, module, NULL);
    line("windows", top != NULL && child != NULL);
    ShowWindow(top, 5);
    drain("shown", 100);
    logging = 1;
    open_clip("missing", "mpegvideo", "nothere.mpg");
    open_clip("type", "nosuchtype", CLIP);
    play("open", 6000);
    play("again", 6000);
    logging = 0;
    DestroyWindow(top);
    DeleteFileA(CLIP);
    put("mcivideo: end\r\n");
    ExitProcess(42);
}
