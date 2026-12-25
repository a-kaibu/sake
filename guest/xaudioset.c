/*
 * XAudio2 (2.9 と 2.8) の、声の繋ぎ方・既定の行列・まとめて行う変更・壊す順・エンジンの止め方・作る関数の引数の答えを確かめるゲスト。
 */
#include "xaudio.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

typedef LONG(WINAPI *CREATE)(Object **, UINT, UINT);
typedef LONG(WINAPI *CREATE4)(Object **, UINT, UINT, UINT);

static BYTE pcm[8192];

static LONG make_source(Object **to, WORD channels, DWORD rate, UINT flags, const SENDS *sends) {
    WAVE wave;
    wave.tag = 1;
    wave.channels = channels;
    wave.rate = rate;
    wave.align = (WORD)(channels * 2);
    wave.average = rate * wave.align;
    wave.bits = 16;
    wave.extra = 0;
    *to = NULL;
    return CALL(engine, 5, F7)(engine, (DWORD)to, (DWORD)&wave, flags, 0x40000000, 0, (DWORD)sends, 0);
}
static LONG make_submix(Object **to, UINT channels, UINT rate, UINT flags, UINT stage, const SENDS *sends) {
    *to = NULL;
    return CALL(engine, 6, F7)(engine, (DWORD)to, channels, rate, flags, stage, (DWORD)sends, 0);
}
static LONG make_master(Object **to, UINT channels, UINT rate) {
    *to = NULL;
    return CALL(engine, 7, F7)(engine, (DWORD)to, channels, rate, 0, 0, 0, 6);
}
static void destroy(Object *voice) {
    if (voice != NULL) {
        CALL(voice, 18, F0)(voice);
    }
}
static void details_of(const char *name, Object *voice) {
    DETAILS details;
    CALL(voice, 0, F1)(voice, (DWORD)&details);
    put(name);
    value(" creation", details.creation);
    value(" active", details.active);
    value(" channels", details.channels);
    line(" rate", details.rate);
}
/* 拍がいくつ済んだかは速さによるので、進んだかと、拍の途中でないことだけを書く。 */
static void state_of(const char *name, Object *voice) {
    STATE state;
    CALL(voice, 25, F2)(voice, (DWORD)&state, 0);
    put(name);
    value(" queued", state.queued);
    value(" moved", state.played != 0);
    line(" rest", (DWORD)state.played % 480);
}
static LONG submit(Object *voice, UINT bytes, UINT begin, UINT length, UINT loop_begin, UINT loop_length, UINT loops) {
    BUFFER buffer;
    buffer.flags = 0;
    buffer.bytes = bytes;
    buffer.data = pcm;
    buffer.begin = begin;
    buffer.length = length;
    buffer.loop_begin = loop_begin;
    buffer.loop_length = loop_length;
    buffer.loops = loops;
    buffer.context = NULL;
    return CALL(voice, 21, F2)(voice, (DWORD)&buffer, 0);
}
static SENDS *send_to(SENDS *sends, SEND *room, UINT flags, Object *first, Object *second) {
    room[0].flags = flags;
    room[0].voice = first;
    room[1].flags = 0;
    room[1].voice = second;
    sends->count = second == NULL ? 1 : 2;
    sends->sends = room;
    return sends;
}

/* 送り手 s チャンネルから受け手 d チャンネルへの既定の行列。 */
static void matrices(void) {
    static float levels[64];
    SENDS sends;
    SEND room[2];
    DWORD s, d, i;
    for (d = 1; d <= 8; d++) {
        Object *mix;
        make_submix(&mix, d, 48000, 0, 0, NULL);
        for (s = 1; s <= 8; s++) {
            Object *voice;
            make_source(&voice, (WORD)s, 48000, 0, send_to(&sends, room, 0, mix, NULL));
            CALL(voice, 17, F4)(voice, (DWORD)mix, s, d, (DWORD)levels);
            value("levels from", s);
            value(" to", d);
            put(" =");
            for (i = 0; i < s * d; i++) {
                put(" ");
                put_hex(bits_of(levels[i]));
            }
            put("\r\n");
            destroy(voice);
        }
        destroy(mix);
    }
}

