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
    {0x5d3e9a59u, 0x4b00e9d5u, 0x34ffbda6u, 0x486551ffu}, /* ACDC_POWER_SOURCE */
    {0xa7ad8041u, 0x4caeb45au, 0xcbeea387u, 0xe1a968b4u}, /* BATTERY_PERCENTAGE_REMAINING */
    {0x02731015u, 0x45264510u, 0xa1e5e699u, 0xea1abd7eu}, /* MONITOR_POWER_ON */
    {0x6fe69556u, 0x47a0704au, 0x8dc2248fu, 0x47da6f93u}, /* CONSOLE_DISPLAY_STATE */
    {0x245d8541u, 0x44223943u, 0xa71325b0u, 0xb779f684u}, /* POWERSCHEME_PERSONALITY */
    {0x2b84c20eu, 0x4ddfad23u, 0xff05db93u, 0xa5fc7ebdu}, /* SESSION_DISPLAY_STATUS */
    {0x3c0f4548u, 0x4c4dc03fu, 0x7e23f2b9u, 0x766368deu}, /* SESSION_USER_PRESENCE */
    {0xba3e0f4du, 0x4094b817u, 0x63d5d1a2u, 0xf3a0e679u}, /* LIDSWITCH_STATE_CHANGE */
    {0x98a7f580u, 0x48aa01f7u, 0x35440f9cu, 0xc0e5292cu}, /* SYSTEM_AWAYMODE */
    {0xe00958c0u, 0x4acec213u, 0xccfe77acu, 0xa5ee2eedu}, /* POWER_SAVING_STATUS */
    {0x786e8a1du, 0x4344b427u, 0xe7090792u, 0xa9bedc0bu}, /* GLOBAL_USER_PRESENCE */
};

/* 知らせは届く順が毎回同じでないので、設定ごとに覚えて番号の順に書く。 */
static DWORD told[11];
static DWORD lengths[11];
static DWORD values[11][4];

static LRESULT CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x218 && wparam == 0x8013) {
        const DWORD *setting = (const DWORD *)lparam;
        DWORD index, word;
        for (index = 0; index < 11; index++) {
            if (guids[index][0] == setting[0]) {
                told[index]++;
                lengths[index] = setting[4];
                for (word = 0; word < 4 && word < setting[4] / 4; word++) {
                    values[index][word] = setting[5 + word];
                }
            }
        }
        return 1;
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

static void report(void) {
    DWORD index, word;
    for (index = 0; index < 11; index++) {
        if (told[index]) {
            line("  setting", index);
            line("  count", told[index]);
            line("  length", lengths[index]);
            for (word = 0; word < 4 && word < lengths[index] / 4; word++) {
                line("  data", values[index][word]);
            }
            told[index] = 0;
        }
    }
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
    HANDLE made[11];
    DWORD index;
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("power: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "power";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "power", "p", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, wc.instance, NULL);
    for (index = 0; index < 11; index++) {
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
    report();
    MADE("register.twice", RegisterPowerSettingNotification((HANDLE)window, guids[0], 0));
    Sleep(1000);
    pump();
    report();
    ASK("unregister.twice", UnregisterPowerSettingNotification(last));
    MADE("register.null", RegisterPowerSettingNotification(NULL, guids[0], 0));
    MADE("register.stray", RegisterPowerSettingNotification((HANDLE)0x1234, guids[0], 0));
    MADE("register.flags", RegisterPowerSettingNotification((HANDLE)window, guids[0], 4));
    pump();
    for (index = 0; index < 11; index++) {
        if (made[index]) {
            ASK("unregister", UnregisterPowerSettingNotification(made[index]));
        }
    }
    ASK("unregister.null", UnregisterPowerSettingNotification(NULL));
    put("power: end\r\n");
    ExitProcess(42);
}
