/*
 * XAudio2 (2.9) の測り残し: 端数のある声が尽きた後と止めた後の続き、掃き出しの直後の状態、鳴らす範囲と繰り返しの範囲の組、出力と混ぜる声の
 * サンプリング周波数ごとの拍の標本の数、送り先を替えた後の行列、参照の数、知らせの受け手の順。行の読み方は guest/xaudiopass.h。
 */
#include "xaudiopass.h"

/* 端数のある声で、バッファが尽きる・足す・尽きる。 */
static void starve_steps(DWORD at) {
    if (at == 1) {
        start(0);
        submit(0, 0, 8 * 1000, 0, 0, 0, 0, 0, 1);
    }
    if (at == 8) {
        submit(0, 0, 8 * 2000, 0, 0, 0, 0, 0, 2);
    }
}
/* 端数のある声を止めて、また鳴らす。 */
static void pause_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 8 * 4000, 0, 0, 0, 0, 255, 1);
        start(0);
    }
    if (at == 5) {
        stop(0, 0);
    }
    if (at == 7) {
        start(0);
    }
    if (at == 11) {
        flush(0);
        submit(0, 0, 8 * 4000, 0, 0, 0, 0, 0, 2);
        CALL(voices[0], 24, F1)(voices[0], 0);
    }
    if (at == 13) {
        ratio(0, 1.0f);
    }
    if (at == 15) {
        ratio(0, 0.7f);
    }
    if (at == 17) {
        stop(0, 0);
        flush(0);
    }
    if (at == 19) {
        submit(0, 0, 8 * 4000, 0, 0, 0, 0, 0, 3);
        start(0);
    }
}
/* 掃き出し・足す・止めるの直後の GetState。 */
static void state_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 400, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 400, 0, 0, 0, 0, 0, 2);
        look(0);
        result(flush(0));
        look(0);
        submit(0, 0, 400, 0, 0, 0, 0, 0, 3);
        look(0);
    }
    if (at == 3) {
        look(0);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 4);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 5);
        start(0);
        look(0);
    }
    if (at == 4) {
        result(flush(0));
        look(0);
    }
    if (at == 5) {
        look(0);
        stop(0, 0);
        flush(0);
        look(0);
    }
    if (at == 6) {
        look(0);
    }
    if (at == 7) {
        DWORD i;
        LONG got = 0;
        for (i = 0; i < 64; i++) {
            got |= submit(0, 0, 400, 0, 0, 0, 0, 0, 6);
        }
        result(got);
        result(submit(0, 0, 400, 0, 0, 0, 0, 0, 7));
        flush(0);
        result(submit(0, 0, 400, 0, 0, 0, 0, 0, 7));
        look(0);
    }
}
/* 鳴らす範囲と繰り返しの範囲の組。 */
static void region_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 1000, 50, 100, 0, 0, 1, 1);
        submit(0, 0, 4 * 1000, 50, 0, 10, 60, 2, 2);
        submit(0, 0, 4 * 1000, 0, 300, 100, 0, 1, 3);
        submit(0, 0, 4 * 1000, 200, 300, 100, 150, 1, 4);
        submit(0, 0, 4 * 1000, 0, 480, 0, 0, 1, 5);
        submit(0, 0x40, 4 * 1000, 0, 7, 0, 0, 3, 6);
        start(0);
    }
}
static void plain_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 40000, 0, 0, 0, 0, 255, 1);
        start(0);
    }
}

static void remake_master(DWORD channels, DWORD rate) {
    if (master != NULL) {
        CALL(master, 18, F0)(master);
    }
    master = NULL;
    CALL(engine, 7, F7)(engine, (DWORD)&master, channels, rate, 0, 0, 0, 6);
}