static void deferred(void) {
    static float levels[4] = {0.5f, 0.25f, 0.125f, 1.0f};
    static float seen[4];
    FILTER filter = {1, 0.5f, 1.25f};
    FILTER now;
    Object *voice;
    float number;
    DWORD i;
    make_source(&voice, 2, 44100, 8, NULL);
    CALL(voice, 9, F1)(voice, (DWORD)&now);
    value("filter.first kind", now.kind);
    value(" frequency", bits_of(now.frequency));
    line(" q", bits_of(now.one_over_q));
    line("volume", (DWORD)CALL(voice, 12, F2)(voice, 0x3F000000, 5));
    line("channels", (DWORD)CALL(voice, 14, F3)(voice, 2, (DWORD)levels, 5));
    line("matrix", (DWORD)CALL(voice, 16, F5)(voice, (DWORD)master, 2, 2, (DWORD)levels, 5));
    line("filter", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 5));
    line("ratio", (DWORD)CALL(voice, 26, F2)(voice, 0x3FC00000, 5));
    for (i = 0; i < 2; i++) {
        CALL(voice, 13, F1)(voice, (DWORD)&number);
        value("now volume", bits_of(number));
        CALL(voice, 15, F2)(voice, 2, (DWORD)seen);
        value(" channels", bits_of(seen[0]));
        value(",", bits_of(seen[1]));
        CALL(voice, 17, F4)(voice, (DWORD)master, 2, 2, (DWORD)seen);
        value(" matrix", bits_of(seen[0]));
        value(",", bits_of(seen[1]));
        CALL(voice, 9, F1)(voice, (DWORD)&now);
        value(" filter", now.kind);
        value(",", bits_of(now.frequency));
        value(",", bits_of(now.one_over_q));
        CALL(voice, 27, F1)(voice, (DWORD)&number);
        line(" ratio", bits_of(number));
        CALL(engine, 10, F1)(engine, 5);
        Sleep(60);
    }
    CALL(voice, 26, F2)(voice, 0x3F800000, 0);
    CALL(voice, 27, F1)(voice, (DWORD)&number);
    line("ratio.at.once", bits_of(number));
    filter.kind = 5;
    line("filter.kind.five", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 0));
    filter.kind = 6;
    line("filter.kind.six", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 0));
    filter.kind = 0;
    filter.one_over_q = 0;
    line("filter.q.zero", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 0));
    filter.one_over_q = 1.6f;
    line("filter.q.over", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 0));
    filter.one_over_q = 1.0f;
    filter.frequency = -0.5f;
    line("filter.negative", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 0));
    destroy(voice);
}

static void graph(void) {
    SENDS sends;
    SEND room[2];
    Object *low;
    Object *high;
    Object *same;
    Object *voice;
    Object *other;
    FILTER filter = {0, 0.5f, 1.0f};
    line("low", (DWORD)make_submix(&low, 2, 44100, 0, 1, NULL));
    line("high", (DWORD)make_submix(&high, 2, 44100, 0, 5, NULL));
    line("low.to.high", (DWORD)CALL(low, 1, F1)(low, (DWORD)send_to(&sends, room, 0, high, NULL)));
    line("high.to.low", (DWORD)CALL(high, 1, F1)(high, (DWORD)send_to(&sends, room, 0, low, NULL)));
    line("low.to.low", (DWORD)CALL(low, 1, F1)(low, (DWORD)send_to(&sends, room, 0, low, NULL)));
    line("same.stage", (DWORD)make_submix(&same, 2, 44100, 0, 1, send_to(&sends, room, 0, low, NULL)));
    destroy(same);
    line("rates", (DWORD)make_submix(&same, 2, 48000, 0, 0, NULL));
    line("to.two.rates", (DWORD)make_source(&voice, 2, 48000, 0, send_to(&sends, room, 0, same, low)));
    destroy(voice);
    line("to.twice", (DWORD)make_source(&voice, 2, 48000, 0, send_to(&sends, room, 0, low, low)));
    destroy(voice);
    line("to.two", (DWORD)make_source(&voice, 2, 48000, 0, send_to(&sends, room, 0, low, high)));
    line("matrix.which", (DWORD)CALL(voice, 16, F5)(voice, 0, 2, 2, (DWORD)&filter, 0));
    line("send.filter.none", (DWORD)CALL(voice, 10, F3)(voice, (DWORD)low, (DWORD)&filter, 0));
    destroy(voice);
    line("send.flag.one", (DWORD)make_source(&voice, 2, 48000, 0, send_to(&sends, room, 1, low, NULL)));
    destroy(voice);
    line("send.flag.filter", (DWORD)make_source(&voice, 2, 48000, 0, send_to(&sends, room, 0x80, low, NULL)));
    line("send.filter", (DWORD)CALL(voice, 10, F3)(voice, (DWORD)low, (DWORD)&filter, 0));
    line("send.filter.null", (DWORD)CALL(voice, 10, F3)(voice, 0, (DWORD)&filter, 0));
    line("send.filter.other", (DWORD)CALL(voice, 10, F3)(voice, (DWORD)high, (DWORD)&filter, 0));
    details_of("send.details", voice);
    /* 送り先のある声は壊せない。 */
    destroy(low);
    details_of("low.kept", low);
    line("low.volume", (DWORD)CALL(low, 12, F2)(low, 0x3F000000, 0));
    destroy(voice);
    line("submix.flag.filter", (DWORD)make_submix(&other, 1, 22050, 8, 0, NULL));
    details_of("submix.filter.details", other);
    line("submix.filter", (DWORD)CALL(other, 8, F2)(other, (DWORD)&filter, 0));
    line("submix.flag.two", (DWORD)make_submix(&voice, 1, 22050, 2, 0, NULL));
    line("submix.volume", (DWORD)CALL(other, 12, F2)(other, 0x3F000000, 0));
    line("submix.rate.odd", (DWORD)make_submix(&voice, 1, 44101, 0, 0, NULL));
    destroy(voice);
    line("master.sends", (DWORD)CALL(master, 1, F1)(master, 0));
    line("master.volume", (DWORD)CALL(master, 12, F2)(master, 0x3F000000, 0));
    line("master.filter", (DWORD)CALL(master, 8, F2)(master, (DWORD)&filter, 0));
    line("submix.empty", (DWORD)(sends.count = 0, CALL(other, 1, F1)(other, (DWORD)&sends)));
    destroy(other);
    destroy(same);
    destroy(low);
    destroy(high);
}

