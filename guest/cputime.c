/*
 * 計算したスレッドの CPU の時間 (kernel32 の GetThreadTimes・GetProcessTimes・GetSystemTimes)。
 *
 * - 計算を続けると利用者の時間が増え、割り込みの間隔 (15.625 ミリ秒) の倍数か。
 * - 眠っていたスレッドの時間は増えず、終わっても残る。プロセスの時間は全てのスレッドの和か。
 * - システムの時間も間隔の倍数で、空きは核の時間に含まれるか。
 *
 * 時間の値は実行ごとに違うので、関係だけを書く。
 */
#include "out.h"

typedef struct {
    DWORD low;
    DWORD high;
} TIMES;

IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT BOOL WINAPI GetProcessTimes(HANDLE process, TIMES *created, TIMES *exited, TIMES *kernel, TIMES *user);
IMPORT BOOL WINAPI GetThreadTimes(HANDLE thread, TIMES *created, TIMES *exited, TIMES *kernel, TIMES *user);
IMPORT BOOL WINAPI GetSystemTimes(TIMES *idle, TIMES *kernel, TIMES *user);

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define TICK 156250u
/* 増えるのを待つ長さの上限 (ミリ秒)。 */
#define LONGEST 4000u

static TIMES created;
static TIMES exited;
static TIMES kernel;
static TIMES user;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void newline(void) {
    put("\r\n");
}

/* 呼んだスレッドの利用者の時間が増えるまで計算して、増えたかを返す (二つのスレッドが同時に呼ぶので、時間は自分のスタックに受ける)。 */
static DWORD compute(void) {
    TIMES spans[4];
    DWORD start = GetTickCount();
    DWORD first;
    GetThreadTimes(GetCurrentThread(), &spans[0], &spans[1], &spans[2], &spans[3]);
    first = spans[3].low;
    do {
        DWORD turn = GetTickCount();
        while (GetTickCount() == turn) {
        }
        GetThreadTimes(GetCurrentThread(), &spans[0], &spans[1], &spans[2], &spans[3]);
    } while (spans[3].low == first && GetTickCount() - start < LONGEST);
    return spans[3].low != first;
}

/* 64 ビットの時間を、間隔の約数 1250 で割った余り (2 の 32 乗を 1250 で割った余りは 1046)。 */
static DWORD part(const TIMES *times) {
    return (times->high % 1250u * 1046u + times->low % 1250u) % 1250u;
}

static DWORD WINAPI sleeper(LPVOID argument) {
    (void)argument;
    Sleep(40);
    return 0;
}

static DWORD WINAPI worker(LPVOID argument) {
    (void)argument;
    return compute();
}

void entry(void) {
    HANDLE threads[2];
    DWORD whole;
    DWORD sum;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cputime: start\r\n");
    put_value("own grows", compute());
    GetThreadTimes(GetCurrentThread(), &created, &exited, &kernel, &user);
    put_value(" user_remainder", user.low % TICK);
    put_value(" kernel_remainder", kernel.low % TICK);
    newline();
    sum = user.low + kernel.low;
    threads[0] = CreateThread(NULL, 0, sleeper, NULL, 0, NULL);
    threads[1] = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    for (i = 0; i < 2; i++) {
        WaitForSingleObject(threads[i], INFINITE);
        GetThreadTimes(threads[i], &created, &exited, &kernel, &user);
        /* 眠るだけのスレッドも、目を覚ます間に時計が進めば一目盛りになる。 */
        put_value(i == 0 ? "sleeper used" : "worker used", user.low + kernel.low > (i == 0 ? TICK : 0));
        put_value(" remainder", (user.low % TICK) | (kernel.low % TICK));
        put_value(" exited", exited.high != 0);
        newline();
        sum += user.low + kernel.low;
        CloseHandle(threads[i]);
    }
    GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user);
    whole = user.low + kernel.low;
    put_value("process at_least_sum", whole >= sum);
    put_value(" remainder", (user.low % TICK) | (kernel.low % TICK));
    newline();
    GetSystemTimes(&created, &kernel, &user);
    put_value("system remainder", part(&created) | part(&kernel) | part(&user));
    put_value(" idle_within_kernel", created.high < kernel.high || (created.high == kernel.high && created.low <= kernel.low));
    newline();
    put("cputime: end\r\n");
    ExitProcess(42);
}
