/*
 * 待ちの期限と時計の割り込みの格子 (kernel32 の Sleep・WaitForSingleObject と winmm の timeBeginPeriod)。
 *
 * - Sleep(0) は同じ優先度の実行待ちのスレッドへ譲る (CPU を一つに絞り、別のスレッドが旗を立てるまで
 *   Sleep(0) を回した回数が 2 以下か)。
 * - 既定の分解能では、待ちは時計の割り込み (GetTickCount の 15.625 ミリ秒の格子) で解ける。割り込みの直後に
 *   待ち始めて、解けるまでに GetTickCount が進んだ割り込みの数を書く。割り込みから 8 ミリ秒たってからの
 *   Sleep(10) の割り込みの数も書く (期限を数え始める時刻が、待ち始めた時刻か直前の割り込みの時刻か)。
 * - timeBeginPeriod(1) の間は 1 ミリ秒の格子で解ける (高分解能の時計で測ったミリ秒を書く)。
 *
 * 実機は実行ごとに揺れるので、どれも 5 回測った中央の値を書く。
 * 行: <場合>=<値>。
 */
#include "out.h"

typedef unsigned int UINT;

typedef struct {
    DWORD low;
    DWORD high;
} Large;

IMPORT BOOL WINAPI QueryPerformanceFrequency(Large *frequency);
IMPORT BOOL WINAPI QueryPerformanceCounter(Large *count);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT UINT WINAPI timeBeginPeriod(UINT period);
IMPORT UINT WINAPI timeEndPeriod(UINT period);

#define CREATE_SUSPENDED 0x4u
#define INFINITE 0xFFFFFFFFu
#define REPEATS 5u
#define SPINS_MOST 1000u

static volatile DWORD flag;
static DWORD ticks_per_milli;

static DWORD WINAPI raise_flag(LPVOID parameter) {
    (void)parameter;
    flag = 1;
    return 0;
}

/* 高分解能の時計の下位 32 ビット。 */
static DWORD counter(void) {
    Large now;
    QueryPerformanceCounter(&now);
    return now.low;
}

/* 割り込みの直後まで待ち、その GetTickCount を返す (待ちは割り込みで解ける。回って待つと、命令の時計を
 * 進めないホストでは終わらない)。 */
static DWORD align(void) {
    Sleep(1);
    return GetTickCount();
}

/* 割り込みの直後から `delay` ミリ秒たつまで、1 ミリ秒の分解能で待つ。 */
static void after_interrupt(DWORD delay) {
    if (delay != 0) {
        timeBeginPeriod(1);
        Sleep(delay - 1u);
        timeEndPeriod(1);
    }
}

/* GetTickCount の差を割り込みの数にする (15.625 ミリ秒の四捨五入)。 */
static DWORD interrupts(DWORD millis) {
    return (millis * 8u + 62u) / 125u;
}

/* 5 つの値の中央。 */
static DWORD middle(DWORD *values) {
    DWORD i;
    DWORD j;
    for (i = 0; i < REPEATS; i++) {
        for (j = i + 1u; j < REPEATS; j++) {
            if (values[j] < values[i]) {
                DWORD swap = values[i];
                values[i] = values[j];
                values[j] = swap;
            }
        }
    }
    return values[REPEATS / 2u];
}

/* 割り込みの直後から `delay` ミリ秒たってから Sleep(`millis`) し、解けるまでの割り込みの数。 */
static DWORD sleep_interrupts(DWORD delay, DWORD millis) {
    DWORD values[REPEATS];
    DWORD round;
    for (round = 0; round < REPEATS; round++) {
        DWORD before = align();
        after_interrupt(delay);
        Sleep(millis);
        values[round] = interrupts(GetTickCount() - before);
    }
    return middle(values);
}