static void submix_rates(void) {
    static const DWORD outs[] = {48000, 44100};
    static const DWORD rates[] = {1000, 1001, 8000, 11025, 12345, 16000, 22050, 22051, 22100, 24000, 32000, 37800, 44056, 44100, 44101, 44149, 44150, 47952, 48000, 88200, 96000, 176400, 192000, 199999, 200000};
    DWORD i, k;
    for (k = 0; k < 2; k++) {
        remake_master(2, outs[k]);
        for (i = 0; i < sizeof rates / sizeof rates[0]; i++) {
            Object *mix = NULL;
            DETAILS details;
            value("submix out", outs[k]);
            value(" rate", rates[i]);
            value(" got", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, rates[i], 0, 0, 0, 0));
            if (mix != NULL) {
                CALL(mix, 0, F1)(mix, (DWORD)&details);
                value(" now", details.rate);
                CALL(mix, 18, F0)(mix);
            }
            put("\r\n");
        }
    }
}

static void through_submix(DWORD rate) {
    Object *mix = NULL;
    SEND send;
    SENDS sends;
    CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, rate, 0, 0, 0, 0);
    send.flags = 0;
    send.voice = mix;
    sends.count = 1;
    sends.sends = &send;
    make_with(0, 2, 44100, 16, 0, &sends);
    value("submix", rate);
    put("\r\n");
    run("through", plain_steps, NULL, 6);
    CALL(mix, 18, F0)(mix);
}

static void matrices(void) {
    static float levels[4] = {0.5f, 0.25f, 0.125f, 0.0625f};
    float now[8];
    SEND room[2];
    SENDS sends;
    Object *mix = NULL;
    DWORD i, k;
    make(0, 2, 48000, 16);
    CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, 48000, 0, 0, 0, 0);
    line("matrix.set", (DWORD)CALL(voices[0], 16, F5)(voices[0], (DWORD)master, 2, 2, (DWORD)levels, 0));
    for (k = 0; k < 4; k++) {
        room[0].flags = 0;
        room[0].voice = k == 1 ? mix : master;
        room[1].flags = 0;
        room[1].voice = mix;
        sends.count = k == 2 ? 2 : 1;
        sends.sends = room;
        value("sends", k);
        value(" got", (DWORD)CALL(voices[0], 1, F1)(voices[0], (DWORD)&sends));
        for (i = 0; i < 8; i++) {
            now[i] = 9.0f;
        }
        CALL(voices[0], 17, F4)(voices[0], (DWORD)room[0].voice, 2, 2, (DWORD)now);
        for (i = 0; i < 5; i++) {
            value(" ", bits_of(now[i]));
        }
        put("\r\n");
    }
    for (i = 0; i < 8; i++) {
        now[i] = 9.0f;
    }
    CALL(voices[0], 17, F4)(voices[0], (DWORD)mix, 2, 2, (DWORD)now);
    value("matrix.not.sent", bits_of(now[0]));
    CALL(voices[0], 17, F4)(voices[0], (DWORD)master, 1, 2, (DWORD)now);
    value(" matrix.shape", bits_of(now[0]));
    line(" matrix.null.levels", (DWORD)CALL(voices[0], 16, F5)(voices[0], (DWORD)master, 2, 2, 0, 0));
    levels[0] = 16777217.0f;
    levels[1] = 33554432.0f;
    line("matrix.over", (DWORD)CALL(voices[0], 16, F5)(voices[0], (DWORD)master, 2, 2, (DWORD)levels, 0));
    line("channels.over", (DWORD)CALL(voices[0], 14, F3)(voices[0], 2, (DWORD)levels, 0));
    line("master.matrix", (DWORD)CALL(master, 16, F5)(master, 0, 2, 2, (DWORD)levels, 0));
    levels[0] = 0.5f;
    levels[1] = 0.25f;
    line("master.channels", (DWORD)CALL(master, 14, F3)(master, 2, (DWORD)levels, 0));
    line("mix.channels", (DWORD)CALL(mix, 14, F3)(mix, 2, (DWORD)levels, 0));
    line("mix.matrix", (DWORD)CALL(mix, 16, F5)(mix, 0, 2, 2, (DWORD)levels, 0));
    CALL(mix, 18, F0)(mix);
    CALL(voices[0], 18, F0)(voices[0]);
    voices[0] = NULL;
}

