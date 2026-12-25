/*
 * XAudio2 (2.9) の Microsoft ADPCM の、形式とバッファの受け付け方を書き、guest/xaudioadpcm.h の場面を順に鳴らすゲスト。sake の
 * 試験は、ホストへ渡った音を、Windows が混ぜた標本 (guest/xaudioadpcm.golden) と比べる。
 */
#include "xaudioadpcm.h"

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudioadplay: start\r\n");
    CoInitialize(NULL);
    open_engine(0);
    checks();
    for (i = 0; i < sizeof decoded / sizeof decoded[0]; i++) {
        play(&decoded[i], NULL);
        put(decoded[i].name);
        line(" passes", step);
    }
    close_engine();
    put("xaudioadplay: end\r\n");
    ExitProcess(42);
}
