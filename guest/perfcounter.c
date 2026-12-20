/*
 * 高分解能の時計の縦断シナリオ (kernel32 の QueryPerformanceFrequency・QueryPerformanceCounter)。
 * 実ゲームの体験版の多く (Softpal・BGI・FVP・NeXAS・Unity ほか) は C のランタイムの起動 (セキュリティの
 * クッキー) や時の計りでこの二つを最初に呼ぶ。
 *
 * 実行ごとに変わる値は書かず、次の性質だけを書く:
 * - 二つとも TRUE を返し、最後のエラーを変えないか。
 * - 周波数の値 (上位と下位の 32 ビット)。
 * - 続けて 1000 回読んで、値が減ることがあるか。
 * - Sleep(100) の前後で増えた数を周波数のミリ秒で割り、80 から 1000 ミリ秒の間か。同じ間の GetTickCount の
 *   増え方との差が 32 ミリ秒以内か。
 * - 揃っていない番地 (4 の倍数 + 1) にも書くか (前後の番兵のバイトを変えないか)。
 * - NULL を渡したときの例外 (番号・読み書きの別・番地) と、そのときの戻り値は見えない (例外で抜ける) こと。
 *
 * 64 ビットの割り算は C のランタイムに頼るので使わず、増えた数は下位の 32 ビットの差で数える (100 ミリ秒は
 * 2^32 に届かない)。
 */
#include "sehseen.h"

typedef struct {
    DWORD low;
    DWORD high;
} Large;

IMPORT BOOL WINAPI QueryPerformanceFrequency(Large *frequency);
IMPORT BOOL WINAPI QueryPerformanceCounter(Large *count);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD millis);

#define MARK 1234u
#define READS 1000u

/* 例外が起きたか、その番号と引数 (読み書きの別、番地)。 */
static DWORD faulted, fault_code, fault_kind, fault_addr;
static Large *volatile target;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    faulted = 1;
    fault_code = record->code;
    fault_kind = record->params > 0 ? record->info[0] : 0;
    fault_addr = record->params > 1 ? record->info[1] : 0xFFFFFFFFu;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static DWORD returned;

static void null_counter(void) {
    returned = (DWORD)QueryPerformanceCounter(target);
}

static void null_frequency(void) {
    returned = (DWORD)QueryPerformanceFrequency(target);
}

/* body を例外のハンドラの下で呼び、例外を書く。 */
static void faults(const char *name, void (*body)(void)) {
    Registration frame;
    faulted = 0;
    fault_code = 0;
    fault_kind = 0;
    fault_addr = 0;
    returned = 0xAAAAAAAAu;
    target = NULL;
    DWORD escaped = attempt(&frame, on_fault, body);
    put(name);
    put(" escaped=");
    put_hex(escaped);
    put(" faulted=");
    put_hex(faulted);
    put(" code=");
    put_hex(fault_code);
    put(" kind=");
    put_hex(fault_kind);
    put(" addr=");
    put_hex(fault_addr);
    put(" returned_untouched=");
    put_hex(returned == 0xAAAAAAAAu ? 1u : 0u);
    put("\r\n");
}

void entry(void) {
    Large frequency = {0xCCCCCCCCu, 0xCCCCCCCCu};
    Large first = {0, 0};
    Large before;
    Large after;
    DWORD decreases = 0;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("perfcounter: start\r\n");

    SetLastError(MARK);
    line("frequency.ret", (DWORD)QueryPerformanceFrequency(&frequency));
    line("frequency.error", GetLastError());
    line("frequency.low", frequency.low);
    line("frequency.high", frequency.high);

    SetLastError(MARK);
    line("counter.ret", (DWORD)QueryPerformanceCounter(&first));
    line("counter.error", GetLastError());
    line("counter.nonzero", (first.low | first.high) != 0 ? 1u : 0u);

    before = first;
    for (i = 0; i < READS; i++) {
        QueryPerformanceCounter(&after);
        if (after.high < before.high || (after.high == before.high && after.low < before.low)) {
            decreases++;
        }
        before = after;
    }
    line("reads.decreases", decreases);

    {
        DWORD per_milli = frequency.low / 1000u;
        DWORD tick_before;
        DWORD tick_after;
        DWORD millis;
        DWORD ticks;
        DWORD apart;
        QueryPerformanceCounter(&before);
        tick_before = GetTickCount();
        Sleep(100);
        QueryPerformanceCounter(&after);
        tick_after = GetTickCount();
        millis = per_milli == 0 ? 0 : (after.low - before.low) / per_milli;
        ticks = tick_after - tick_before;
        apart = millis > ticks ? millis - ticks : ticks - millis;
        line("sleep.in_range", millis >= 80u && millis <= 1000u ? 1u : 0u);
        line("sleep.near_tick", apart <= 32u ? 1u : 0u);
    }

    {
        unsigned char bytes[16];
        Large *odd = (Large *)(void *)(bytes + 5);
        for (i = 0; i < 16; i++) {
            bytes[i] = 0x5A;
        }
        line("odd.ret", (DWORD)QueryPerformanceCounter(odd));
        line("odd.guards", bytes[4] == 0x5A && bytes[13] == 0x5A ? 1u : 0u);
        line("odd.written", (bytes[5] != 0x5A || bytes[6] != 0x5A || bytes[7] != 0x5A || bytes[8] != 0x5A) ? 1u : 0u);
        for (i = 0; i < 16; i++) {
            bytes[i] = 0x5A;
        }
        line("odd.frequency.ret", (DWORD)QueryPerformanceFrequency(odd));
        line("odd.frequency.same", odd->low == frequency.low && odd->high == frequency.high ? 1u : 0u);
    }

    faults("null.counter", null_counter);
    faults("null.frequency", null_frequency);

    put("perfcounter: end\r\n");
    ExitProcess(42);
}