static void refusals(void) {
    BYTE room[64];
    UINT on = 0x55555555;
    float number = 0;
    FILTER filter = {4, 1.0f, 1.0f};
    DWORD wma[2] = {0, 0};
    static BUFFER buffer = {0, 400, pcm, 0, 0, 0, 0, 0, NULL};
    STATE state;
    DWORD i;
    make(0, 2, 48000, 16);
    line("effect.enable", (DWORD)CALL(voices[0], 3, F2)(voices[0], 0, 0));
    line("effect.disable", (DWORD)CALL(voices[0], 4, F2)(voices[0], 0, 0));
    CALL(voices[0], 5, F2)(voices[0], 0, (DWORD)&on);
    line("effect.state", on);
    line("effect.set", (DWORD)CALL(voices[0], 6, F4)(voices[0], 0, (DWORD)room, 4, 0));
    line("effect.get", (DWORD)CALL(voices[0], 7, F3)(voices[0], 0, (DWORD)room, 4));
    line("effect.chain.null", (DWORD)CALL(voices[0], 2, F1)(voices[0], 0));
    wma[0] = 0;
    wma[1] = 0;
    line("effect.chain.empty", (DWORD)CALL(voices[0], 2, F1)(voices[0], (DWORD)wma));
    CALL(voices[0], 11, F2)(voices[0], (DWORD)master, (DWORD)&filter);
    value("send.filter kind", filter.kind);
    line(" frequency", bits_of(filter.frequency));
    line("submit.wma", (DWORD)CALL(voices[0], 21, F2)(voices[0], (DWORD)&buffer, (DWORD)wma));
    buffer.data = (const BYTE *)1;
    line("submit.odd.data", (DWORD)CALL(voices[0], 21, F2)(voices[0], (DWORD)&buffer, 0));
    line("commit.all.ones", (DWORD)CALL(engine, 10, F1)(engine, 0xFFFFFFFFu));
    line("exit.all.ones", (DWORD)CALL(voices[0], 24, F1)(voices[0], 0xFFFFFFFFu));
    line("start.all.ones", (DWORD)CALL(voices[0], 19, F2)(voices[0], 0, 0xFFFFFFFFu));
    event_count = 0;
    left = 1000;
    act = NULL;
    on_event = NULL;
    CALL(voices[0], 18, F0)(voices[0]);
    voices[0] = NULL;
    left = 0;
    for (i = 0; i < event_count; i++) {
        if (events[i].kind != 'E' && events[i].kind != 'F') {
            char mark[2] = {events[i].kind, 0};
            put(mark);
        }
    }
    put(" destroyed\r\n");
    line("nopitch", (DWORD)make_with(0, 2, 44100, 16, 2, NULL));
    line("nopitch.ratio", (DWORD)CALL(voices[0], 26, F2)(voices[0], 0x3F000000, 0));
    Sleep(50);
    CALL(voices[0], 27, F1)(voices[0], (DWORD)&number);
    line("nopitch.now", bits_of(number));
    line("nopitch.rate", (DWORD)CALL(voices[0], 28, F1)(voices[0], 22050));
    CALL(voices[0], 18, F0)(voices[0]);
    voices[0] = NULL;
    line("nosrc.same", (DWORD)make_with(0, 2, 48000, 16, 4, NULL));
    if (voices[0] != NULL) {
        line("nosrc.ratio", (DWORD)CALL(voices[0], 26, F2)(voices[0], 0x3F000000, 0));
        line("nosrc.rate", (DWORD)CALL(voices[0], 28, F1)(voices[0], 22050));
        CALL(voices[0], 18, F0)(voices[0]);
    }
    voices[0] = NULL;
    line("music", (DWORD)make_with(0, 2, 48000, 16, 0x10, NULL));
    voices[0] = NULL;
    make(0, 2, 48000, 16);
    submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
    start(0);
    Sleep(50);
    CALL(engine, 9, F0)(engine);
    submit(0, 0, 400, 0, 0, 0, 0, 0, 2);
    CALL(voices[0], 25, F2)(voices[0], (DWORD)&state, 0);
    line("halted.submit", state.queued);
    flush(0);
    CALL(voices[0], 25, F2)(voices[0], (DWORD)&state, 0);
    line("halted.flush", state.queued);
    stop(0, 0);
    flush(0);
    CALL(voices[0], 25, F2)(voices[0], (DWORD)&state, 0);
    line("halted.stop.flush", state.queued);
    ratio(0, 0.5f);
    CALL(voices[0], 27, F1)(voices[0], (DWORD)&number);
    line("halted.ratio", bits_of(number));
    Sleep(50);
    CALL(voices[0], 25, F2)(voices[0], (DWORD)&state, 0);
    line("halted.later", state.queued);
    CALL(voices[0], 27, F1)(voices[0], (DWORD)&number);
    line("halted.ratio.later", bits_of(number));
    CALL(engine, 8, F0)(engine);
    CALL(voices[0], 18, F0)(voices[0]);
    voices[0] = NULL;
}

