/*
 * XAudio2 (2.9) の混ぜる声のフィルタの場面: 音量と行列との順序、複数の入力、混ぜる声どうしの段、送りのフィルタ、入力の尽きた後。
 * xaudiosub は主の声の後の標本を取り出し、xaudiobus は鳴らすだけにする。
 */
#ifndef SAKE_GUEST_XAUDIOSUB_H
#define SAKE_GUEST_XAUDIOSUB_H

#include "xaudiomix.h"

#define VOICE_FILTERED 8
#define SEND_FILTERED 0x80


static void shape(Object *voice, UINT kind, float frequency, float damping) {
    FILTER filter;
    filter.kind = kind;
    filter.frequency = frequency;
    filter.one_over_q = damping;
    CALL(voice, 8, F2)(voice, (DWORD)&filter, 0);
}
static void bus(Object **made, DWORD flags, DWORD stage, Object *to, DWORD send_flags) {
    SEND send;
    SENDS list;
    send.flags = send_flags;
    send.voice = to;
    list.count = 1;
    list.sends = &send;
    CALL(engine, 6, F7)(engine, (DWORD)made, 2, 48000, flags, stage, (DWORD)&list, 0);
}
static void feeder(DWORD at, Object *to, int kind) {
    WAVE wave;
    SEND send;
    SENDS list;
    fill(kind, 2, 16);
    wave.tag = 1;
    wave.channels = 2;
    wave.rate = 48000;
    wave.bits = 16;
    wave.align = 4;
    wave.average = 192000;
    wave.extra = 0;
    send.flags = 0;
    send.voice = to;
    list.count = 1;
    list.sends = &send;
    CALL(engine, 5, F7)(engine, (DWORD)&voices[at], (DWORD)&wave, 0, 0x40000000, (DWORD)&voice_callbacks[at], (DWORD)&list, 0);
}
static void one(void) {
    bus(&mix, VOICE_FILTERED, 0, master, 0);
    feeder(0, mix, NOISE);
    shape(mix, 0, 0.125f, 1.0f);
}
static void quiet_bus(void) { one(); loud(mix, 0.333f); }
static void quiet_source(void) { one(); loud(voices[0], 0.333f); }
static void side_bus(void) {
    one();
    sides(mix, 0.3f, 0.7f);
}
static void two(void) {
    one();
    feeder(1, mix, NOISE);
    loud(voices[1], 0.41f);
}
static void three(void) {
    one();
    loud(voices[0], 0.77f);
    feeder(1, mix, NOISE);
    loud(voices[1], 0.41f);
    feeder(2, mix, NOISE);
    loud(voices[2], 0.63f);
}
static void chained(void) {
    bus(&second, VOICE_FILTERED, 1, master, 0);
    bus(&mix, VOICE_FILTERED, 0, second, 0);
    feeder(0, mix, NOISE);
    shape(mix, 0, 0.125f, 1.0f);
    shape(second, 2, 0.0625f, 1.0f);
}
static void sent_bus(void) {
    FILTER filter = {0, 0.125f, 1.0f};
    bus(&mix, 0, 0, master, SEND_FILTERED);
    feeder(0, mix, NOISE);
    CALL(mix, 10, F3)(mix, (DWORD)master, (DWORD)&filter, 0);
}
static void sent_quiet_bus(void) { sent_bus(); loud(mix, 0.333f); }
static void sent_source(void) {
    SEND send;
    SENDS list;
    FILTER filter = {0, 0.125f, 1.0f};
    fill(NOISE, 2, 16);
    send.flags = SEND_FILTERED;
    send.voice = master;
    list.count = 1;
    list.sends = &send;
    CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, 48000, 0, 0, 0, 0);
    {
        WAVE wave;
        wave.tag = 1;
        wave.channels = 2;
        wave.rate = 48000;
        wave.bits = 16;
        wave.align = 4;
        wave.average = 192000;
        wave.extra = 0;
        CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)&wave, 0, 0x40000000, (DWORD)&voice_callbacks[0], (DWORD)&list, 0);
    }
    CALL(voices[0], 10, F3)(voices[0], (DWORD)master, (DWORD)&filter, 0);
}
static void sent_loud(void) { sent_source(); loud(voices[0], 0.333f); }
static void sent_side(void) { sent_source(); sides(voices[0], 0.3f, 0.7f); }
static void sent_matrix(void) { sent_source(); matrix(voices[0], master, 0.3f, 0.45f, 0.2f, 0.7f); }
static void sent_bus_side(void) { sent_bus(); sides(mix, 0.3f, 0.7f); }
static void both_ways(void) {
    SEND send[2];
    SENDS list;
    WAVE wave;
    bus(&mix, VOICE_FILTERED, 0, master, 0);
    fill(NOISE, 2, 16);
    wave.tag = 1;
    wave.channels = 2;
    wave.rate = 48000;
    wave.bits = 16;
    wave.align = 4;
    wave.average = 192000;
    wave.extra = 0;
    send[0].flags = 0;
    send[0].voice = mix;
    send[1].flags = 0;
    send[1].voice = master;
    list.count = 2;
    list.sends = send;
    CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)&wave, 0, 0x40000000, (DWORD)&voice_callbacks[0], (DWORD)&list, 0);
    shape(mix, 0, 0.125f, 1.0f);
}
static void ringing(void) { one(); shape(mix, 0, 0.125f, 0.02f); }