static void regions(void) {
    static const struct { UINT begin, length, loop_begin, loop_length, loops; } shapes[] = {
        {0, 0, 0, 100, 1}, {0, 0, 0, 101, 1}, {0, 0, 99, 1, 1}, {0, 0, 99, 2, 1}, {0, 0, 100, 0, 1}, {0, 0, 100, 1, 1}, {0, 0, 99, 0, 1}, {0, 0, 0, 1, 0}, {0, 0, 1, 0, 0},
        {50, 0, 0, 50, 1}, {50, 0, 0, 51, 1}, {50, 0, 0, 40, 1}, {50, 0, 10, 60, 1}, {50, 0, 60, 0, 1}, {50, 0, 40, 0, 1}, {0, 50, 0, 0, 1}, {0, 50, 50, 0, 1}, {0, 50, 49, 0, 1},
        {0, 50, 40, 20, 1}, {0, 50, 60, 20, 1}, {0, 50, 50, 1, 1}, {0, 50, 49, 1, 1}, {10, 50, 60, 1, 1}, {10, 50, 59, 1, 1}, {99, 1, 0, 0, 0}, {99, 0, 0, 0, 0}, {100, 0, 0, 0, 0}, {0, 100, 0, 0, 0},
        {0, 101, 0, 0, 0}, {0, 1, 0, 0, 254}, {0, 1, 0, 0, 255}, {0, 0xFFFFFFFF, 0, 0, 0}, {1, 0xFFFFFFFF, 0, 0, 0}, {0, 0, 1, 0xFFFFFFFF, 1}};
    Object *voice;
    DWORD i;
    make_source(&voice, 2, 44100, 0, NULL);
    for (i = 0; i < sizeof shapes / sizeof shapes[0]; i++) {
        value("region", shapes[i].begin);
        value(" length", shapes[i].length);
        value(" loop", shapes[i].loop_begin);
        value(" length", shapes[i].loop_length);
        value(" count", shapes[i].loops);
        line(" got", (DWORD)submit(voice, 400, shapes[i].begin, shapes[i].length, shapes[i].loop_begin, shapes[i].loop_length, shapes[i].loops));
        CALL(voice, 22, F0)(voice);
        Sleep(15);
    }
    line("exit.none", (DWORD)CALL(voice, 24, F1)(voice, 0));
    line("submit.most", (DWORD)submit(voice, 0x80000001u, 0, 0, 0, 0, 0));
    destroy(voice);
}

