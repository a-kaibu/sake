/* XAudio2 の主の声がある間だけ、時計の割り込みの間隔が 1 ミリ秒になるかを、Sleep(1) の長さで確かめる。
 * 12 回の全てが 5 ミリ秒より短ければ fine、一つでも 5 ミリ秒以上なら coarse と書く。 */
#include "xaudio.h"
IMPORT LONG WINAPI XAudio2Create(void **engine, UINT flags, UINT processor);
typedef struct { DWORD low; LONG high; } COUNT;
IMPORT int WINAPI QueryPerformanceCounter(COUNT *count);
IMPORT int WINAPI QueryPerformanceFrequency(COUNT *count);
static void naps(const char *name) {
    COUNT before, after, rate;
    UINT i, slow = 0;
    QueryPerformanceFrequency(&rate);
    put(name);
    Sleep(1);
    for (i = 0; i < 12; i++) {
        QueryPerformanceCounter(&before);
        Sleep(1);
        QueryPerformanceCounter(&after);
        slow += after.low - before.low >= rate.low / 200;
    }
    put(slow ? " coarse\r\n" : " fine\r\n");
}
void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    naps("bare");
    CoInitialize(NULL);
    naps("com");
    XAudio2Create((void **)&engine, 0, 1);
    naps("engine");
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    naps("master");
    CALL(engine, 9, F0)(engine);
    Sleep(50);
    naps("halted");
    CALL(engine, 8, F0)(engine);
    Sleep(50);
    naps("resumed");
    CALL(master, 18, F0)(master);
    naps("unmastered");
    CALL(engine, 2, F0)(engine);
    naps("released");
    ExitProcess(42);
}
