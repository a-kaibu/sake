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
#include "winlog.h"
#include "mciparams.h"

IMPORT DWORD WINAPI mciSendCommandA(UINT id, UINT msg, WORD_PTR flags, void *params);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HANDLE WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HINSTANCE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HANDLE info);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetFocus(void);

#define CLIP "mciclip.mpg"
#define MM_MCINOTIFY 0x03B9u

/* MCI_OPEN_PARMS の欄を、番地の幅の語の並びで持つ。 */
typedef struct {
    WORD_PTR callback;
    WORD_PTR device;
    WORD_PTR type;
    WORD_PTR element;
    WORD_PTR alias;
} OPEN;

static HWND top;
static HWND child;
static DWORD device;
static int notified;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == MM_MCINOTIFY) {
        notified++;
        put_window("notify to", hwnd);
        put_value(" wparam", wparam);
        put_value(" same_device", (DWORD)lparam == device);
        put_value(" default", (DWORD)DefWindowProcA(hwnd, msg, wparam, lparam));
        put("\r\n");
        return 0;
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

static void settle(const char *name, DWORD span) {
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

static DWORD send(const char *name, UINT msg, DWORD flags, WORD_PTR *param) {
    DWORD result;
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    result = mci_call(mciSendCommandA, device, msg, flags, param);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return result;
}

/* 子のウィンドウの中の映すウィンドウ。 */
static void inner(const char *name) {
    char text[64];
    RECT rect;
    RECT base;
    HWND video = GetWindow(child, 5);
    watch(2, video, "screen");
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
    put_rect(" rect", &rect);
    GetClientRect(video, &rect);
    put_rect(" client", &rect);
    put("\r\n");
}

/* 前面・活性・フォーカスのウィンドウ。 */
static void standing(const char *name) {
    put(name);
    put(".standing");
#ifndef _WIN64
    /* GetForegroundWindow と GetFocus は x64 の表に無いので、x64 では前面とフォーカスを書かない。 */
    put_window(" foreground", GetForegroundWindow());
    put_window(" focus", GetFocus());
#endif
    put("\r\n");
}

static DWORD open_clip(const char *name, LPCSTR type, LPCSTR element) {
    OPEN open;
    DWORD result;
    open.callback = (WORD_PTR)child;
    open.device = 0;
    open.type = (WORD_PTR)type;
    open.element = (WORD_PTR)element;
    open.alias = 0;
    device = 0;
    result = send(name, 0x803, 0x2200, &open.callback);
    put(name);
    line(".device", (DWORD)open.device);
    device = (DWORD)open.device;
    return result;
}

static void close_clip(const char *name) {
    WORD_PTR param = 0;
    send(name, 0x804, 0, &param);
}

/* hide なら、閉じる前に映す先を隠す (体験版 7766 の順)。 */
static void play(const char *name, DWORD wait, int hide) {
    WORD_PTR window[4];
    WORD_PTR area[5];
    WORD_PTR from[3];
    DWORD start;
    WORD_PTR param;
    if (open_clip(name, "mpegvideo", CLIP) != 0) {
        return;
    }
    inner(name);
    window[0] = (WORD_PTR)child;
    window[1] = (WORD_PTR)child;
    window[2] = 0;
    window[3] = 0;
    send("window", 0x841, 0x150000, window);
    inner("window");
    area[0] = 0;
    {
        RECT whole;
        GetClientRect(child, &whole);
        area[1] = (DWORD)whole.left;
        area[2] = (DWORD)whole.top;
        area[3] = (DWORD)whole.right;
        area[4] = (DWORD)whole.bottom;
    }
    send("put", 0x842, 0x50000, area);
    inner("put");
    from[0] = (WORD_PTR)child;
    from[1] = 0;
    from[2] = 0;
    notified = 0;
    start = GetTickCount();
    if (send("play", 0x806, 5, from) == 0) {
        inner("play");
        line("invalidate", (DWORD)InvalidateRect(GetWindow(child, 5), NULL, 1));
        put("playing.drain\r\n");
        while (notified == 0 && GetTickCount() - start < wait) {
            settle(NULL, 200);
        }
        start = GetTickCount() - start;
        line("early", start < 1200);
        line("late", start > 3000);
        inner("played");
        standing("played");
    }
    param = 0;
    send("stop", 0x808, 2, &param);
    settle("stop", 100);
    standing("stop");
    if (hide) {
        BOOL shown;
        put("hide.call\r\n");
        shown = ShowWindow(child, 0);
        line("hide", (DWORD)shown);
        settle("hide", 100);
    }
    close_clip("close");
    standing("close");
    settle("close", 100);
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
    settle("shown", 100);
    watch(0, top, "top");
    watch(1, child, "child");
    watched_by_others = 1;
    logging = 1;
    open_clip("missing", "mpegvideo", "nothere.mpg");
    open_clip("type", "nosuchtype", CLIP);
    play("open", 6000, 0);
    play("again", 6000, 1);
    logging = 0;
    DestroyWindow(top);
    DeleteFileA(CLIP);
    put("mcivideo: end\r\n");
    ExitProcess(42);
}
