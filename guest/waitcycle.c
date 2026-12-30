/*
 * 周期のある待機可能タイマの縦断シナリオ (kernel32 の SetWaitableTimer の lPeriod)。体験版 35b2 の音の部品 (FMOD) は、自動のタイマを
 * 音の装置の周期で動かして溜まりへ音を足す。
 *
 * - auto・manual・zero・far・once: 答えと最後のエラー (前に 1234 にする)、続けて二度待った答え、取り消した後に待った答え。
 * - negative・negative.none: 負の周期 (タイマと、NULL のハンドル)。
 * - default.*・fine.*: 既定の割り込みの間隔と timeBeginPeriod(1) の間で、20 回続けて待った長さが、808 で測った規則の長さ (引数の
 *   ミリ秒) から 24 ミリ秒より遠くないか。既定の間隔では 15.625 ミリ秒の割り込みごとにしか立たず、平均が周期になる。
 * - late: 合図が何回も過ぎた後に待つと、一回だけすぐ解け、次は次の期限まで待つ。
 * - regrid: 既定の間隔で動かし始めた周期を、timeBeginPeriod(1) の間と timeEndPeriod(1) の後に待った長さ。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateWaitableTimerA(LPVOID security, BOOL manual, LPCSTR name);
IMPORT BOOL WINAPI SetWaitableTimer(HANDLE timer, const LONGLONG *due, LONG period, LPVOID routine, LPVOID argument, BOOL resume);
IMPORT BOOL WINAPI CancelWaitableTimer(HANDLE timer);
IMPORT BOOL WINAPI QueryPerformanceCounter(LONGLONG *count);
IMPORT BOOL WINAPI QueryPerformanceFrequency(LONGLONG *count);
IMPORT DWORD WINAPI timeBeginPeriod(DWORD period);
IMPORT DWORD WINAPI timeEndPeriod(DWORD period);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define COUNT 20
#define NEAR_MS 24u

/* auto と zero は二度目の合図を消費してから取り消す。周期 10 ミリ秒では既定の割り込み
 * (15.625 ミリ秒) ごとに合図が立ち、待ちが解けてから次の割り込みまで遅れると、
 * 取り消しても新しい合図が残る。周期を割り込み 4 回分より長くして余裕を持たせる。 */
#define AUTO_PERIOD_MS 64

static DWORD per_ms;

static DWORD now(void) {
    LONGLONG count;
    QueryPerformanceCounter(&count);
    return (DWORD)count;
}

static void answers(const char *name, HANDLE timer, LONGLONG due, LONG period) {
    BOOL ok;
    DWORD error, first, second;
    /* 取り消し忘れも見つかるように、二度目と取り消した後の待ちの上限を 2 周期以上にする。 */
    DWORD two_periods = period > 0 ? (DWORD)period * 2u : 0;
    SetLastError(1234u);
    ok = SetWaitableTimer(timer, &due, period, NULL, NULL, FALSE);
    error = GetLastError();
    first = WaitForSingleObject(timer, 60);
    second = WaitForSingleObject(timer, two_periods > 60 ? two_periods : 60);
    CancelWaitableTimer(timer);
    put(name);
    line(" ok", (DWORD)ok);
    line("  error", error);
    line("  first", first);
    line("  second", second);
    line("  cancelled", WaitForSingleObject(timer, two_periods > 40 ? two_periods : 40));
}

/* COUNT 回続けて待った長さが、expected ミリ秒に近いか。 */
static void waited(const char *name, HANDLE timer, DWORD expected) {
    DWORD i, begun, spent, away;
    begun = now();
    for (i = 0; i < COUNT; i++) {
        WaitForSingleObject(timer, 5000);
    }
    spent = (now() - begun) / per_ms;
    away = spent > expected ? spent - expected : expected - spent;
    line(name, away <= NEAR_MS);
}

static void run(const char *name, HANDLE timer, LONG period, DWORD expected) {
    LONGLONG due = -10000;
    SetWaitableTimer(timer, &due, period, NULL, NULL, FALSE);
    WaitForSingleObject(timer, 5000);
    waited(name, timer, expected);
    CancelWaitableTimer(timer);
}

void entry(void) {
    HANDLE automatic, manual;
    LONGLONG frequency, due = -10000;
    DWORD begun, spent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waitcycle: start\r\n");
    QueryPerformanceFrequency(&frequency);
    per_ms = (DWORD)frequency / 1000u;
    automatic = CreateWaitableTimerA(NULL, FALSE, NULL);
    manual = CreateWaitableTimerA(NULL, TRUE, NULL);
    answers("auto", automatic, -10000, AUTO_PERIOD_MS);
    answers("manual", manual, -10000, 10);
    answers("zero", automatic, 0, AUTO_PERIOD_MS);
    answers("far", automatic, -100000000LL, 10);
    answers("once", automatic, -10000, 0);
    answers("negative", automatic, -10000, -5);
    SetLastError(1234u);
    line("negative.none", (DWORD)SetWaitableTimer(NULL, &due, -5, NULL, NULL, FALSE));
    line("  error", GetLastError());

    run("default.1", automatic, 1, 312);
    run("default.15", automatic, 15, 312);
    run("default.20", automatic, 20, 400);
    run("default.25", automatic, 25, 500);
    run("default.40", automatic, 40, 800);
    timeBeginPeriod(1);
    run("fine.1", automatic, 1, 20);
    run("fine.10", automatic, 10, 200);
    run("fine.20", automatic, 20, 400);
    timeEndPeriod(1);

    SetWaitableTimer(automatic, &due, 100, NULL, NULL, FALSE);
    Sleep(340);
    line("late.first", WaitForSingleObject(automatic, 0));
    line("late.second", WaitForSingleObject(automatic, 0));
    begun = now();
    line("late.third", WaitForSingleObject(automatic, 5000));
    spent = (now() - begun) / per_ms;
    line("late.soon", spent < 90u);
    CancelWaitableTimer(automatic);

    SetWaitableTimer(automatic, &due, 5, NULL, NULL, FALSE);
    WaitForSingleObject(automatic, 5000);
    waited("regrid.before", automatic, 312);
    timeBeginPeriod(1);
    waited("regrid.fine", automatic, 100);
    timeEndPeriod(1);
    waited("regrid.after", automatic, 312);
    CancelWaitableTimer(automatic);
    line("closed", (DWORD)CloseHandle(automatic));
    put("waitcycle: end\r\n");
    ExitProcess(42);
}