static DWORD order_seen[16];
static volatile DWORD order_count;
static void WINAPI other_start(void *self) { (void)self; if (order_count < 16) { order_seen[order_count++] = 1; } }
static void WINAPI other_end(void *self) { (void)self; if (order_count < 16) { order_seen[order_count++] = 2; } }
static void WINAPI third_start(void *self) { (void)self; if (order_count < 16) { order_seen[order_count++] = 3; } }
static void WINAPI third_end(void *self) { (void)self; if (order_count < 16) { order_seen[order_count++] = 4; } }
static void *const other_table[] = {(void *)other_start, (void *)other_end, (void *)engine_error};
static void *const third_table[] = {(void *)third_start, (void *)third_end, (void *)engine_error};
static Object other_callback = {other_table}, third_callback = {third_table};

static void listeners(void) {
    DWORD i, at;
    CALL(engine, 9, F0)(engine);
    order_count = 0;
    line("listen.one", (DWORD)CALL(engine, 3, F1)(engine, (DWORD)&other_callback));
    line("listen.two", (DWORD)CALL(engine, 3, F1)(engine, (DWORD)&third_callback));
    line("listen.one.again", (DWORD)CALL(engine, 3, F1)(engine, (DWORD)&other_callback));
    CALL(engine, 8, F0)(engine);
    Sleep(100);
    CALL(engine, 9, F0)(engine);
    /* 拍の途中から始まることがあるので、初めの始めの知らせから書く。 */
    for (at = 0; at < order_count && (order_seen[at] == 2 || order_seen[at] == 4); at++) {
    }
    put("listeners");
    for (i = at; i < at + 10 && i < order_count; i++) {
        put(" ");
        put_plain(order_seen[i]);
    }
    put("\r\n");
    CALL(engine, 4, F1)(engine, (DWORD)&other_callback);
    order_count = 0;
    CALL(engine, 8, F0)(engine);
    Sleep(100);
    CALL(engine, 9, F0)(engine);
    put("listeners.less");
    for (i = 0; i < 6 && i < order_count; i++) {
        put(" ");
        put_plain(order_seen[i]);
    }
    put("\r\n");
    CALL(engine, 4, F1)(engine, (DWORD)&other_callback);
    CALL(engine, 4, F1)(engine, (DWORD)&third_callback);
    CALL(engine, 8, F0)(engine);
}

