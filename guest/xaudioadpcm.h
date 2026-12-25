/*
 * XAudio2 (2.9) の Microsoft ADPCM の声の場面と、形式とバッファの受け付け方。xaudioadpcm (混ぜた後の標本を取り出す) と
 * xaudioadplay (sake で鳴らす) が使う。
 */
#ifndef SAKE_GUEST_XAUDIOADPCM_H
#define SAKE_GUEST_XAUDIOADPCM_H

#include "xaudiomix.h"

#pragma pack(push, 1)
typedef struct { WAVE base; WORD block, count; short pairs[14]; } ADPCM;
#pragma pack(pop)

static ADPCM *adpcm(WORD channels, WORD align) {
    static const short standard[14] = {256, 0, 512, -256, 0, 0, 192, 64, 240, 0, 460, -208, 392, -232};
    static ADPCM wave;
    DWORD i;
    wave.base.tag = 2;
    wave.base.channels = channels;
    wave.base.rate = 48000;
    wave.base.align = align;
    wave.base.bits = 4;
    wave.base.extra = 32;
    wave.block = (WORD)((align - 7 * channels) * 2 / channels + 2);
    wave.base.average = 48000u * align / wave.block;
    wave.count = 7;
    for (i = 0; i < 14; i++) {
        wave.pairs[i] = standard[i];
    }
    return &wave;
}
static inline void tried(const char *name, ADPCM *wave) {
    Object *voice = NULL;
    DWORD hr = (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&voice, (DWORD)wave, 0, 0x40000000, 0, 0, 0);
    value(name, hr);
    put("\r\n");
    destroy(&voice);
}
/* 雑音を、頭の係数の番号が表の中にあるブロックの列にする。 */
static void blocks(WORD channels, WORD align) {
    DWORD at, k;
    fill(NOISE, 1, 16);
    for (at = 0; at + align <= 60000; at += align) {
        for (k = 0; k < channels; k++) {
            pcm[at + k] = (BYTE)((at / align + k) % 7);
        }
    }
}
static DWORD given(Object *voice, DWORD flags, DWORD bytes, DWORD begin_at, DWORD length, DWORD loop_begin, DWORD loop_length, DWORD loops) {
    BUFFER buffer;
    buffer.flags = flags;
    buffer.bytes = bytes;
    buffer.data = pcm;
    buffer.begin = begin_at;
    buffer.length = length;
    buffer.loop_begin = loop_begin;
    buffer.loop_length = loop_length;
    buffer.loops = loops;
    buffer.context = NULL;
    return (DWORD)CALL(voice, 21, F2)(voice, (DWORD)&buffer, 0);
}
static inline void submits(void) {
    static const DWORD cases[][6] = {
        {700, 0, 0, 0, 0, 0}, {699, 0, 0, 0, 0, 0}, {701, 0, 0, 0, 0, 0}, {35, 0, 0, 0, 0, 0}, {700, 128, 0, 0, 0, 0}, {700, 64, 0, 0, 0, 0},
        {700, 0, 128, 0, 0, 0}, {700, 0, 100, 0, 0, 0}, {700, 128, 128, 0, 0, 0}, {700, 0, 1280, 0, 0, 0}, {700, 0, 1408, 0, 0, 0},
        {700, 0, 0, 128, 128, 1}, {700, 0, 0, 100, 128, 1}, {700, 0, 0, 128, 100, 1}, {700, 0, 0, 0, 0, 1}};
    ADPCM *wave = adpcm(1, 70);
    Object *voice = NULL;
    DWORD i;
    blocks(1, 70);
    CALL(engine, 5, F7)(engine, (DWORD)&voice, (DWORD)wave, 0, 0x40000000, 0, 0, 0);
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        value("submit", given(voice, 0x40, cases[i][0], cases[i][1], cases[i][2], cases[i][3], cases[i][4], cases[i][5]));
        put("\r\n");
    }
    destroy(&voice);
}
static void adpcm_voice(WORD channels, WORD align) {
    ADPCM *wave = adpcm(channels, align);
    blocks(channels, align);
    CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)wave, 0, 0x40000000, (DWORD)&voice_callbacks[0], 0, 0);
}
static void adpcm_mono(void) { adpcm_voice(1, 70); }
static void adpcm_stereo(void) { adpcm_voice(2, 140); }
static void adpcm_long(void) { adpcm_voice(1, 262); }
static void whole_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0x40, 70 * 40, 0, 0, 0, 0, 0);
        start(0);
    }
}
static void part_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0x40, 70 * 40, 256, 384, 0, 0, 0);
        given(voices[0], 0x40, 70 * 40, 1280, 0, 0, 0, 0);
        start(0);
    }
}
static void loop_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0x40, 70 * 8, 0, 0, 128, 256, 2);
        start(0);
    }
}
static void wide_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0x40, 140 * 20, 0, 0, 0, 0, 0);
        start(0);
    }
}
static void long_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0x40, 262 * 10, 0, 0, 0, 0, 0);
        start(0);
    }
}
static void short_steps(DWORD at, DWORD count) {
    if (at == 1) {
        given(voices[0], 0x40, 70 * count, 0, 0, 0, 0, 0);
        start(0);
    }
}
static void one_steps(DWORD at) { short_steps(at, 1); }
static void five_steps(DWORD at) { short_steps(at, 5); }
static void eight_steps(DWORD at) { short_steps(at, 8); }
static void twelve_steps(DWORD at) { short_steps(at, 12); }
static void pair_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0, 70 * 5, 0, 0, 0, 0, 0);
        given(voices[0], 0x40, 70 * 3, 0, 0, 0, 0, 0);
        start(0);
    }
}
static void late_given(DWORD at) {
    eight_steps(at);
    if (at == 4) {
        given(voices[0], 0x40, 70 * 6, 0, 0, 0, 0, 0);
    }
}
/* ブロックの頭の番号を 7 から 22 にした、表の後ろの値を係数にする声。 */
static void beyond_made(void) {
    DWORD k;
    adpcm_voice(1, 70);
    for (k = 0; k < 16; k++) {
        pcm[k * 70] = (BYTE)(k + 7);
    }
}
/* 初めの刻み幅が負の声。 */
static void negative_made(void) {
    DWORD at;
    adpcm_voice(1, 70);
    for (at = 0; at + 70 <= 60000; at += 70) {
        pcm[at + 1] = (BYTE)0xD4;
        pcm[at + 2] = (BYTE)0xFE;
    }
}
/* 24000 Hz の、512 標本のブロックの声。 */
static void half_block_made(void) {
    ADPCM *wave = adpcm(1, 262);
    wave->base.rate = 24000;
    wave->base.average = 24000u * 262 / 512;
    blocks(1, 262);
    CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)wave, 0, 0x40000000, (DWORD)&voice_callbacks[0], 0, 0);
}
static void sixteen_steps(DWORD at) { short_steps(at, 16); }
static void half_block_steps(DWORD at) {
    if (at == 1) {
        given(voices[0], 0x40, 262, 0, 0, 0, 0, 0);
        start(0);
    }
}
static const SCENE decoded[] = {
    {"mono", NOISE, 48000, adpcm_mono, whole_steps, NULL, NULL, 0}, {"stereo", NOISE, 48000, adpcm_stereo, wide_steps, NULL, NULL, 0},
    {"long", NOISE, 48000, adpcm_long, long_steps, NULL, NULL, 0}, {"part", NOISE, 48000, adpcm_mono, part_steps, NULL, NULL, 0},
    {"loop", NOISE, 48000, adpcm_mono, loop_steps, NULL, NULL, 0}, {"one", NOISE, 48000, adpcm_mono, one_steps, NULL, NULL, 0},
    {"five", NOISE, 48000, adpcm_mono, five_steps, NULL, NULL, 0}, {"eight", NOISE, 48000, adpcm_mono, eight_steps, NULL, NULL, 0},
    {"twelve", NOISE, 48000, adpcm_mono, twelve_steps, NULL, NULL, 0}, {"pair", NOISE, 48000, adpcm_mono, pair_steps, NULL, NULL, 0},
    {"late", NOISE, 48000, adpcm_mono, late_given, NULL, NULL, 0}, {"beyond", NOISE, 48000, beyond_made, sixteen_steps, NULL, NULL, 0},
    {"negative", NOISE, 48000, negative_made, five_steps, NULL, NULL, 0}, {"halfblock", NOISE, 48000, half_block_made, half_block_steps, NULL, NULL, 0}};
/* 形式とバッファの受け付け方を書く。 */
static inline void checks(void) {
    ADPCM *wave;
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    tried("mono", adpcm(1, 70));
    tried("stereo", adpcm(2, 140));
    tried("align256", adpcm(1, 256));
    tried("align23", adpcm(1, 23));
    tried("align8", adpcm(1, 8));
    wave = adpcm(1, 70); wave->block = 127; tried("block127", wave);
    wave = adpcm(1, 70); wave->block = 126; tried("block126", wave);
    wave = adpcm(1, 70); wave->base.average = 1; tried("average1", wave);
    wave = adpcm(1, 70); wave->count = 6; tried("count6", wave);
    wave = adpcm(1, 70); wave->pairs[0] = 255; tried("pair", wave);
    wave = adpcm(1, 70); wave->base.extra = 33; tried("extra33", wave);
    wave = adpcm(1, 70); wave->base.extra = 4; tried("extra4", wave);
    wave = adpcm(1, 70); wave->base.bits = 8; tried("bits8", wave);
    wave = adpcm(3, 210); tried("three", wave);
    submits();
    destroy(&master);
}


#endif