static void life(void) {
    Object *voice;
    Object *second;
    PERFORMANCE performance;
    make_source(&voice, 2, 48000, 0, NULL);
    submit(voice, 8000, 0, 0, 0, 0, 255);
    CALL(voice, 19, F2)(voice, 0, 0);
    Sleep(60);
    CALL(engine, 11, F1)(engine, (DWORD)&performance);
    value("performance glitches", performance.glitches);
    value(" active", performance.active);
    value(" all", performance.all);
    value(" submix", performance.submix);
    value(" resamplers", performance.resamplers);
    value(" matrices", performance.matrices);
    line(" streams", performance.sources);
    CALL(engine, 9, F0)(engine);
    Sleep(60);
    CALL(voice, 20, F2)(voice, 0, 0);
    CALL(voice, 22, F0)(voice);
    Sleep(60);
    {
        STATE state;
        CALL(voice, 25, F2)(voice, (DWORD)&state, 0);
        line("stopped.queued", state.queued);
    }
    line("engine.start", (DWORD)CALL(engine, 8, F0)(engine));
    line("engine.start.again", (DWORD)CALL(engine, 8, F0)(engine));
    Sleep(60);
    state_of("restarted", voice);
    /* 送り手の残る主の声は壊せない。 */
    destroy(master);
    details_of("master.kept", master);
    line("master.second", (DWORD)make_master(&second, 2, 48000));
    destroy(voice);
    destroy(master);
    line("master.anew", (DWORD)make_master(&master, 1, 44100));
    details_of("master.anew", master);
    make_source(&voice, 2, 48000, 0, NULL);
    line("release.with.voices", (DWORD)CALL(engine, 2, F0)(engine));
    engine = NULL;
}

static void creates(const char *module) {
    static const DWORD flags[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x1000, 0x2000, 0x4000, 0x8000, 0x10000, 0x80000000};
    static const DWORD processors[] = {0, 1, 2, 3, 0x80000000, 0xFFFFFFFF};
    HANDLE dll = LoadLibraryA(module);
    CREATE create = (CREATE)GetProcAddress(dll, "XAudio2Create");
    CREATE4 with = (CREATE4)GetProcAddress(dll, "XAudio2CreateWithVersionInfo");
    Object *made;
    DWORD i;
    put(module);
    put("\r\n");
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        made = (Object *)0x55555555;
        value("create flags", flags[i]);
        SetLastError(1234);
        value(" got", (DWORD)create(&made, flags[i], 1));
        value(" error", GetLastError());
        put(made == NULL ? " null\r\n" : made == (Object *)0x55555555 ? " kept\r\n" : " made\r\n");
        if (made != NULL && made != (Object *)0x55555555) {
            CALL(made, 2, F0)(made);
        }
    }
    for (i = 0; i < sizeof processors / sizeof processors[0]; i++) {
        made = (Object *)0x55555555;
        value("create processor", processors[i]);
        value(" got", (DWORD)create(&made, 0, processors[i]));
        put(made == NULL ? " null\r\n" : made == (Object *)0x55555555 ? " kept\r\n" : " made\r\n");
        if (made != NULL && made != (Object *)0x55555555) {
            CALL(made, 2, F0)(made);
        }
    }
    made = NULL;
    line("with.version", (DWORD)with(&made, 0, 1, 0x0A000000));
    if (made != NULL) {
        CALL(made, 2, F0)(made);
    }
    made = NULL;
    line("with.version.zero", (DWORD)with(&made, 0, 1, 0));
    if (made != NULL) {
        CALL(made, 2, F0)(made);
    }
    create(&engine, 0, 1);
}

static void masters(void) {
    static const DWORD categories[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13};
    static const WORD wrong[] = {'n', 'o', 'n', 'e', 0};
    Object *made;
    DWORD i;
    for (i = 0; i < sizeof categories / sizeof categories[0]; i++) {
        made = (Object *)0x55555555;
        value("category", categories[i]);
        value(" got", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&made, 2, 48000, 0, 0, 0, categories[i]));
        put(made == NULL ? " null\r\n" : made == (Object *)0x55555555 ? " kept\r\n" : " made\r\n");
        if (made != NULL && made != (Object *)0x55555555) {
            destroy(made);
        }
    }
    made = NULL;
    line("device.wrong", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&made, 2, 48000, 0, (DWORD)wrong, 0, 6));
    destroy(made);
    for (i = 1; i <= 8; i++) {
        DWORD mask = 0;
        if (make_master(&made, i, 44100) == 0) {
            CALL(made, 19, F1)(made, (DWORD)&mask);
            value("master channels", i);
            value(" mask", mask);
            details_of(" details", made);
            destroy(made);
        }
    }
}

void entry(void) {
    static const char *const modules[] = {"xaudio2_9.dll", "xaudio2_8.dll"};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudioset: start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < 2; i++) {
        creates(modules[i]);
        masters();
        line("master", (DWORD)make_master(&master, 2, 48000));
        matrices();
        deferred();
        graph();
        regions();
        life();
    }
    put("xaudioset: end\r\n");
    ExitProcess(42);
}
