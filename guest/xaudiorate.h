#ifndef XAUDIORATE_H
#define XAUDIORATE_H
/*
 * xaudiorate の組のゲストが使う、声の作り方と操作と、標本の書き出し。
 */
#include "xaudiocapture.h"


static inline void source_at(WORD channels, DWORD rate, DWORD bits, UINT flags) {
    WAVE wave;
    DWORD width = bits == 33 ? 32 : bits;
    wave.tag = bits == 32 ? 3 : 1;
    wave.channels = channels;
    wave.rate = rate;
    wave.bits = (WORD)width;
    wave.align = (WORD)(channels * width / 8);
    wave.average = rate * wave.align;
    wave.extra = 0;
    fill(NOISE, channels, bits);
    CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)&wave, flags, 0x41000000, (DWORD)&voice_callbacks[0], 0, 0);
}
static inline void ratio_to(float ratio) { CALL(voices[0], 26, F2)(voices[0], bits_of(ratio), 0); }
static volatile DWORD frame_bytes;
static inline void shaped(WORD channels, DWORD rate, DWORD bits) {
    frame_bytes = channels * (bits == 33 ? 32 : bits) / 8;
    source_at(channels, rate, bits, 0);
}
static inline void corners(void) {
    float levels[8] = {1, 0, 0, 0, 0, 0, 0, 1};
    CALL(voices[0], 16, F5)(voices[0], (DWORD)master, 4, 2, (DWORD)levels, 0);
}
static inline void float_cd(void) { shaped(2, 44100, 32); }
static inline void float_eight(void) { shaped(2, 8000, 32); }
static inline void float_odd(void) { shaped(2, 44100, 32); ratio_to(1.2345f); }
static inline void float_mono(void) { shaped(1, 22050, 32); }
static inline void quad_cd(void) { shaped(4, 44100, 16); corners(); }
static inline void quad_low(void) { shaped(4, 8000, 16); corners(); }
static inline void bytes_cd(void) { shaped(2, 44100, 8); }
static inline void packed_cd(void) { shaped(2, 44100, 24); }
static inline void whole_cd(void) { shaped(2, 44100, 33); }
static inline void mono_cd(void) { shaped(1, 44100, 16); }
static inline void mono_eight(void) { shaped(1, 8000, 16); }
static inline void fast(void) { shaped(2, 200000, 16); }
static inline void triple(void) { shaped(2, 44100, 16); ratio_to(2.7f); }
static inline void crawl(void) { shaped(2, 48000, 16); ratio_to(0.013f); }
static inline void cd(void) { shaped(2, 44100, 16); }
static inline void low(void) { shaped(2, 22050, 16); }
static inline void same(void) { shaped(2, 48000, 16); }
static inline void rate_all_steps(DWORD at) {
    if (at == 1) {
        submit(0, frame_bytes * 15000);
        start(0);
    }
}
static inline void rate_pieces_steps(DWORD at) {
    if (at == 1) {
        submit(0, frame_bytes * 317);
        submit(0, frame_bytes * 100);
        submit(0, frame_bytes * 5);
        submit(0, frame_bytes * 5000);
        start(0);
    }
}
static inline void rate_starved_steps(DWORD at) {
    if (at == 1) {
        submit(0, frame_bytes * 700);
        start(0);
    }
    if (at == 4) {
        submit(0, frame_bytes * 5000);
    }
}
static inline void rate_halted_steps(DWORD at) {
    rate_all_steps(at);
    if (at == 3) {
        CALL(voices[0], 20, F2)(voices[0], 0, 0);
    }
    if (at == 5) {
        start(0);
    }
}
static inline void rate_turned_steps(DWORD at) {
    rate_all_steps(at);
    if (at == 3) {
        ratio_to(0.3f);
    }
    if (at == 5) {
        ratio_to(1.0f);
    }
}

static inline void same_float(void) { shaped(2, 48000, 32); }
static inline void rate_back_half_steps(DWORD at) {
    rate_all_steps(at);
    if (at == 3) {
        ratio_to(0.5f);
    }
    if (at == 5) {
        ratio_to(1.0f);
    }
}
static inline void rate_back_double_steps(DWORD at) {
    rate_all_steps(at);
    if (at == 3) {
        ratio_to(2.0f);
    }
    if (at == 5) {
        ratio_to(1.0f);
    }
}

#define SCENE_OF(name, made, steps) {name, NOISE, 48000, made, steps, NULL, NULL, 0}

static inline void show(void) {
    DWORD quantum = kept / PASSES;
    DWORD i;
    value("frames", kept);
    put("\r\n");
    for (i = quantum; i < kept; i++) {
        DWORD within = i % quantum;
        if (i >= quantum + 96 && within >= 8 && within < quantum - 8 && i % 7 != 0) {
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

/* 場面を順に鳴らして書く。name はゲストの名前。 */
static inline void rate_run(const char *name, const SCENE *scenes, DWORD count) {

    DWORD i;
    CHAIN *chain = capture_chain();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < count; i++) {
        kept = 0;
        play(&scenes[i], chain);
        put("== ");
        put(scenes[i].name);
        put(" ");
        show();
    }
    close_engine();
    put(name);
    put(": end\r\n");
}
#endif
