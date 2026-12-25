/*
 * XAudio2 (2.9) の声と送りのフィルタの場面。xaudiofmix は主の声の後の標本を取り出し、xaudiofilter は鳴らすだけにする。
 */
#ifndef SAKE_GUEST_XAUDIOFMIX_H
#define SAKE_GUEST_XAUDIOFMIX_H

#include "xaudiomix.h"

/* 旗 XAUDIO2_VOICE_USEFILTER と XAUDIO2_SEND_USEFILTER。 */
#define VOICE_FILTERED 8
#define SEND_FILTERED 0x80

static inline void source_with(WORD channels, DWORD bits, UINT flags, const SENDS *sends) {
    WAVE wave;
    wave.tag = bits == 32 ? 3 : 1;
    wave.channels = channels;
    wave.rate = 48000;
    wave.bits = (WORD)bits;
    wave.align = (WORD)(channels * bits / 8);
    wave.average = 48000 * wave.align;
    wave.extra = 0;
    CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)&wave, flags, 0x40000000, (DWORD)&voice_callbacks[0], (DWORD)sends, 0);
}
static void shape(Object *voice, UINT kind, float frequency, float damping) {
    FILTER filter;
    filter.kind = kind;
    filter.frequency = frequency;
    filter.one_over_q = damping;
    CALL(voice, 8, F2)(voice, (DWORD)&filter, 0);
}
static void shaped(WORD channels, UINT kind, float frequency, float damping) {
    fill(NOISE, channels, 16);
    source_with(channels, 16, VOICE_FILTERED, NULL);
    shape(voices[0], kind, frequency, damping);
}

static void untouched_filtered(void) { fill(NOISE, 2, 16); source_with(2, 16, VOICE_FILTERED, NULL); }
static void low_one_filtered(void) { shaped(2, 0, 1.0f, 1.0f); }
static void low_filtered(void) { shaped(2, 0, 0.125f, 1.41421356f); }
static void band_filtered(void) { shaped(2, 1, 0.125f, 1.0f); }
static void high_filtered(void) { shaped(2, 2, 0.125f, 1.0f); }
static void notch_filtered(void) { shaped(2, 3, 0.125f, 1.0f); }
static void pole_low_filtered(void) { shaped(2, 4, 0.125f, 1.0f); }
static void pole_high_filtered(void) { shaped(2, 5, 0.125f, 1.0f); }
static void slow_filtered(void) { shaped(2, 0, 0.001f, 1.5f); }
static void sharp_filtered(void) { shaped(2, 0, 0.7f, 0.1f); }
static void mono_filtered(void) { shaped(1, 0, 0.125f, 1.0f); }
static void quiet_filtered(void) { shaped(2, 0, 0.125f, 1.0f); loud(voices[0], 0.333f); }
static void floats_filtered(void) { fill(NOISE, 2, 32); source_with(2, 32, VOICE_FILTERED, NULL); shape(voices[0], 0, 0.3f, 0.7f); }
static void sent_filtered(void) {
    SEND send;
    SENDS list;
    FILTER filter = {0, 0.125f, 1.0f};
    fill(NOISE, 2, 16);
    send.flags = SEND_FILTERED;
    send.voice = master;
    list.count = 1;
    list.sends = &send;
    source_with(2, 16, 0, &list);
    CALL(voices[0], 10, F3)(voices[0], (DWORD)master, (DWORD)&filter, 0);
}
static void both_filters_filtered(void) {
    SEND send;
    SENDS list;
    FILTER filter = {2, 0.0625f, 1.0f};
    fill(NOISE, 2, 16);
    send.flags = SEND_FILTERED;
    send.voice = master;
    list.count = 1;
    list.sends = &send;
    source_with(2, 16, VOICE_FILTERED, &list);
    shape(voices[0], 0, 0.125f, 1.0f);
    CALL(voices[0], 10, F3)(voices[0], (DWORD)master, (DWORD)&filter, 0);
}

static void short_filtered_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 600);
        start(0);
    }
}
static void change_filtered_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        shape(voices[0], 2, 0.25f, 0.8f);
    }
}
static void paused_filtered_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        CALL(voices[0], 20, F2)(voices[0], 0, 0);
    }
    if (at == 5) {
        start(0);
    }
}

