/*
 * XAudio2 (2.9) の声と送りのフィルタを通した後の標本を、主の声に置いた自作の効果 (XAPO) で取り出して書くゲスト。
 *
 * 場面ごとに、鳴り始めた拍の初めの 96 標本と、後の各拍の初めの 8 標本を、番号と左右の単精度のビットで書く。
 */
#include "xaudiocapture.h"
#include "xaudiofmix.h"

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
    put("xaudiofmix: start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < sizeof filtered / sizeof filtered[0]; i++) {
        kept = 0;
        play(&filtered[i], chain);
        put("== ");
        put(filtered[i].name);
        put(" ");
        show();
    }
    close_engine();
    put("xaudiofmix: end\r\n");
    ExitProcess(42);
}
