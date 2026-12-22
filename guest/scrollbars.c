/*
 * 縦横のスクロールバーの覚えの一生を決める縦断シナリオ (user32 の SetScrollInfo・GetScrollInfo)。体験版 c02c の Inno Setup の子
 * trial.tmp (Delphi の TMainForm) は、バーの要らない範囲 (0..0) を縦横に繰り返し置き、間で大きさを変える。
 *
 * 台本ごとに新しい隠れたウィンドウを作り、一文字ずつ行う: h と v は横と縦に 0..0 とクライアントより大きいページ、H と V は
 * 0..1000 とページ 100、p は縦の位置だけ (SIF_POS) 5、m は大きさを変える SetWindowPos、n は大きさを変えない SetWindowPos、
 * f は枠を作り直す SetWindowPos (SWP_FRAMECHANGED)、q は縦横の GetScrollInfo。
 * 各々の答えと最後のエラー (前に 1234 にする) と、届いたメッセージの番号と、後の様式を書く。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define MARK 1234u

static BOOL watch;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (watch && msg < 0xC000u && msg != 0x003Du && msg != 0x031Fu && !(msg == 0x007Fu && lparam != 0)) {
        put(" ");
        put_hex(msg);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void ask(HWND window, const char *name, int bar) {
    SCROLLINFO info;
    DWORD got;
    DWORD error;
    info.size = sizeof(info);
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = -1;
    info.page = 0xFFFFFFFFu;
    SetLastError(MARK);
    got = (DWORD)GetScrollInfo(window, bar, &info);
    error = GetLastError();
    put_value(name, got);
    put_value(" error", error);
    put_value(" min", (DWORD)info.min);
    put_value(" max", (DWORD)info.max);
    put_value(" page", info.page);
    put_value(" pos", (DWORD)info.pos);
    put_value(" track", (DWORD)info.track);
}

static DWORD give(HWND window, int bar, UINT mask, int max, UINT page, int pos) {
    SCROLLINFO info;
    info.size = sizeof(info);
    info.mask = mask;
    info.min = 0;
    info.max = max;
    info.page = page;
    info.pos = pos;
    info.track = 0;
    return (DWORD)SetScrollInfo(window, bar, &info, TRUE);
}

static void play(HINSTANCE module, const char *script) {
    HWND window;
    int cx = 320;
    int i;
    put("script ");
    put(script);
    put("\r\n");
    window = CreateWindowExA(0, "SakeScrollBars", "MainForm", 0x06CF0000u, 1, 95, cx, 240, NULL, NULL, module, NULL);
    for (i = 0; script[i] != 0; i++) {
        char name[4];
        DWORD got = 0;
        DWORD error;
        name[0] = ' ';
        name[1] = script[i];
        name[2] = 0;
        put(name);
        if (script[i] == 'q') {
            ask(window, " horizontal", 0);
            put("\r\n  ");
            ask(window, " vertical", 1);
            put("\r\n");
            continue;
        }
        watch = TRUE;
        SetLastError(MARK);
        switch (script[i]) {
        case 'h':
            got = give(window, 0, 0x17u, 0, 0x131u, 0);
            break;
        case 'v':
            got = give(window, 1, 0x17u, 0, 0x131u, 0);
            break;
        case 'H':
            got = give(window, 0, 0x17u, 1000, 100, 7);
            break;
        case 'V':
            got = give(window, 1, 0x17u, 1000, 100, 7);
            break;
        case 'p':
            got = give(window, 1, 0x4u, 0, 0, 5);
            break;
        case 'm':
            cx += 16;
            got = (DWORD)SetWindowPos(window, NULL, 1, 95, cx, 240, 0x14u);
            break;
        case 'n':
            got = (DWORD)SetWindowPos(window, NULL, 1, 95, cx, 240, 0x14u);
            break;
        case 'f':
            got = (DWORD)SetWindowPos(window, NULL, 0, 0, 0, 0, 0x37u);
            break;
        }
        error = GetLastError();
        watch = FALSE;
        put_value(" result", got);
        put_value(" error", error);
        put_value(" style", (DWORD)GetWindowLongA(window, -16));
        put("\r\n");
    }
    DestroyWindow(window);
}

void entry(void) {
    static const char *const SCRIPTS[] = {
        "q", "hq", "vq", "hhq", "vvq", "hvq", "vhq", "hvhq", "vhvq", "hvhvq", "vhvhvhq", "hhhq", "vvvq", "hqvqhqvq",
        "hmq", "hmhq", "hmvq", "vmvq", "vmhq", "hvmhvq", "vhmvhq", "hvhmhq", "hnhq", "hfhq", "hnq", "hfq",
        "Vq", "Vvq", "VvVq", "Vvvq", "Vvhq", "Vhq", "VHq", "VHvq", "VHvhq", "VHhvq", "Hhq", "HhVq", "Hvhq", "Vmq", "Vmvq", "Vvmq",
        "pq", "hpq", "ppq", "Vpq", "Vpvq", "vpvq", "VpVq",
        "VvVvq", "VvVvVvq", "VvHhq", "VvvVvq", "VvhVq", "VvhvVq", "VvhVvq", "VHvhVq", "VHvhvq", "VHvhhq", "VHvhVvq", "VHhVvq",
        "hVq", "hVvq", "hVvVvq", "hvVq", "hvVvq", "hhVhvq", "VhVq", "VhvVq", "Hpq", "vHhq", "VmVq", "VfVq",
    };
    HINSTANCE module;
    WNDCLASSA wc;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("scrollbars: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 8;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeScrollBars";
    line("class", RegisterClassA(&wc) != 0);
    for (i = 0; i < sizeof(SCRIPTS) / sizeof(SCRIPTS[0]); i++) {
        play(module, SCRIPTS[i]);
    }
    put("scrollbars: end\r\n");
    ExitProcess(42);
}
