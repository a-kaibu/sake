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
#define CLIP "mciset.mpg"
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

/* MCI_STATUS の値 (4 は MCI_STATUS_MODE、1 は MCI_STATUS_LENGTH)。 */
/* 位置は時刻で揺れるので、初め・途中・終わりのどれかを書く。 */

static void seek_to(DWORD id, DWORD to) {
    DWORD param[2];
    param[0] = (DWORD)child;
    param[1] = to;
    send_to("seek", id, 0x807, 0xA, param);
}

static void item(const char *name, DWORD id, DWORD what) {
    DWORD param[4];
    param[0] = 0;
    param[1] = 0x55555555u;
    param[2] = what;
    param[3] = 0;
    send_to(name, id, 0x814, 0x100, param);
    line(" value", param[1]);
}

static void items(DWORD id) {
    DWORD what;
    for (what = 1; what <= 8; what++) {
        item("status", id, what);
    }
}

static void format(const char *name, DWORD id, DWORD flags, DWORD value) {
    DWORD param[3];
    param[0] = (DWORD)child;
    param[1] = value;
    param[2] = 0;
    send_to(name, id, 0x80D, flags, param);
}

static void caps(DWORD id, DWORD what) {
    DWORD param[3];
    param[0] = 0;
    param[1] = 0x55555555u;
    param[2] = what;
    line("caps.item", what);
    send_to("caps", id, 0x80B, 0x100, param);
    line(" value", param[1]);
}

static void where(const char *name, DWORD id, DWORD flags) {
    DWORD param[5];
    DWORD i;
    param[0] = 0;
    for (i = 1; i < 5; i++) {
        param[i] = 0x55555555u;
    }
    send_to(name, id, 0x843, flags, param);
    for (i = 1; i < 5; i++) {
        line(" rect", param[i]);
    }
}

void entry(void) {
    HINSTANCE module;
    HANDLE info;
    HANDLE file;
    DWORD written = 0;
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mciset: start\r\n");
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
    wc.class_name = "SakeMciSet";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "SakeMciSet", "mciset", 0x82CA0000u, 100, 80, 176, 159, NULL, NULL, module, NULL);
    child = CreateWindowExA(0, "SakeMciSet", "MpgMovie", 0x42000020u, 0, 0, 160, 120, top, NULL, module, NULL);
    line("windows", top != NULL && child != NULL);
    ShowWindow(top, 5);

    device = open_as("open", CLIP);
    where("where.source.unaimed", device, 0x20000);
    where("where.destination.unaimed", device, 0x40000);
    aim("aim", device);
    where("where.source", device, 0x20000);
    where("where.destination", device, 0x40000);
    where("where.none", device, 0);
    where("where.wait", device, 0x20002);
    {
        DWORD what;
        for (what = 1; what <= 12; what++) {
            caps(device, what);
        }
        caps(device, 0x4001);
        caps(device, 0x4003);
    }
    items(device);
    {
        static const DWORD formats[] = {0, 1, 2, 3, 8, 9, 10, 77};
        DWORD i;
        DWORD n;
        for (i = 0; i < sizeof(formats) / sizeof(formats[0]); i++) {
            line("format", formats[i]);
            format("set", device, 0x400, formats[i]);
            item("status.format", device, 6);
            item("status.length", device, 1);
            item("status.position", device, 2);
        }
        format("set.back", device, 0x400, 3);
        for (n = 0; n <= 45; n += 1) {
            line("frame", n);
            seek_to(device, n);
            format("set.ms", device, 0x400, 0);
            item("ms", device, 2);
            format("set.frames", device, 0x400, 3);
        }
    }
    format("set.notify", device, 0x401, 0);
    drain("set.notify", 200);
    format("set.wait", device, 0x402, 3);
    format("set.none", device, 0, 0);
    format("set.wait.only", device, 2, 0);
    seek_to(device, 0);
    format("set.ms", device, 0x400, 0);
    play("play", device, 0, 0);
    drain("playing", 500);
    send_to("pause", device, 0x809, 0, &device);
    item("ms", device, 2);
    format("set.frames", device, 0x400, 3);
    item("frames", device, 2);
    format("set.ms", device, 0x400, 0);
    play("play.on", device, 1, 0);
    drain("to.end", 2000);
    item("ms.end", device, 2);
    item("mode", device, 4);
    send_to("close", device, 0x804, 2, &device);
    put("mciset: done\r\n");
    ExitProcess(0);
}
