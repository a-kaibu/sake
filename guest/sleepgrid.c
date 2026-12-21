/*
 * 待ちの期限と時計の割り込みの格子 (kernel32 の Sleep・WaitForSingleObject と winmm の timeBeginPeriod)。
 *
 * - Sleep(0) は同じ優先度の実行待ちのスレッドへ譲る (CPU を一つに絞り、別のスレッドが旗を立てるまでの
 *   Sleep(0) の回数が 1000 以下か。回るだけの 1000 回は実行の割り当ての時間に届かないので、譲らなければ
 *   旗は立たない。始まったばかりのスレッドは読み込みの処理で待つので、1 回目で立つとは限らない)。
 * - 既定の分解能では、待ちは時計の割り込み (GetTickCount の 15.625 ミリ秒の格子) で解ける。割り込みの直後に
 *   待ち始めて、解けるまでに GetTickCount が進んだ割り込みの数と、Sleep(1) を 20 回続けた 1 回あたりの
 *   ミリ秒 (四捨五入) を書く。
 * - timeBeginPeriod(1) の間は 1 ミリ秒の格子で解ける (高分解能の時計で測ったミリ秒の四捨五入を書く)。
 *
 * 実機は実行ごとに揺れるので、5 回測った中央の値を書く (sleep1.run は 20 回続けた 10 組の最も短い組)。待ち始めは割り込みの直後でも少し遅れるので、
 * 格子の境目 (15.625 ミリ秒の倍数) の直前 1 ミリ秒以内の長さは測らない (実ホストでは遅れが境目を越える)。
 * timeBeginPeriod(1) の間の続けた Sleep の 1 回あたりは Windows の実行ごとに 2 と 3 に揺れるので書かない
 * (1 回の待ちのミリ秒は period1.sleep*.millis が書く)。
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


/* GetTickCount の差を割り込みの数にする (15.625 ミリ秒の四捨五入)。 */
static DWORD interrupts(DWORD millis) {
    return (millis * 8u + 62u) / 125u;
}

/* 一回の測りの値。実機では揺れるので、line には `middle` の中央の値しか渡せない (型が違い、コンパイルできない)。 */
typedef struct {
    DWORD value;
} Sample;

/* `measure(millis)` を 5 回測った中央の値。 */
static DWORD middle(Sample (*measure)(DWORD), DWORD millis) {
    DWORD values[REPEATS];
    DWORD i;
    DWORD j;
    for (i = 0; i < REPEATS; i++) {
        values[i] = measure(millis).value;
    }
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

/* 割り込みの直後に Sleep(`millis`) し、解けるまでの割り込みの数。 */
static Sample sleep_interrupts(DWORD millis) {
    Sample sample;
    DWORD before = align();
    Sleep(millis);
    sample.value = interrupts(GetTickCount() - before);
    return sample;
}

/* 知らされないイベントと、それを最後に待った結果。 */
static HANDLE event;
static DWORD wait_result;

/* 割り込みの直後に `event` を `millis` ミリ秒待ち、解けるまでの割り込みの数。 */
static Sample wait_interrupts(DWORD millis) {
    Sample sample;
    DWORD before = align();
    wait_result = WaitForSingleObject(event, millis);
    sample.value = interrupts(GetTickCount() - before);
    return sample;
}

/* 割り込みの直後に Sleep(`millis`) し、解けるまでのミリ秒 (四捨五入)。 */
static Sample sleep_millis(DWORD millis) {
    Sample sample;
    DWORD start;
    align();
    start = counter();
    Sleep(millis);
    sample.value = ((counter() - start) * 10u / ticks_per_milli + 5u) / 10u;
    return sample;
}

/* Sleep(`millis`) を 20 回続けた 1 回あたりのミリ秒 (四捨五入)。10 組のうち最も短い組で決める: 混んだ機械では
 * 割り込みの間に起きられず次の割り込みまで延びる回があるが、続けた Sleep が割り込みの数より早く終わることは無いので、
 * 揺れは長い側にしか出ない (細かい割り込みで早く解ければ、最も短い組が必ずそれを示す)。 */
static DWORD shortest_run(DWORD millis) {
    DWORD shortest = 0xFFFFFFFFu;
    DWORD run;
    for (run = 0; run < 10u; run++) {
        DWORD start;
        DWORD taken;
        DWORD round;
        align();
        start = counter();
        for (round = 0; round < 20u; round++) {
            Sleep(millis);
        }
        taken = counter() - start;
        shortest = taken < shortest ? taken : shortest;
    }
    return (shortest * 5u / ticks_per_milli + 50u) / 100u;
}

void entry(void) {
    Large frequency;
    HANDLE thread;
    DWORD spins = 0;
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
    line("sleep0.yields", flag);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);

    line("sleep0.interrupts", middle(sleep_interrupts, 0));
    line("sleep1.interrupts", middle(sleep_interrupts, 1));
    line("sleep14.interrupts", middle(sleep_interrupts, 14));
    line("sleep16.interrupts", middle(sleep_interrupts, 16));
    line("sleep30.interrupts", middle(sleep_interrupts, 30));
    line("sleep32.interrupts", middle(sleep_interrupts, 32));
    line("sleep1.run", shortest_run(1));
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    line("wait1.interrupts", middle(wait_interrupts, 1));
    line("wait1.result", wait_result);
    line("wait16.interrupts", middle(wait_interrupts, 16));
    line("wait0.interrupts", middle(wait_interrupts, 0));
    line("wait0.result", wait_result);
    CloseHandle(event);

    line("period1.begin", timeBeginPeriod(1));
    line("period1.sleep1.millis", middle(sleep_millis, 1));
    line("period1.sleep2.millis", middle(sleep_millis, 2));
    line("period1.sleep5.millis", middle(sleep_millis, 5));
    line("period1.sleep1.interrupts", middle(sleep_interrupts, 1));
    line("period1.end", timeEndPeriod(1));
    line("ended.sleep1.interrupts", middle(sleep_interrupts, 1));
    put("sleepgrid: exit\r\n");
    ExitProcess(42);
}
