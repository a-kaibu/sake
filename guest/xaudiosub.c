/*
 * XAudio2 (2.9) の混ぜる声のフィルタを通した後の標本を、主の声に置いた自作の効果 (XAPO) で取り出して書くゲスト。
 */
#include "xaudiocapture.h"
#include "xaudiosub.h"

static void show(void) {
    DWORD quantum = kept / PASSES;
    DWORD i;
    value("frames", kept);
    put("\r\n");
    for (i = quantum; i < kept; i++) {
        DWORD within = i % quantum;
        if (i >= quantum + 96 && within >= 8 && (i < quantum + 592 || i >= quantum + 640) && (i < quantum + 940 || i >= quantum + 1000)) {
            continue;
        }
        put_hex(i - quantum);
        put(" ");
        put_hex(bits_of(heard[2 * i]));
        put(" ");
        put_hex(bits_of(heard[2 * i + 1]));
        put("\r\n");
    }
}

void entry(void) {
    DWORD i;
    CHAIN *chain = capture_chain();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiosub: start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < sizeof buses / sizeof buses[0]; i++) {
        kept = 0;
        play(&buses[i], chain);
        put("== ");
        put(buses[i].name);
        put(" ");
        show();
    }
    close_engine();
    put("xaudiosub: end\r\n");
    ExitProcess(42);
}
