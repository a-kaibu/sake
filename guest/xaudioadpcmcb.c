/*
 * XAudio2 (2.9) の Microsoft ADPCM の声の知らせの順と、拍ごとの必要なバイト数・待つバッファの数・消費した標本の数を確かめるゲスト。
 * 行の読み方は guest/xaudiopass.h。
 */
#include "xaudiopass.h"

#pragma pack(push, 1)
typedef struct { WAVE base; WORD block, count; short pairs[14]; } ADPCM;
#pragma pack(pop)

/* 1 チャンネル、1 ブロック 70 バイトで 128 標本。 */
static void adpcm_voice(DWORD voice, DWORD rate) {
    static const short standard[14] = {256, 0, 512, -256, 0, 0, 192, 64, 240, 0, 460, -208, 392, -232};
    static ADPCM wave;
    DWORD i;
    wave.base.tag = 2;
    wave.base.channels = 1;
    wave.base.rate = rate;
    wave.base.align = 70;
    wave.base.bits = 4;
    wave.base.extra = 32;
    wave.block = 128;
    wave.base.average = rate * 70 / 128;
    wave.count = 7;
    for (i = 0; i < 14; i++) {
        wave.pairs[i] = standard[i];
    }
    CALL(engine, 5, F7)(engine, (DWORD)&voices[voice], (DWORD)&wave, 0, 0x41000000, (DWORD)&callbacks[voice], 0, 0);
}

static void eight_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0x40, 70 * 8, 0, 0, 0, 0, 0, 1);
        start(0);
    }
}
static void queued_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 70 * 5, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 70 * 1, 0, 0, 0, 0, 0, 2);
        submit(0, 0, 70 * 1, 0, 0, 0, 0, 0, 3);
        submit(0, 0, 70 * 9, 0, 0, 0, 0, 0, 4);
        submit(0, 0x40, 70 * 3, 0, 0, 0, 0, 0, 5);
        start(0);
    }
}
static void part_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 70 * 40, 256, 384, 0, 0, 0, 1);
        submit(0, 0, 70 * 10, 1152, 0, 0, 0, 0, 2);
        start(0);
    }
}
static void loop_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 70 * 8, 0, 0, 128, 256, 3, 1);
        submit(0, 0x40, 70 * 2, 0, 0, 0, 0, 0, 2);
        start(0);
    }
}
static void late_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 70 * 8, 0, 0, 0, 0, 0, 1);
        start(0);
    }
    if (at == 5) {
        submit(0, 0, 70 * 1, 0, 0, 0, 0, 0, 2);
    }
    if (at == 8) {
        submit(0, 0x40, 70 * 6, 0, 0, 0, 0, 0, 3);
    }
}
static void stop_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 70 * 40, 0, 0, 0, 0, 0, 1);
        start(0);
    }
    if (at == 3) {
        stop(0, 0);
    }
    if (at == 5) {
        start(0);
    }
    if (at == 7) {
        stop(0, 0);
        flush(0);
        submit(0, 0, 70 * 2, 0, 0, 0, 0, 0, 2);
        start(0);
    }
}
static void asked_steps(DWORD at) {
    look(0);
    eight_steps(at);
}

void entry(void) {
    static const struct { const char *name; void (*steps)(DWORD); DWORD rate; } scenes[] = {
        {"eight", eight_steps, 48000}, {"queued", queued_steps, 48000}, {"part", part_steps, 48000}, {"loop", loop_steps, 48000},
        {"late", late_steps, 48000}, {"stop", stop_steps, 48000}, {"half", eight_steps, 24000}, {"cd", queued_steps, 44100},
        {"look", asked_steps, 48000}};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudioadpcmcb: start\r\n");
    CoInitialize(NULL);
    XAudio2Create((void **)&engine, 0, 1);
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    for (i = 0; i < sizeof scenes / sizeof scenes[0]; i++) {
        adpcm_voice(0, scenes[i].rate);
        run(scenes[i].name, scenes[i].steps, NULL, 12);
    }
    put("xaudioadpcmcb: end\r\n");
    ExitProcess(42);
}
