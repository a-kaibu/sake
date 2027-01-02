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

IMPORT HWND WINAPI GetDesktopWindow(void);

#define MARK 1234
/* TOUCHINPUT と GESTUREINFO の大きさは番地の幅で違う。 */
#define TOUCH_SIZE ((int)(sizeof(void *) == 4 ? 40 : 48))
#define GESTURE_SIZE ((UINT)(sizeof(void *) == 4 ? 48 : 56))

IMPORT BOOL WINAPI GetPointerFrameInfo(DWORD id, DWORD *count, void *info);
IMPORT BOOL WINAPI GetPointerFrameInfoHistory(DWORD id, DWORD *entries, DWORD *count, void *info);
IMPORT BOOL WINAPI GetPointerFramePenInfoHistory(DWORD id, DWORD *entries, DWORD *count, void *info);
IMPORT BOOL WINAPI GetPointerPenInfoHistory(DWORD id, DWORD *entries, void *info);
IMPORT BOOL WINAPI GetPointerTouchpadInfo(DWORD id, void *info);
IMPORT BOOL WINAPI GetPointerTouchpadInfoHistory(DWORD id, DWORD *entries, void *info);
IMPORT BOOL WINAPI GetPointerInputTransform(DWORD id, DWORD history, void *transform);
IMPORT BOOL WINAPI SkipPointerFrameMessages(DWORD id);
IMPORT BOOL WINAPI GetPointerDeviceProperties(HANDLE device, DWORD *count, void *properties);
IMPORT BOOL WINAPI GetRawPointerDeviceData(DWORD id, DWORD history, DWORD properties, void *which, LONG *values);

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
        line("handle", (DWORD)(__SIZE_TYPE__)HANDLES[i]);
        ASK(" touch.close", CloseTouchInputHandle(HANDLES[i]));
        ASK(" touch.get", GetTouchInputInfo(HANDLES[i], 1, buffer, TOUCH_SIZE));
        ASK(" touch.get.size", GetTouchInputInfo(HANDLES[i], 1, buffer, TOUCH_SIZE - 1));
        ASK(" touch.get.none", GetTouchInputInfo(HANDLES[i], 0, NULL, TOUCH_SIZE));
        ASK(" gesture.close", CloseGestureInfoHandle(HANDLES[i]));
        *(UINT *)buffer = GESTURE_SIZE;
        ASK(" gesture.get", GetGestureInfo(HANDLES[i], buffer));
        *(UINT *)buffer = GESTURE_SIZE - 4;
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
        line("more.pointer", IDS[i]);
        entries = 2;
        count = 2;
        ASK(" frame.info", GetPointerFrameInfo(IDS[i], &count, buffer));
        ASK(" frame.info.history", GetPointerFrameInfoHistory(IDS[i], &entries, &count, buffer));
        ASK(" frame.pen.history", GetPointerFramePenInfoHistory(IDS[i], &entries, &count, buffer));
        ASK(" pen.history", GetPointerPenInfoHistory(IDS[i], &entries, buffer));
        ASK(" touchpad", GetPointerTouchpadInfo(IDS[i], buffer));
        ASK(" touchpad.history", GetPointerTouchpadInfoHistory(IDS[i], &entries, buffer));
        ASK(" transform", GetPointerInputTransform(IDS[i], 1, buffer));
        ASK(" skip", SkipPointerFrameMessages(IDS[i]));
        ASK(" raw", GetRawPointerDeviceData(IDS[i], 1, 1, buffer, (LONG *)buffer));
        line(" entries", entries);
        line(" count", count);
    }
    {
        static const HANDLE DEVICES[4] = {NULL, (HANDLE)0x1234, (HANDLE)-1, (HANDLE)1};
        for (i = 0; i < 4; i++) {
            line("properties", (DWORD)(__SIZE_TYPE__)DEVICES[i]);
            count = 0;
            ASK(" ask", GetPointerDeviceProperties(DEVICES[i], &count, NULL));
            line(" count", count);
            ASK(" null", GetPointerDeviceProperties(DEVICES[i], NULL, NULL));
        }
    }
    for (i = 0; i < 3; i++) {
        line("device", (DWORD)(__SIZE_TYPE__)HANDLES[i]);
        ASK(" rects", GetPointerDeviceRects(HANDLES[i], &one, &two));
        line(" left", (DWORD)one.left);
        ASK(" rects.null", GetPointerDeviceRects(HANDLES[i], NULL, NULL));
    }
    {
        static const HANDLE MORE[4] = {(HANDLE)-1, (HANDLE)-2, (HANDLE)1, (HANDLE)0x10001};
        for (i = 0; i < 4; i++) {
            RECT a = {9, 9, 9, 9}, b = {9, 9, 9, 9};
            line("device.more", (DWORD)(__SIZE_TYPE__)MORE[i]);
            ASK(" rects", GetPointerDeviceRects(MORE[i], &a, &b));
            line(" a", (DWORD)a.left);
            line(" a.top", (DWORD)a.top);
            line(" a.right", (DWORD)a.right);
            line(" a.bottom", (DWORD)a.bottom);
            line(" b", (DWORD)b.left);
            line(" b.top", (DWORD)b.top);
            line(" b.right", (DWORD)b.right);
            line(" b.bottom", (DWORD)b.bottom);
        }
        ASK("rects.first.null", GetPointerDeviceRects((HANDLE)-1, NULL, &two));
        ASK("rects.second.null", GetPointerDeviceRects((HANDLE)-1, &one, NULL));
    }
    {
        DWORD config[6] = {0, 0, 0, 0, 0, 0};
        DWORD id;
        for (id = 0; id < 10; id++) {
            config[0] = id;
            config[1] = 0;
            config[2] = 0;
            line("config.each", id);
            ASK(" none", SetGestureConfig(hwnd, 0, 1, config, 12));
            config[1] = 0xFFFFFFFFu;
            ASK(" want", SetGestureConfig(hwnd, 0, 1, config, 12));
            config[1] = 0;
            config[2] = 0xFFFFFFFFu;
            ASK(" block", SetGestureConfig(hwnd, 0, 1, config, 12));
        }
        for (id = 0; id < 8; id++) {
            DWORD wanted = 0, blocked = 0, both = 0, bit;
            config[0] = id;
            for (bit = 0; bit < 32; bit++) {
                config[1] = 1u << bit;
                config[2] = 0;
                wanted |= SetGestureConfig(hwnd, 0, 1, config, 12) ? 1u << bit : 0;
                config[1] = 0;
                config[2] = 1u << bit;
                blocked |= SetGestureConfig(hwnd, 0, 1, config, 12) ? 1u << bit : 0;
                config[1] = 1u << bit;
                both |= SetGestureConfig(hwnd, 0, 1, config, 12) ? 1u << bit : 0;
            }
            line("bits", id);
            line(" want", wanted);
            line(" block", blocked);
            line(" both", both);
        }
        {
            DWORD two[6] = {3, 1, 0, 3, 0, 1};
            ASK("config.same.twice", SetGestureConfig(hwnd, 0, 2, two, 12));
            two[0] = 0;
            ASK("config.all.and.one", SetGestureConfig(hwnd, 0, 2, two, 12));
            {
                static DWORD pairs[6][6] = {
                    {3, 1, 0, 4, 1, 0}, {3, 1, 0, 3, 1, 0}, {4, 1, 2, 5, 0, 1}, {3, 0, 0, 3, 0, 0}, {1, 0, 0, 2, 0, 0}, {4, 1, 0, 0, 1, 0},
                };
                for (id = 0; id < 6; id++) {
                    line("pair", id);
                    ASK(" result", SetGestureConfig(hwnd, 0, 2, pairs[id], 12));
                }
            }
            ASK("touch.get.buffer", GetTouchInputInfo((HANDLE)0x1234, 1, NULL, TOUCH_SIZE));
        }
        config[0] = 0;
        config[1] = 0;
        config[2] = 0;
        config[3] = 99;
        ASK("config.two.bad", SetGestureConfig(hwnd, 0, 2, config, 12));
        ASK("config.stray.size", SetGestureConfig((HWND)0x1234, 0, 1, config, 8));
        ASK("config.stray.null", SetGestureConfig((HWND)0x1234, 0, 1, NULL, 12));
        ASK("config.stray.count", SetGestureConfig((HWND)0x1234, 0, 0, config, 12));
        config[0] = 99;
        ASK("config.stray.id", SetGestureConfig((HWND)0x1234, 0, 1, config, 12));
        ASK("config.desktop", SetGestureConfig(GetDesktopWindow(), 0, 1, config + 1, 12));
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
