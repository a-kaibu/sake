/*
 * タッチ・ジェスチャー・ペン・画面の回転の関数を、触れる装置の無い機械で呼んだときの返り値と最後のエラー (user32)。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI CloseTouchInputHandle(HANDLE input);
IMPORT BOOL WINAPI GetTouchInputInfo(HANDLE input, UINT count, void *inputs, int size);
IMPORT BOOL WINAPI CloseGestureInfoHandle(HANDLE info);
IMPORT BOOL WINAPI GetGestureInfo(HANDLE gesture, void *info);
IMPORT BOOL WINAPI SetGestureConfig(HWND hwnd, DWORD reserved, UINT count, void *config, UINT size);
IMPORT BOOL WINAPI GetPointerPenInfo(DWORD id, void *info);
IMPORT BOOL WINAPI GetPointerTouchInfo(DWORD id, void *info);
IMPORT BOOL WINAPI GetPointerFrameTouchInfo(DWORD id, DWORD *count, void *info);
IMPORT BOOL WINAPI GetPointerFrameTouchInfoHistory(DWORD id, DWORD *entries, DWORD *count, void *info);
IMPORT BOOL WINAPI GetPointerDeviceRects(HANDLE device, RECT *device_rect, RECT *display_rect);
IMPORT BOOL WINAPI GetDisplayAutoRotationPreferences(DWORD *orientation);
IMPORT BOOL WINAPI SetDisplayAutoRotationPreferences(DWORD orientation);
IMPORT BOOL WINAPI GetAutoRotationState(DWORD *state);

#define MARK 1234

static unsigned char buffer[1024];

static void answer(const char *name, BOOL result) {
    DWORD error = GetLastError();
    line(name, (DWORD)result);
    line(" error", error);
}

#define ASK(name, call)        \
    do {                       \
        SetLastError(MARK);    \
        answer(name, (call));  \
    } while (0)

void entry(void) {
    WNDCLASSA wc = {0};
    HWND hwnd;
    DWORD count, entries, value, i;
    RECT one = {9, 9, 9, 9}, two = {9, 9, 9, 9};
    static const HANDLE HANDLES[3] = {NULL, (HANDLE)0x1234, (HANDLE)-1};
    static const DWORD IDS[3] = {0, 1, 12345};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("touchask: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "touchask";
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "touchask", "t", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    for (i = 0; i < 3; i++) {
        line("handle", (DWORD)HANDLES[i]);
        ASK(" touch.close", CloseTouchInputHandle(HANDLES[i]));
        ASK(" touch.get", GetTouchInputInfo(HANDLES[i], 1, buffer, 40));
        ASK(" touch.get.size", GetTouchInputInfo(HANDLES[i], 1, buffer, 39));
        ASK(" touch.get.none", GetTouchInputInfo(HANDLES[i], 0, NULL, 40));
        ASK(" gesture.close", CloseGestureInfoHandle(HANDLES[i]));
        *(UINT *)buffer = 48;
        ASK(" gesture.get", GetGestureInfo(HANDLES[i], buffer));
        *(UINT *)buffer = 44;
        ASK(" gesture.get.size", GetGestureInfo(HANDLES[i], buffer));
        ASK(" gesture.get.null", GetGestureInfo(HANDLES[i], NULL));
    }
    {
        DWORD config[3] = {0, 1, 0};
        ASK("config", SetGestureConfig(hwnd, 0, 1, config, 12));
        ASK("config.all", SetGestureConfig(hwnd, 0, 1, config, 12));
        ASK("config.size", SetGestureConfig(hwnd, 0, 1, config, 8));
        ASK("config.count", SetGestureConfig(hwnd, 0, 0, config, 12));
        ASK("config.null", SetGestureConfig(hwnd, 0, 1, NULL, 12));
        ASK("config.reserved", SetGestureConfig(hwnd, 1, 1, config, 12));
        ASK("config.window", SetGestureConfig(NULL, 0, 1, config, 12));
        ASK("config.stray", SetGestureConfig((HWND)0x1234, 0, 1, config, 12));
        config[0] = 99;
        ASK("config.id", SetGestureConfig(hwnd, 0, 1, config, 12));
    }
    for (i = 0; i < 3; i++) {
        line("pointer", IDS[i]);
        ASK(" pen", GetPointerPenInfo(IDS[i], buffer));
        ASK(" pen.null", GetPointerPenInfo(IDS[i], NULL));
        ASK(" touch", GetPointerTouchInfo(IDS[i], buffer));
        ASK(" touch.null", GetPointerTouchInfo(IDS[i], NULL));
        count = 2;
        ASK(" frame", GetPointerFrameTouchInfo(IDS[i], &count, buffer));
        line(" count", count);
        ASK(" frame.null", GetPointerFrameTouchInfo(IDS[i], NULL, buffer));
        entries = 2;
        count = 2;
        ASK(" history", GetPointerFrameTouchInfoHistory(IDS[i], &entries, &count, buffer));
        line(" entries", entries);
        line(" count", count);
    }
    for (i = 0; i < 3; i++) {
        line("device", (DWORD)HANDLES[i]);
        ASK(" rects", GetPointerDeviceRects(HANDLES[i], &one, &two));
        line(" left", (DWORD)one.left);
        ASK(" rects.null", GetPointerDeviceRects(HANDLES[i], NULL, NULL));
    }
    value = 0xCCCCCCCCu;
    ASK("rotation.get", GetDisplayAutoRotationPreferences(&value));
    line(" value", value);
    ASK("rotation.get.null", GetDisplayAutoRotationPreferences(NULL));
    for (i = 0; i < 6; i++) {
        static const DWORD SETS[6] = {0, 1, 3, 15, 16, 0xFFFFFFFFu};
        line("rotation.set", SETS[i]);
        ASK(" result", SetDisplayAutoRotationPreferences(SETS[i]));
        value = 0xCCCCCCCCu;
        GetDisplayAutoRotationPreferences(&value);
        line(" value", value);
    }
    value = 0xCCCCCCCCu;
    ASK("rotation.state", GetAutoRotationState(&value));
    line(" value", value);
    ASK("rotation.state.null", GetAutoRotationState(NULL));
    put("touchask: end\r\n");
    ExitProcess(42);
}