/* 割り込みの直後に、知らされないイベントを `millis` ミリ秒待ち、解けるまでの割り込みの数。 */
static DWORD wait_interrupts(HANDLE event, DWORD millis, DWORD *result) {
    DWORD values[REPEATS];
    DWORD round;
    for (round = 0; round < REPEATS; round++) {
        DWORD before = align();
        *result = WaitForSingleObject(event, millis);
        values[round] = interrupts(GetTickCount() - before);
    }
    return middle(values);
}

/* 割り込みの直後から `delay` ミリ秒たってから Sleep(`millis`) し、割り込みの直後から解けるまでの 0.1 ミリ秒の数。 */
static DWORD sleep_tenths(DWORD delay, DWORD millis) {
    DWORD values[REPEATS];
    DWORD round;
    for (round = 0; round < REPEATS; round++) {
        DWORD start;
        align();
        start = counter();
        after_interrupt(delay);
        Sleep(millis);
        values[round] = (counter() - start) * 10u / ticks_per_milli;
    }
    return middle(values);
}

/* Sleep(`millis`) を 20 回続けた 1 回あたりの 0.01 ミリ秒の数。 */
static DWORD sleep_run(DWORD millis) {
    DWORD start;
    DWORD round;
    align();
    start = counter();
    for (round = 0; round < 20u; round++) {
        Sleep(millis);
    }
    return (counter() - start) * 5u / ticks_per_milli;
}

void entry(void) {
    Large frequency;
    HANDLE thread;
    HANDLE event;
    DWORD spins = 0;
    DWORD result = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sleepgrid: start\r\n");
    QueryPerformanceFrequency(&frequency);
    ticks_per_milli = frequency.low / 1000u;

    SetThreadAffinityMask(GetCurrentThread(), 1);
    thread = CreateThread(NULL, 0, raise_flag, NULL, CREATE_SUSPENDED, NULL);
    SetThreadAffinityMask(thread, 1);
    ResumeThread(thread);
    while (!flag && spins < SPINS_MOST) {
        Sleep(0);
        spins++;
    }
    line("sleep0.yields", flag && spins <= 2u);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);

    line("sleep0.interrupts", sleep_interrupts(0, 0));
    line("sleep1.interrupts", sleep_interrupts(0, 1));
    line("sleep15.interrupts", sleep_interrupts(0, 15));
    line("sleep16.interrupts", sleep_interrupts(0, 16));
    line("sleep31.interrupts", sleep_interrupts(0, 31));
    line("sleep32.interrupts", sleep_interrupts(0, 32));
    line("late8.sleep10.interrupts", sleep_interrupts(8, 10));
    line("late8.sleep5.interrupts", sleep_interrupts(8, 5));
    line("sleep1.tenths", sleep_tenths(0, 1));
    line("sleep16.tenths", sleep_tenths(0, 16));
    line("late8.sleep10.tenths", sleep_tenths(8, 10));
    line("sleep1.run", sleep_run(1));
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    line("wait1.interrupts", wait_interrupts(event, 1, &result));
    line("wait1.result", result);
    line("wait16.interrupts", wait_interrupts(event, 16, &result));
    line("wait0.interrupts", wait_interrupts(event, 0, &result));
    line("wait0.result", result);
    CloseHandle(event);

    line("frequency", frequency.low);
    line("period1.begin", timeBeginPeriod(1));
    line("period1.sleep1.tenths", sleep_tenths(0, 1));
    line("period1.sleep2.tenths", sleep_tenths(0, 2));
    line("period1.sleep5.tenths", sleep_tenths(0, 5));
    line("period1.late3.sleep1.tenths", sleep_tenths(3, 1));
    line("period1.sleep1.run", sleep_run(1));
    line("period1.sleep2.run", sleep_run(2));
    line("period1.sleep1.interrupts", sleep_interrupts(0, 1));
    line("period1.end", timeEndPeriod(1));
    line("ended.sleep1.interrupts", sleep_interrupts(0, 1));
    put("sleepgrid: exit\r\n");
    ExitProcess(42);
}
