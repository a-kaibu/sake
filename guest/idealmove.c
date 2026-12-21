/*
 * 割り当てのマスクが望みの CPU を外したときの、次の望みの CPU (kernel32 の SetThreadIdealProcessor・SetThreadAffinityMask)。guest/idealproc.c は
 * 外れる組を三つだけ問う。ここでは、初めの 4 つの CPU の中の望みの CPU と、それを含まない 0 でないマスクの全ての組を、二つのスレッドで問う。
 * 行は、マスクを広げて望みの CPU を決めたときの前のマスクを除く答えと、マスクを狭めた後の望みの CPU。
 */
#include "out.h"

IMPORT DWORD WINAPI SetThreadIdealProcessor(HANDLE thread, DWORD processor);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);

#define CREATE_SUSPENDED 0x4u
#define ALL 0xFu
#define ASK 32u

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    return 9;
}

static void moves(const char *name, HANDLE thread) {
    DWORD ideal;
    DWORD mask;
    for (ideal = 0; ideal < 4; ideal++) {
        for (mask = 1; mask <= ALL; mask++) {
            if ((mask >> ideal) & 1u) {
                continue;
            }
            SetThreadAffinityMask(thread, ALL);
            SetThreadIdealProcessor(thread, ideal);
            SetThreadAffinityMask(thread, mask);
            put(name);
            put(".");
            put_hex(ideal);
            put(".");
            put_hex(mask);
            put("=");
            put_hex(SetThreadIdealProcessor(thread, ASK));
            put("\r\n");
        }
    }
}

void entry(void) {
    HANDLE first;
    HANDLE second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("idealmove: start\r\n");
    first = CreateThread(NULL, 0, worker, NULL, CREATE_SUSPENDED, NULL);
    second = CreateThread(NULL, 0, worker, NULL, CREATE_SUSPENDED, NULL);
    moves("first", first);
    moves("second", second);
    moves("first.again", first);
    ResumeThread(first);
    ResumeThread(second);
    line("first.wait", WaitForSingleObject(first, 0xFFFFFFFFu));
    line("second.wait", WaitForSingleObject(second, 0xFFFFFFFFu));
    put("idealmove: end\r\n");
    ExitProcess(42);
}
