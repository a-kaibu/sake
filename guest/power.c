/*
 * 電源の設定の知らせ (user32 の RegisterPowerSettingNotification)。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT HANDLE WINAPI RegisterPowerSettingNotification(HANDLE recipient, const DWORD *guid, DWORD flags);
IMPORT BOOL WINAPI UnregisterPowerSettingNotification(HANDLE handle);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234

#define ASK(name, call)                     \
    do {                                    \
        DWORD result_, error_;              \
        SetLastError(MARK);                 \
        result_ = (DWORD)(call);            \
        error_ = GetLastError();            \
        line(name, result_);                \
        line(" error", error_);             \
    } while (0)

/* 成否だけを書くもの (返るハンドルの値は毎回違う)。 */
#define MADE(name, call)                    \
    do {                                    \
        DWORD error_;                       \
        HANDLE made_;                       \
        SetLastError(MARK);                 \
        made_ = (call);                     \
        error_ = GetLastError();            \
        line(name, made_ != NULL);          \
        line(" error", error_);             \
        last = made_;                       \
    } while (0)

static HANDLE last;

static const DWORD guids[][4] = {
    {0x5d3e9a59u, 0x4b00e9d5u, 0x34ffbda6u, 0x48655166u}, /* ACDC_POWER_SOURCE */
    {0xa7ad8041u, 0x4caeb45au, 0xeeeca387u, 0xe1a968b4u}, /* BATTERY_PERCENTAGE_REMAINING */
    {0x02731015u, 0x45264510u, 0xa1e5e699u, 0xea1abd7eu}, /* MONITOR_POWER_ON */
    {0x6fe69556u, 0x47a0704au, 0xd9248a8fu, 0x47da6f93u}, /* CONSOLE_DISPLAY_STATE */
    {0x245d8541u, 0x44223943u, 0xa7842513u, 0xb779f684u}, /* POWERSCHEME_PERSONALITY */
    {0x11111111u, 0x22222222u, 0x33333333u, 0x44444444u},
};

static LRESULT CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x218) {
        const DWORD *setting = (const DWORD *)lparam;
        line("  broadcast", (DWORD)wparam);
        if (wparam == 0x8013) {
            line("  guid", setting[0]);
            line("  length", setting[4]);
            line("  data", setting[4] >= 4 ? setting[5] : 0);
        }
        return 1;
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    HANDLE made[6];
    DWORD index;
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("power: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "power";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "power", "p", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, wc.instance, NULL);
    for (index = 0; index < 6; index++) {
        line("register", index);
        MADE(" made", RegisterPowerSettingNotification((HANDLE)window, guids[index], 0));
        made[index] = last;
    }
    /* 知らせは遅れて届くので、待ってから一度だけ受け取る。 */
    Sleep(3000);
    {
        MSG msg;
        line("posted", PeekMessageA(&msg, NULL, 0x218, 0x218, 0) != 0);
    }
    pump();
    MADE("register.twice", RegisterPowerSettingNotification((HANDLE)window, guids[0], 0));
    Sleep(1000);
    pump();
    ASK("unregister.twice", UnregisterPowerSettingNotification(last));
    MADE("register.null", RegisterPowerSettingNotification(NULL, guids[0], 0));
    MADE("register.stray", RegisterPowerSettingNotification((HANDLE)0x1234, guids[0], 0));
    MADE("register.flags", RegisterPowerSettingNotification((HANDLE)window, guids[0], 4));
    pump();
    for (index = 0; index < 6; index++) {
        if (made[index]) {
            ASK("unregister", UnregisterPowerSettingNotification(made[index]));
        }
    }
    ASK("unregister.null", UnregisterPowerSettingNotification(NULL));
    put("power: end\r\n");
    ExitProcess(42);
}