static void queries(void) {
    static const DWORD ids[][4] = {{0x2B02E3CF, 0x4EC32E0B, 0x2A1B45BE, 0x0D21E73F}, {0x60D8DAC8, 0x4E8E5AA1, 0x5E2F97B5, 0x84D48328}, {0, 0, 0xC0, 0x46000000}, {3, 0, 0xC0, 0x46000000},
        {0x94EA2B94, 0x11D1E9CC, 0xC000EE97, 0x6904B94F}};
    DWORD i;
    Object *unknown = NULL;
    for (i = 0; i < 5; i++) {
        Object *got = (Object *)0x55555555;
        value("query", i);
        value(" got", (DWORD)CALL(engine, 0, F2)(engine, (DWORD)ids[i], (DWORD)&got));
        put(got == engine ? " same" : got == NULL ? " null" : got == (Object *)0x55555555 ? " kept" : " other");
        if (got != NULL && got != (Object *)0x55555555) {
            value(" added", (DWORD)CALL(got, 1, F0)(got));
            value(" released", (DWORD)CALL(got, 2, F0)(got));
            line(" released", (DWORD)CALL(got, 2, F0)(got));
            if (got != engine) {
                unknown = got;
            }
        } else {
            put("\r\n");
        }
    }
    if (unknown != NULL) {
        Object *got = NULL;
        value("unknown.query.unknown", (DWORD)CALL(unknown, 0, F2)(unknown, (DWORD)ids[2], (DWORD)&got));
        put(got == unknown ? " same" : got == engine ? " engine" : " other");
        CALL(engine, 2, F0)(engine);
        value(" unknown.query.engine", (DWORD)CALL(unknown, 0, F2)(unknown, (DWORD)ids[0], (DWORD)&got));
        put(got == engine ? " engine\r\n" : " other\r\n");
        CALL(engine, 2, F0)(engine);
    }
}

static void performances(void) {
    PERFORMANCE performance;
    CALL(engine, 11, F1)(engine, (DWORD)&performance);
    value("performance glitches", performance.glitches);
    value(" active", performance.active);
    value(" all", performance.all);
    value(" submix", performance.submix);
    value(" resamplers", performance.resamplers);
    value(" matrices", performance.matrices);
    line(" sources", performance.sources);
}

void entry(void) {
    static const DWORD outs[] = {44100, 22050, 11025, 44149, 96000, 200000, 1000};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiogap: start\r\n");
    CoInitialize(NULL);
    XAudio2Create((void **)&engine, 0, 1);
    queries();
    performances();
    remake_master(2, 48000);
    performances();
    listeners();
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
    make(0, 2, 44100, 32);
    performances();
    run("starve", starve_steps, NULL, 18);
    make(0, 2, 44100, 32);
    ratio(0, 1.1f);
    run("pause", pause_steps, NULL, 26);
    make(0, 2, 48000, 16);
    run("state", state_steps, NULL, 10);
    make(0, 2, 48000, 16);
    run("region", region_steps, NULL, 10);
    make(0, 2, 44100, 16);
    plain_steps(1);
    Sleep(60);
    performances();
    CALL(voices[0], 18, F0)(voices[0]);
    voices[0] = NULL;
    through_submix(44100);
    through_submix(22050);
    through_submix(48000);
    through_submix(8000);
    submix_rates();
    for (i = 0; i < sizeof outs / sizeof outs[0]; i++) {
        DETAILS details;
        remake_master(2, outs[i]);
        CALL(master, 0, F1)(master, (DWORD)&details);
        value("out", outs[i]);
        line(" now", details.rate);
        make(0, 2, 44100, 16);
        run("out", plain_steps, NULL, 8);
    }
    remake_master(2, 48000);
    matrices();
    refusals();
    CALL(engine, 4, F1)(engine, (DWORD)&engine_callback);
    CALL(master, 18, F0)(master);
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    put("xaudiogap: end\r\n");
    ExitProcess(42);
}