static void starve_filtered_steps(DWORD at) {
    short_filtered_steps(at);
    if (at == 4) {
        submit(0, 4 * 5000);
    }
}
static void default_between_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        shape(voices[0], 0, 1.0f, 1.0f);
    }
    if (at == 4) {
        shape(voices[0], 0, 0.125f, 1.41421356f);
    }
}
static void pole_between_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        shape(voices[0], 4, 0.125f, 1.0f);
    }
    if (at == 4) {
        shape(voices[0], 0, 0.125f, 1.41421356f);
    }
}

static void ring_filtered(void) { shaped(2, 0, 0.125f, 0.02f); }
static void ring_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 950);
        start(0);
    }
    if (at == 5) {
        submit(0, 4 * 5000);
    }
}

static void sent_ring_filtered(void) {
    FILTER filter = {0, 0.125f, 0.02f};
    sent_filtered();
    CALL(voices[0], 10, F3)(voices[0], (DWORD)master, (DWORD)&filter, 0);
}
static void later_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        shape(voices[0], 1, 0.125f, 1.0f);
    }
}

static const SCENE filtered[] = {
    {"untouched", NOISE, 48000, untouched_filtered, begin, NULL, NULL, 0},
    {"low.one", NOISE, 48000, low_one_filtered, begin, NULL, NULL, 0},
    {"low", NOISE, 48000, low_filtered, begin, NULL, NULL, 0},
    {"band", NOISE, 48000, band_filtered, begin, NULL, NULL, 0},
    {"high", NOISE, 48000, high_filtered, begin, NULL, NULL, 0},
    {"notch", NOISE, 48000, notch_filtered, begin, NULL, NULL, 0},
    {"pole.low", NOISE, 48000, pole_low_filtered, begin, NULL, NULL, 0},
    {"pole.high", NOISE, 48000, pole_high_filtered, begin, NULL, NULL, 0},
    {"slow", NOISE, 48000, slow_filtered, begin, NULL, NULL, 0},
    {"sharp", NOISE, 48000, sharp_filtered, begin, NULL, NULL, 0},
    {"mono", NOISE, 48000, mono_filtered, begin, NULL, NULL, 0},
    {"quiet", NOISE, 48000, quiet_filtered, begin, NULL, NULL, 0},
    {"floats", NOISE, 48000, floats_filtered, begin, NULL, NULL, 0},
    {"sent", NOISE, 48000, sent_filtered, begin, NULL, NULL, 0},
    {"both", NOISE, 48000, both_filters_filtered, begin, NULL, NULL, 0},
    {"tail", NOISE, 48000, low_filtered, short_filtered_steps, NULL, NULL, 0},
    {"change", NOISE, 48000, low_filtered, change_filtered_steps, NULL, NULL, 0},
    {"paused", NOISE, 48000, low_filtered, paused_filtered_steps, NULL, NULL, 0},
    {"starve", NOISE, 48000, low_filtered, starve_filtered_steps, NULL, NULL, 0},
    {"default.between", NOISE, 48000, low_filtered, default_between_steps, NULL, NULL, 0},
    {"pole.between", NOISE, 48000, low_filtered, pole_between_steps, NULL, NULL, 0},
    {"ring", NOISE, 48000, ring_filtered, ring_steps, NULL, NULL, 0},
    {"sent.ring", NOISE, 48000, sent_ring_filtered, ring_steps, NULL, NULL, 0},
    {"fresh.band", NOISE, 48000, untouched_filtered, later_steps, NULL, NULL, 0},
};

/* xaudiofilter が鳴らす場面の数。残りを xaudiofiltail が鳴らす。場面を二つに分けるのは、一つのゲストの命令の数を性質試験で繰り返せる数に収めるため。 */
#define HEAD_FILTERED 13
#define FILTERED (sizeof filtered / sizeof filtered[0])

static inline void play_filtered(const char *name, DWORD from, DWORD to) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    CoInitialize(NULL);
    for (i = from; i < to; i++) {
        play(&filtered[i], NULL);
        put(filtered[i].name);
        line(" passes", step);
    }
    close_engine();
    put(name);
    put(": end\r\n");
}

#endif
