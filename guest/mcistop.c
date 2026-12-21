/*
 * MCI の mpegvideo を途中で止める・続ける・やり直す・閉じる縦の測定 (winmm の mciSendCommandA)。動画は資源の MPEG-1
 * (guest/mpegdec/clip.mpg) で、映すウィンドウの親は一度も見せない。答えと最後のエラー、装置の番号、状態の値
 * (MCI_STATUS)、知らせ (MM_MCINOTIFY) の種類と順を書く。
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
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
IMPORT HANDLE WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HINSTANCE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HANDLE info);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);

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
    SetLastError(MARK);
    result = mciSendCommandA(id, msg, flags, (DWORD)param);
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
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

void entry(void) {
    HINSTANCE module;
    HANDLE info;
    HANDLE file;
    DWORD written = 0;
    DWORD other;
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mcistop: start\r\n");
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
    wc.class_name = "SakeMciStop";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "SakeMciStop", "mcistop", 0x82CA0000u, 100, 80, 176, 159, NULL, NULL, module, NULL);
    child = CreateWindowExA(0, "SakeMciStop", "MpgMovie", 0x42000020u, 0, 0, 160, 120, top, NULL, module, NULL);
    line("windows", top != NULL && child != NULL);

    device = open_as("open", CLIP);
    status("mode.open", device, 4);
    aim("window", device);
    plain("stop.idle", device, 0x808, 2);
    play("play", device, 5, 0);
    status("mode.play", device, 4);
    drain("play", 500);
    plain("stop.mid", device, 0x808, 2);
    status("mode.stop", device, 4);
    drain("stop.mid", 300);
    plain("stop.again", device, 0x808, 2);
    play("resume", device, 1, 0);
    drain("resume", 300);
    play("restart", device, 5, 0);
    drain("restart", 300);
    play("silent", device, 4, 0);
    drain("silent", 300);
    play("rewind", device, 5, 0);
    drain("rewind", 300);
    plain("stop.notify", device, 0x808, 1);
    drain("stop.notify", 300);
    play("last", device, 5, 0);
    drain("last", 300);
    plain("close.mid", device, 0x804, 0);
    drain("close.mid", 500);
    plain("closed.stop", device, 0x808, 2);
    plain("closed.close", device, 0x804, 0);
    plain("zero.stop", 0, 0x808, 2);

    device = open_as("first", CLIP);
    other = open_as("second", CLIP);
    plain("first.close", device, 0x804, 0);
    device = open_as("third", CLIP);
    plain("third.close", device, 0x804, 0);
    plain("second.close", other, 0x804, 0);

    device = open_as("full", CLIP);
    aim("full.window", device);
    play("full.play", device, 5, 0);
    drain("full.play", 3000);
    status("mode.end", device, 4);
    drain("full.end", 300);
    play("full.again", device, 1, 0);
    drain("full.again", 1000);
    play("full.back", device, 5, 0);
    drain("full.back", 3000);
    plain("full.stop", device, 0x808, 2);
    drain("full.stop", 300);
    plain("full.close", device, 0x804, 0);
    drain("full.close", 300);
    DestroyWindow(top);
    DeleteFileA(CLIP);
    put("mcistop: end\r\n");
    ExitProcess(42);
}
