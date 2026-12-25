/*
 * XAudio2 (2.9) の鳴らすスレッドが知らせる順と、拍ごとに消費する標本の数を確かめるゲスト。
 * 行の読み方は guest/xaudiopass.h。
 */
#include "xaudiopass.h"

static void order_steps(DWORD at) {
    DWORD i;
    for (i = 0; at == 1 && i < VOICES; i++) {
        submit(i, 0, 700 * 4, 0, 0, 0, 0, 0, 1);
        submit(i, 0x40, 100 * 4, 0, 0, 0, 0, 0, 2);
        start(i);
    }
}
static void gapless_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 400, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 400, 0, 0, 0, 0, 0, 2);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 3);
        submit(0, 0x40, 4 * 480, 0, 0, 0, 0, 0, 4);
        submit(0, 0, 4 * 80, 0, 0, 0, 0, 0, 5);
        start(0);
    }
    if (at == 7) {
        submit(0, 0, 4 * 480, 0, 0, 0, 0, 0, 6);
    }
    if (at == 9) {
        submit(0, 0, 4 * 480, 0, 0, 0, 0, 0, 7);
        submit(0, 0, 4 * 480, 0, 0, 0, 0, 0, 8);
    }
}
static void refill_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 400, 0, 0, 0, 0, 0, 1);
        start(0);
    }
}
static void refill_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    if (kind == 'e' && value < 9) {
        submit(0, 0, 400, 0, 0, 0, 0, 0, value + 1);
    }
}
static void feed_steps(DWORD at) {
    if (at == 1) {
        start(0);
    }
}
static void feed_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    if (kind == 'P' && value != 0 && step < 6) {
        submit(0, 0, value, 0, 0, 0, 0, 0, step);
    }
}
static void stop_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 700, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 4 * 2000, 0, 0, 0, 0, 0, 2);
        start(0);
    }
    if (at == 2) {
        result(stop(0, 0));
    }
    if (at == 4) {
        result(start(0));
    }
    if (at == 5) {
        result(stop(0, 0x20));
        result(start(0));
    }
    if (at == 6) {
        result(flush(0));
        submit(0, 0, 4 * 600, 0, 0, 0, 0, 0, 3);
        submit(0, 0, 4 * 600, 0, 0, 0, 0, 0, 4);
    }
    if (at == 7) {
        result(flush(0));
        submit(0, 0, 4 * 600, 0, 0, 0, 0, 0, 5);
    }
    if (at == 10) {
        result(stop(0, 0));
        result(flush(0));
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 0, 6);
    }
    if (at == 12) {
        result(start(0));
    }
}
static void stop_seen_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 0, 2);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 3);
        start(0);
    }
    if (at == 4) {
        start(0);
    }
}
static void stop_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    if (kind == 'e' && value == 1) {
        result(stop(0, 0));
    }
}
static void loop_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 1000, 0, 0, 100, 200, 3, 1);
        submit(0, 0, 4 * 1000, 50, 300, 100, 150, 2, 2);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 255, 3);
        start(0);
    }
    if (at == 9) {
        result(CALL(voices[0], 24, F1)(voices[0], 0));
    }
    if (at == 10) {
        submit(0, 0, 4 * 1000, 0, 200, 0, 100, 255, 4);
    }
    if (at == 14) {
        result(CALL(voices[0], 24, F1)(voices[0], 5));
    }
    if (at == 15) {
        result(CALL(engine, 10, F1)(engine, 5));
    }
}
static void small_loop_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 10, 0, 0, 0, 0, 100, 1);
        submit(0, 0x40, 4 * 3, 0, 0, 0, 0, 0, 2);
        start(0);
    }
}
static void deferred_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 255, 1);
        result(CALL(voices[0], 19, F2)(voices[0], 0, 5));
    }
    if (at == 3) {
        result(CALL(engine, 10, F1)(engine, 5));
    }
    if (at == 5) {
        result(CALL(voices[0], 20, F2)(voices[0], 0, 6));
        result(CALL(voices[0], 26, F2)(voices[0], 0x40000000, 7));
    }
    if (at == 6) {
        result(CALL(engine, 10, F1)(engine, 0));
    }
    if (at == 8) {
        result(start(0));
    }
}
static float asked_ratio;
static void rate_steps(DWORD at) {
    if (at == 0) {
        ratio(0, asked_ratio);
    }
    if (at == 1) {
        submit(0, 0, 40000, 0, 0, 0, 0, 255, 1);
        start(0);
    }
}
static void change_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 40000, 0, 0, 0, 0, 255, 1);
        start(0);
    }
    if (at == 3) {
        ratio(0, 2.0f);
    }
    if (at == 5) {
        ratio(0, 0.3f);
    }
    if (at == 7) {
        CALL(voices[0], 28, F1)(voices[0], 22050);
    }
}
static void idle_steps(DWORD at) {
    if (at == 2) {
        start(0);
    }
    if (at == 4) {
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 0, 1);
    }
    if (at == 7) {
        submit(0, 0x40, 4 * 100, 0, 0, 0, 0, 0, 2);
    }
    if (at == 9) {
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 0, 3);
        CALL(voices[0], 23, F0)(voices[0]);
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 0, 4);
    }
}