static void both_steps(DWORD at) {
    begin(at);
    if (at == 1) {
        submit(1, 4 * 15000);
        start(1);
    }
}
static void three_steps(DWORD at) {
    both_steps(at);
    if (at == 1) {
        submit(2, 4 * 15000);
        start(2);
    }
}
static void late_steps(DWORD at) {
    if (at == 1) {
        submit(2, 4 * 15000);
        start(2);
        submit(0, 4 * 15000);
        start(0);
        submit(1, 4 * 15000);
        start(1);
    }
}
/* 2 段目の声へ、1 段目の声とソース声 2 つが入る。 */
static void gathered(void) {
    bus(&second, VOICE_FILTERED, 1, master, 0);
    bus(&mix, VOICE_FILTERED, 0, second, 0);
    feeder(0, mix, NOISE);
    loud(voices[0], 0.77f);
    feeder(1, second, NOISE);
    loud(voices[1], 0.41f);
    feeder(2, second, NOISE);
    loud(voices[2], 0.63f);
    shape(second, 0, 0.125f, 1.0f);
}
/* 2 段目の声へ、1 段目の声 2 つとソース声 1 つが入る。 */
static void paired(void) {
    bus(&second, VOICE_FILTERED, 1, master, 0);
    bus(&mix, 0, 0, second, 0);
    bus(&beside, 0, 0, second, 0);
    feeder(0, mix, NOISE);
    loud(voices[0], 0.77f);
    feeder(1, beside, NOISE);
    loud(voices[1], 0.41f);
    feeder(2, second, NOISE);
    loud(voices[2], 0.63f);
    shape(second, 0, 0.125f, 1.0f);
}
static void turned_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        loud(mix, 0.25f);
    }
}
static void reshaped_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        shape(mix, 2, 0.25f, 0.8f);
    }
}
static void tail_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 950);
        start(0);
    }
    if (at == 5) {
        submit(0, 4 * 5000);
    }
}
static void stop_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        CALL(voices[0], 20, F2)(voices[0], 0, 0);
    }
    if (at == 5) {
        start(0);
    }
}

static const SCENE buses[] = {
    {"one", NOISE, 48000, one, begin, NULL, NULL, 0}, {"quiet.bus", NOISE, 48000, quiet_bus, begin, NULL, NULL, 0},
    {"quiet.source", NOISE, 48000, quiet_source, begin, NULL, NULL, 0}, {"side.bus", NOISE, 48000, side_bus, begin, NULL, NULL, 0},
    {"two", NOISE, 48000, two, both_steps, NULL, NULL, 0},
    {"sent.bus", NOISE, 48000, sent_bus, begin, NULL, NULL, 0}, {"sent.quiet", NOISE, 48000, sent_quiet_bus, begin, NULL, NULL, 0},
    {"both.ways", NOISE, 48000, both_ways, begin, NULL, NULL, 0}, {"turned", NOISE, 48000, one, turned_steps, NULL, NULL, 0},
    {"reshaped", NOISE, 48000, one, reshaped_steps, NULL, NULL, 0}, {"tail", NOISE, 48000, ringing, tail_steps, NULL, NULL, 0},
    {"stopped", NOISE, 48000, ringing, stop_steps, NULL, NULL, 0},
    {"sent.loud", NOISE, 48000, sent_loud, begin, NULL, NULL, 0}, {"sent.side", NOISE, 48000, sent_side, begin, NULL, NULL, 0},
    {"sent.matrix", NOISE, 48000, sent_matrix, begin, NULL, NULL, 0}, {"sent.bus.side", NOISE, 48000, sent_bus_side, begin, NULL, NULL, 0},
    {"three", NOISE, 48000, three, three_steps, NULL, NULL, 0},
    {"chained", NOISE, 48000, chained, begin, NULL, NULL, 0},
    {"late", NOISE, 48000, three, late_steps, NULL, NULL, 0},
    {"gathered", NOISE, 48000, gathered, three_steps, NULL, NULL, 0},
    {"paired", NOISE, 48000, paired, three_steps, NULL, NULL, 0},
};

/* xaudiobus が鳴らす場面の数。残りを xaudiobustail が鳴らす (一つのゲストの命令の数を性質試験で繰り返せる数に収める)。 */
#define HEAD_BUSES 9
#define BUSES (sizeof buses / sizeof buses[0])

static inline void play_buses(const char *name, DWORD from, DWORD to) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    CoInitialize(NULL);
    for (i = from; i < to; i++) {
        play(&buses[i], NULL);
        put(buses[i].name);
        line(" passes", step);
    }
    close_engine();
    put(name);
    put(": end\r\n");
}

#endif
