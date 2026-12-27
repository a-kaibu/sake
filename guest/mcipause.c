/*
 * MCI の mpegvideo の一時停止・再開・位置の移動の測定 (winmm の mciSendCommandA)。動画は資源の MPEG-1
 * (guest/mpegdec/clip.mpg) で、見えるウィンドウの子に映す (届くメッセージは guest/mcivideo.c が書く)。答えと最後のエラー、装置の番号、状態の値
 * (MCI_STATUS)、知らせ (MM_MCINOTIFY) の種類と順を書く。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI mciSendCommandA(DWORD id, UINT msg, DWORD flags, DWORD param);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HANDLE WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HINSTANCE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HANDLE info);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u
#define CLIP "mcipause.mpg"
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
static DWORD device;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == MM_MCINOTIFY) {
        put("  notify to=");
        put(hwnd == child ? "child" : "top");
        put(" wparam=");
        put_hex(wparam);
        put(" device=");
        put_hex((DWORD)lparam);
        put(" default=");
        put_hex((DWORD)DefWindowProcA(hwnd, msg, wparam, lparam));
        put("\r\n");
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void drain(const char *name, DWORD span) {
    DWORD start = GetTickCount();
    MSG msg;
    put(name);
    put(".drain\r\n");
    do {
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
        Sleep(1);
    } while (GetTickCount() - start < span);
}

static DWORD send_to(const char *name, DWORD id, UINT msg, DWORD flags, void *param) {
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = mciSendCommandA(id, msg, flags, (DWORD)param);
    put(name);
    put("=");
    put_hex(result);
    error = GetLastError();
    /* 再生中の MCI_STOP の最後のエラーは 0x36b7 か 0 で、実行ごとに変わるので、変わったことだけを書く。 */
    if (msg == 0x808 && error != 0 && error != MARK) {
        error = 0;
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
    return result;
}

static DWORD open_as(const char *name, LPCSTR element) {
    OPEN open;
    open.callback = (DWORD)child;
    open.device = 0;
    open.type = "mpegvideo";
    open.element = element;
    open.alias = NULL;
    send_to(name, 0, 0x803, 0x2200, &open);
    put(name);
    line(".device", open.device);
    return open.device;
}

static void aim(const char *name, DWORD id) {
    DWORD window[4];
    window[0] = (DWORD)child;
    window[1] = (DWORD)child;
    window[2] = 0;
    window[3] = 0;
    send_to(name, id, 0x841, 0x150000, window);
}

static void play(const char *name, DWORD id, DWORD flags, DWORD from) {
    DWORD param[3];
    param[0] = (DWORD)child;
    param[1] = from;
    param[2] = 0;
    send_to(name, id, 0x806, flags, param);
}

static void plain(const char *name, DWORD id, UINT msg, DWORD flags) {
    DWORD param = (DWORD)child;
    send_to(name, id, msg, flags, &param);
}

/* MCI_STATUS の値 (4 は MCI_STATUS_MODE、1 は MCI_STATUS_LENGTH)。 */
static void status(const char *name, DWORD id, DWORD item) {
    DWORD param[4];
    param[0] = 0;
    param[1] = 0xCCCCCCCCu;
    param[2] = item;
    param[3] = 0;
    send_to(name, id, 0x814, 0x100, param);
    put(name);
    line(".value", param[1]);
}

/* 位置は時刻で揺れるので、初め・途中・終わりのどれかを書く。 */
static DWORD total;
static void place(const char *name, DWORD id) {
    DWORD param[4];
    param[0] = 0;
    param[1] = 0xCCCCCCCCu;
    param[2] = 2;
    param[3] = 0;
    send_to(name, id, 0x814, 0x100, param);
    put(name);
    line(".where", param[1] == 0 ? 0 : param[1] >= total ? 2 : 1);
    line(".exact", param[1]);
}

static void seek(const char *name, DWORD id, DWORD flags, DWORD to) {
    DWORD param[2];
    param[0] = (DWORD)child;
    param[1] = to;
    send_to(name, id, 0x807, flags, param);
}

IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);

/* 映している絵の、格子の 12 点の色。窓の知らせを流してから読む。 */
static void shade(const char *name) {
    HANDLE dc;
    int x, y;
    drain(name, 200);
    dc = GetDC(child);
    for (y = 20; y < 120; y += 40) {
        for (x = 20; x < 160; x += 40) {
            put_hex(GetPixel(dc, x, y));
            put(" ");
        }
    }
    put("\r\n");
    ReleaseDC(child, dc);
}

static void look(const char *name, DWORD id) {
    status(name, id, 4);
    place(name, id);
}

void entry(void) {
    HINSTANCE module;
    HANDLE info;
    HANDLE file;
    DWORD written = 0;
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mcipause: start\r\n");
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
    wc.class_name = "SakeMciPause";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "SakeMciPause", "mcipause", 0x82CA0000u, 100, 80, 176, 159, NULL, NULL, module, NULL);
    child = CreateWindowExA(0, "SakeMciPause", "MpgMovie", 0x42000020u, 0, 0, 160, 120, top, NULL, module, NULL);
    line("windows", top != NULL && child != NULL);
    ShowWindow(top, 5);

    device = open_as("open", CLIP);
    {
        DWORD param[4];
        param[0] = 0;
        param[1] = 0;
        param[2] = 1;
        param[3] = 0;
        send_to("length", device, 0x814, 0x100, param);
        total = param[1];
        line("length.value", total);
    }
    plain("pause.unaimed", device, 0x809, 2);
    look("unaimed", device);
    aim("window", device);
    plain("pause.never", device, 0x809, 2);
    look("never", device);
    plain("resume.never", device, 0x855, 2);
    look("never.resumed", device);
    drain("never", 300);
    plain("stop.first", device, 0x808, 2);

    play("play", device, 5, 0);
    drain("play", 500);
    plain("pause", device, 0x809, 2);
    look("paused", device);
    drain("paused", 500);
    plain("pause.again", device, 0x809, 2);
    look("paused.again", device);
    plain("resume", device, 0x855, 2);
    look("resumed", device);
    drain("resumed", 300);
    plain("resume.playing", device, 0x855, 2);
    drain("to.end", 3000);
    look("end", device);
    plain("pause.end", device, 0x809, 2);
    look("end.paused", device);
    plain("resume.end", device, 0x855, 2);
    look("end.resumed", device);
    drain("end.resumed", 300);

    {
        static const DWORD TARGETS[] = {0, 1, 2, 7, 13, 22, 30, 44, 45};
        DWORD i;
        /* 映すウィンドウを見せてから、移した先の絵を読む。 */
        play("reveal", device, 4, 0);
        drain("reveal", 300);
        plain("reveal.stop", device, 0x808, 2);
        for (i = 0; i < sizeof TARGETS / sizeof TARGETS[0]; i++) {
            line("target", TARGETS[i]);
            seek("seek", device, 0xA, TARGETS[i]);
            shade("shown");
            look("sought", device);
            plain("pause.sought", device, 0x809, 2);
            look("paused.sought", device);
        }
        /* 再生して 1 秒の後の位置は、約 25 コマ。 */
        seek("rewind", device, 0x102, 0);
        play("play", device, 1, 0);
        drain("one.second", 1000);
        status("position", device, 2);
        plain("pause.mid", device, 0x809, 2);
        status("position.paused", device, 2);
    }
    play("to.end", device, 1, 0);
    drain("to.end", 3000);
    look("ended", device);
    seek("seek.to.end", device, 0x202, 0);
    look("sought.end", device);
    play("play.at.end", device, 1, 0);
    look("playing.at.end", device);
    drain("at.end", 300);
    look("after.end", device);
    plain("close", device, 0x804, 0);
    drain("close", 500);
    DestroyWindow(top);
    DeleteFileA(CLIP);
    put("mcipause: end\r\n");
    ExitProcess(42);
}