void entry(void) {
    static const struct { const char *name; WORD channels; DWORD rate; WORD bits; float ratio; } rates[] = {
        {"rate 44100", 2, 44100, 16, 1.0f}, {"rate 22050", 1, 22050, 16, 1.0f}, {"rate 11025", 1, 11025, 8, 1.0f}, {"rate 8000", 1, 8000, 8, 1.0f},
        {"rate 96000", 2, 96000, 16, 1.0f}, {"rate 44100 ratio 1.1", 2, 44100, 16, 1.1f}, {"rate 44100 ratio 0.75", 2, 44100, 16, 0.75f},
        {"rate 48000 ratio 0.333", 2, 48000, 16, 0.333f}, {"rate 48000 ratio 1.0594631", 1, 48000, 16, 1.0594631f}, {"rate 44100 float", 2, 44100, 32, 1.0f},
        {"rate 22050 ratio 1.3", 2, 22050, 32, 1.3f}, {"rate 200000", 1, 200000, 16, 1.0f}, {"rate 1000", 1, 1000, 16, 1.0f}, {"rate 1000 ratio 0.0009765625", 1, 1000, 16, 0.0009765625f}};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiocb: start\r\n");
    CoInitialize(NULL);
    XAudio2Create((void **)&engine, 0, 1);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
    make(0, 2, 48000, 16);
    make(1, 2, 48000, 16);
    make(2, 2, 48000, 16);
    run("order", order_steps, NULL, 5);
    make(0, 2, 48000, 16);
    run("gapless", gapless_steps, NULL, 13);
    make(0, 2, 48000, 16);
    run("refill", refill_steps, refill_seen, 5);
    make(0, 2, 48000, 16);
    run("feed", feed_steps, feed_seen, 8);
    make(0, 2, 48000, 16);
    run("stop", stop_steps, NULL, 15);
    make(0, 2, 48000, 16);
    run("stop.seen", stop_seen_steps, stop_seen, 7);
    make(0, 2, 48000, 16);
    run("loop", loop_steps, NULL, 19);
    make(0, 2, 48000, 16);
    run("loop.small", small_loop_steps, NULL, 5);
    make(0, 2, 48000, 16);
    run("deferred", deferred_steps, NULL, 11);
    make(0, 2, 44100, 16);
    run("idle", idle_steps, NULL, 13);
    make(0, 2, 44100, 16);
    run("change", change_steps, NULL, 12);
    for (i = 0; i < sizeof rates / sizeof rates[0]; i++) {
        make(0, rates[i].channels, rates[i].rate, rates[i].bits);
        asked_ratio = rates[i].ratio;
        run(rates[i].name, rate_steps, NULL, 12);
    }
    line("threads", threads_differ);
    CALL(engine, 4, F1)(engine, (DWORD)&engine_callback);
    CALL(master, 18, F0)(master);
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    put("xaudiocb: end\r\n");
    ExitProcess(42);
}
