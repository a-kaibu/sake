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

static void format(const char *name, DWORD id, DWORD flags, DWORD value) {
    DWORD param[3];
    param[0] = (DWORD)child;
    param[1] = value;
    param[2] = 0;
    send_to(name, id, 0x80D, flags, param);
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

    {
        static const LPCSTR names[] = {"a.mpg", "b.mpg", "c.mpg"};
        DWORD c;
        for (c = 0; c < 3; c++) {
            DWORD n;
            info = FindResourceA(module, (LPCSTR)(c + 1), (LPCSTR)10);
            file = CreateFileA(names[c], 0x40000000u, 0, NULL, 2, 0x80, NULL);
            WriteFile(file, LockResource(LoadResource(module, info)), SizeofResource(module, info), &written, NULL);
            CloseHandle(file);
            line("clip", written);
            device = open_as("open", names[c]);
            aim("aim", device);
            item("frames.length", device, 1);
            format("set.ms", device, 0x400, 0);
            item("ms.length", device, 1);
            for (n = 0; n <= 3000; n = n < 4 ? n + 1 : n * 3 / 2) {
                format("set.frames", device, 0x400, 3);
                line("frame", n);
                seek_to(device, n);
                item("at", device, 2);
                format("set.ms", device, 0x400, 0);
                item("ms", device, 2);
            }
            /* ミリ秒で指定した位置が、どのコマになるか。 */
            for (n = 0; n <= 200; n += 3) {
                format("set.ms", device, 0x400, 0);
                line("to.ms", n);
                seek_to(device, n);
                item("ms", device, 2);
                format("set.frames", device, 0x400, 3);
                item("at", device, 2);
            }
            send_to("close", device, 0x804, 2, &device);
        }
    }
    put("mciset: done\r\n");
    ExitProcess(0);
}
