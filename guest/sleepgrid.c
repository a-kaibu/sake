/*
 * 待ちの期限と時計の割り込みの格子 (kernel32 の Sleep・WaitForSingleObject と winmm の timeBeginPeriod)。
 *
 * - Sleep(0) は同じ優先度の実行待ちのスレッドへ譲る (CPU を一つに絞り、別のスレッドが旗を立てるまでの
 *   Sleep(0) の回数が 1000 以下か。回るだけの 1000 回は実行の割り当ての時間に届かないので、譲らなければ
 *   旗は立たない。始まったばかりのスレッドは読み込みの処理で待つので、1 回目で立つとは限らない)。
 * - 既定の分解能では、待ちは時計の割り込み (GetTickCount の 15.625 ミリ秒の格子) で解ける。割り込みの直後に
 *   待ち始めて、解けるまでに GetTickCount が進んだ割り込みの数を書く (sleep1.run は揃え直さずに続けた Sleep(1)
 *   の 1 回が進めた数)。
 * - timeBeginPeriod(1) の間は 1 ミリ秒の格子で解ける (高分解能の時計で測ったミリ秒の四捨五入を書く)。
 *
 * 実機は実行ごとに揺れるので、15 回 (sleep1.run と period1.sleep*.millis は 101 回) 測った中央の値を書く。待ち始めは割り込みの直後でも少し遅れるので、
 * 格子の境目 (15.625 ミリ秒の倍数) の直前 1 ミリ秒以内の長さは測らない (実ホストでは遅れが境目を越える)。
 * 境目を少し越えた長さも測らない。割り込みの間隔は実行機で揺れ、32 ミリ秒 (2 回の割り込みの 0.75 ミリ秒後) は
 * 3 ではなく 2 になる回があった (2026-12-27 の windows-2025)。23 と 39 は境目の間の中ほどに置いた長さ。
 * 1 ミリ秒の格子では、揃える Sleep から起きるのが半ミリ秒遅れただけで値が一つ小さくなる。windows-2025 で 101 回ずつ
 * 測ると 0〜17% がそうなり、5 回の中央の値は 20 組に 0〜3 組が外れた (101 回の中央の値は一度も外れない)。
 * 既定の格子も、混んだ windows-2025 では 5 回の中央の値が一つ大きくなった (wait1、2026-12-24)。測る間に他のプロセスが割り込みを細かくすると
 * 待ちが早く解け、一つ小さくなる (sleep32、同じ日)。そこで 15 回測り、前後の格子が既定の間隔の測りだけを使う。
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
#define REPEATS 15u
/* 既定の間隔の測りを待つ回数の上限。 */
#define ATTEMPTS 1000u
#define RUN 101u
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

/* 1 ミリ秒の格子の一回の測りの値。揺れが値の一つ分に近いので、`middle` (15 回) には渡せない (型が違い、コンパイルできない)。 */
typedef struct {
    DWORD millis;
} FineSample;

/* `values` の先頭の `count` 個の中央の値 (並べ替える)。 */
static DWORD middle_value(DWORD *values, DWORD count) {
    DWORD i;
    DWORD j;
    for (i = 0; i < count; i++) {
        for (j = i + 1u; j < count; j++) {
            if (values[j] < values[i]) {
                DWORD swap = values[i];
                values[i] = values[j];
                values[j] = swap;
            }
        }
    }
    return values[count / 2u];
}

/* `measure(millis)` を `count` 回 (RUN 回まで) 続けて測った中央の値。 */
static DWORD middle_of(Sample (*measure)(DWORD), DWORD millis, DWORD count) {
    DWORD values[RUN];
    DWORD i;
    for (i = 0; i < count; i++) {
        values[i] = measure(millis).value;
    }
    return middle_value(values, count);
}

/* `measure(millis)` を 15 回測った中央の値。 */
static DWORD middle(Sample (*measure)(DWORD), DWORD millis) {
    return middle_of(measure, millis, REPEATS);
}

/* 割り込みが既定の間隔か: 割り込みの直後の Sleep(1) は次の割り込みまで、既定なら 15.625 ミリ秒かかる。細かければ 1、2 ミリ秒で解ける。 */
static int coarse(void) {
    DWORD start;
    align();
    start = counter();
    Sleep(1);
    return (counter() - start) / ticks_per_milli >= 10u;
}

/* 前後の割り込みが既定の間隔だった `measure(millis)` を 15 回測った中央の値。 */
static DWORD middle_coarse(Sample (*measure)(DWORD), DWORD millis) {
    DWORD values[REPEATS];
    DWORD attempts;
    DWORD count = 0;
    int before = coarse();
    for (attempts = 0; attempts < ATTEMPTS && count < REPEATS; attempts++) {
        DWORD value = measure(millis).value;
        int after = coarse();
        if (before && after) {
            values[count++] = value;
        }
        before = after;
    }
    return count < REPEATS ? INFINITE : middle_value(values, REPEATS);
}

/* 1 ミリ秒の格子の `measure(millis)` を 101 回測った中央の値。 */
static DWORD middle_fine(FineSample (*measure)(DWORD), DWORD millis) {
    DWORD values[RUN];
    DWORD i;
    for (i = 0; i < RUN; i++) {
        values[i] = measure(millis).millis;
    }
    return middle_value(values, RUN);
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
static FineSample sleep_millis(DWORD millis) {
    FineSample sample;
    DWORD start;
    align();
    start = counter();
    Sleep(millis);
    sample.millis = ((counter() - start) * 10u / ticks_per_milli + 5u) / 10u;
    return sample;
}

/* 揃え直さずに Sleep(`millis`) し、解けるまでの割り込みの数。続けて測ると前の Sleep が解けた所から待ち始める。
 * 実機では、混んで次の割り込みまで延びる回も、他のプロセスが割り込みを細かくした間に早く解ける回もあるので、
 * 合計や最も短い組ではなく、1 回ずつの中央の値で決める。 */
static Sample next_interrupts(DWORD millis) {
    Sample sample;
    DWORD before = GetTickCount();
    Sleep(millis);
    sample.value = interrupts(GetTickCount() - before);
    return sample;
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

    line("sleep0.interrupts", middle_coarse(sleep_interrupts, 0));
    line("sleep1.interrupts", middle_coarse(sleep_interrupts, 1));
    line("sleep14.interrupts", middle_coarse(sleep_interrupts, 14));
    line("sleep23.interrupts", middle_coarse(sleep_interrupts, 23));
    line("sleep30.interrupts", middle_coarse(sleep_interrupts, 30));
    line("sleep39.interrupts", middle_coarse(sleep_interrupts, 39));
    line("sleep1.run.interrupts", middle_of(next_interrupts, 1, RUN));
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    line("wait1.interrupts", middle_coarse(wait_interrupts, 1));
    line("wait1.result", wait_result);
    line("wait23.interrupts", middle_coarse(wait_interrupts, 23));
    line("wait0.interrupts", middle_coarse(wait_interrupts, 0));
    line("wait0.result", wait_result);
    CloseHandle(event);

    line("period1.begin", timeBeginPeriod(1));
    line("period1.sleep1.millis", middle_fine(sleep_millis, 1));
    line("period1.sleep2.millis", middle_fine(sleep_millis, 2));
    line("period1.sleep5.millis", middle_fine(sleep_millis, 5));
    line("period1.sleep1.interrupts", middle(sleep_interrupts, 1));
    line("period1.end", timeEndPeriod(1));
    line("ended.sleep1.interrupts", middle_coarse(sleep_interrupts, 1));
    put("sleepgrid: exit\r\n");
    ExitProcess(42);
}
