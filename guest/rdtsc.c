/*
 * RDTSC と CPUID の拡張の範囲の縦断シナリオ。体験版 (BGI、47d8) は起動で CPUID の拡張の最大の番号 (0x80000000) を
 * 確かめ、1 秒の timeGetTime の間の RDTSC の差でクロックを測る。
 *
 * 刻みの値と周波数は CPU ごとに違うので、実機と sake で同じになる性質だけを書く:
 * - rdtsc.runs: RDTSC が例外を起こさずに続く。
 * - rdtsc.monotonic: 続けて読んだ二つの値が減らない。
 * - rdtsc.sleep: Sleep(50) を挟んだ差が 0 より大きい。
 * - cpuid.ext: 番号 0x80000000 の EAX (拡張の最大の番号) が 0x80000001 以上。
 */
#include "out.h"

IMPORT void WINAPI Sleep(DWORD ms);

static unsigned long long read_tsc(void) {
    DWORD low, high;
    __asm__ volatile("rdtsc" : "=a"(low), "=d"(high));
    return ((unsigned long long)high << 32) | low;
}

void entry(void) {
    unsigned long long a, b, c;
    DWORD eax = 0x80000000u, ebx, ecx, edx;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rdtsc: start\r\n");
    a = read_tsc();
    line("rdtsc.runs", 1);
    b = read_tsc();
    line("rdtsc.monotonic", b >= a);
    Sleep(50);
    c = read_tsc();
    line("rdtsc.sleep", c > b);
    __asm__ volatile("cpuid" : "+a"(eax), "=b"(ebx), "=c"(ecx), "=d"(edx));
    line("cpuid.ext", eax >= 0x80000001u);
    put("rdtsc: exit\r\n");
    ExitProcess(42);
}
