/*
 * XAudio2 (2.9) の Microsoft ADPCM の声を混ぜた後の標本を、主の声に置いた自作の効果で取り出して書くゲスト。sake の試験は、
 * xaudioadplay がホストへ渡す音を、この標本 (guest/xaudioadpcm.golden) と比べる。
 *
 * 場面ごとに、鳴り始めた拍から、7 標本ごとと、ブロックと拍の区切りの近くの標本を、番号と左右の単精度のビットで書く。
 */
#include "xaudiocapture.h"
#include "xaudioadpcm.h"

static void show(void) {
    DWORD quantum = kept / PASSES;
    DWORD i;
    value("frames", kept);
    put("\r\n");
    for (i = quantum; i < kept && i < quantum + 2400; i++) {
        DWORD at = i - quantum;
        if (at % 7 != 0 && (at & 127) >= 2 && at % quantum >= 2) {
            continue;
        }
        put_hex(at);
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
    put("xaudioadpcm: start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < sizeof decoded / sizeof decoded[0]; i++) {
        kept = 0;
        play(&decoded[i], chain);
        put("== ");
        put(decoded[i].name);
        put(" ");
        show();
    }
    close_engine();
    put("xaudioadpcm: end\r\n");
    ExitProcess(42);
}
