/*
 * XAudio2 2.9 (xaudio2_9.dll の XAudio2Create) の、作る・確かめる・鳴らす・知らせる縦断シナリオ。
 *
 * 書くもの: 引数ごとの答え、声の説明と音量と行列と周波数の比の往復、バッファの数と位置、鳴らし終わるまでの知らせの順。知らせは
 * 鳴らすスレッドで届くので、並びを覚えておき、止めてから書く。拍ごとの知らせは、有ったかどうかだけを書く。
 */
#include "xaudio.h"

IMPORT LONG WINAPI XAudio2Create(void **out, UINT flags, UINT processor);

#pragma pack(push, 1)
typedef struct { WAVE wave; WORD valid; DWORD mask; DWORD kind; BYTE rest[12]; } EXTENSIBLE;
#pragma pack(pop)

static const DWORD IID_XAUDIO2[] = {0x2B02E3CF, 0x4EC32E0B, 0x2A1B45BE, 0x0D21E73F};
static const DWORD IID_UNKNOWN[] = {0, 0, 0xC0, 0x46000000};
static const DWORD IID_OTHER[] = {0x12345678, 0, 0xC0, 0x46000000};

static BYTE pcm[8192];

static float number_of(DWORD bits) {
    union {
        float number;
        DWORD bits;
    } both;
    both.bits = bits;
    return both.number;
}

/* 知らせの並び。初めの四つの知らせの後は、拍ごとの知らせを数えるだけ。 */
static struct {
    char kind;
    DWORD context;
} events[64];
static volatile DWORD event_count;
static volatile DWORD passes;
static volatile DWORD needed;
static volatile DWORD streams_ended;

static void note(char kind, DWORD context) {
    if (event_count < 64) {
        events[event_count].kind = kind;
        events[event_count].context = context;
        event_count++;
    }
}

static void WINAPI pass_start(void *self, UINT bytes) {
    (void)self;
    passes++;
    if (bytes != 0) {
        needed = bytes;
    }
}
static void WINAPI pass_end(void *self) {
    (void)self;
}
static void WINAPI stream_end(void *self) {
    (void)self;
    note('S', 0);
    streams_ended++;
}
static void WINAPI buffer_start(void *self, void *context) {
    (void)self;
    note('b', (DWORD)context);
}
static void WINAPI buffer_end(void *self, void *context) {
    (void)self;
    note('e', (DWORD)context);
}
static void WINAPI loop_end(void *self, void *context) {
    (void)self;
    note('l', (DWORD)context);
}
static void WINAPI voice_error(void *self, void *context, LONG error) {
    (void)self;
    (void)error;
    note('x', (DWORD)context);
}
static void *const callback_table[] = {(void *)pass_start, (void *)pass_end, (void *)stream_end, (void *)buffer_start, (void *)buffer_end, (void *)loop_end, (void *)voice_error};
static struct {
    void *const *v;
} callback = {callback_table};

static void WINAPI engine_start(void *self) {
    (void)self;
}
static void WINAPI engine_end(void *self) {
    (void)self;
}
static void WINAPI engine_error(void *self, LONG error) {
    (void)self;
    (void)error;
}
static void *const engine_table[] = {(void *)engine_start, (void *)engine_end, (void *)engine_error};
static struct {
    void *const *v;
} engine_callback = {engine_table};

static void show_events(const char *name) {
    DWORD i;
    put(name);
    put(" events=");
    for (i = 0; i < event_count; i++) {
        char piece[4];
        piece[0] = events[i].kind;
        piece[1] = (char)('0' + (events[i].context & 15));
        piece[2] = ' ';
        piece[3] = 0;
        put(piece);
    }
    put("\r\n");
    event_count = 0;
    streams_ended = 0;
}

static void state_of(const char *name, Object *voice, UINT flags) {
    STATE state;
    state.context = (void *)0x55555555;
    state.queued = 0x55555555;
    state.played = 0x5555555555555555ull;
    CALL(voice, 25, F2)(voice, (DWORD)&state, flags);
    put(name);
    value(" context", (DWORD)state.context);
    value(" queued", state.queued);
    value(" played", (DWORD)state.played);
    line(" high", (DWORD)(state.played >> 32));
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

static void volume_of(const char *name, Object *voice) {
    float volume = number_of(0x55555555);
    CALL(voice, 13, F1)(voice, (DWORD)&volume);
    line(name, bits_of(volume));
}

static LONG set_volume(Object *voice, DWORD bits, UINT set) {
    return CALL(voice, 12, F2)(voice, bits, set);
}

static void wave_of(WAVE *wave, WORD tag, WORD channels, DWORD rate, WORD bits) {
    wave->tag = tag;
    wave->channels = channels;
    wave->rate = rate;
    wave->align = (WORD)(channels * bits / 8);
    wave->average = rate * wave->align;
    wave->bits = bits;
    wave->extra = 0;
}

static Object *source_with(const char *name, Object *engine, const WAVE *wave, UINT flags, DWORD ratio, const SENDS *sends) {
    Object *voice = (Object *)0x55555555;
    LONG got = CALL(engine, 5, F7)(engine, (DWORD)&voice, (DWORD)wave, flags, ratio, (DWORD)&callback, (DWORD)sends, 0);
    value(name, (DWORD)got);
    put(voice == NULL ? " null\r\n" : voice == (Object *)0x55555555 ? " kept\r\n" : " made\r\n");
    return got == 0 ? voice : NULL;
}

static void destroy(Object *voice) {
    if (voice != NULL) {
        CALL(voice, 18, F0)(voice);
    }
}

static void formats(Object *engine) {
    static const struct {
        WORD tag, channels;
        DWORD rate;
        WORD bits;
    } shapes[] = {{1, 1, 44100, 8}, {1, 2, 44100, 16}, {1, 2, 44100, 24}, {1, 2, 44100, 32}, {1, 2, 44100, 12}, {3, 2, 48000, 32}, {3, 2, 48000, 16}, {3, 2, 48000, 64},
        {1, 0, 44100, 16}, {1, 64, 44100, 16}, {1, 65, 44100, 16}, {1, 2, 999, 16}, {1, 2, 1000, 16}, {1, 2, 200000, 16}, {1, 2, 200001, 16}, {0x55, 2, 44100, 16}, {0x11, 1, 22050, 4}, {6, 1, 8000, 8}};
    WAVE wave;
    EXTENSIBLE wide;
    DWORD i;
    for (i = 0; i < sizeof shapes / sizeof shapes[0]; i++) {
        wave_of(&wave, shapes[i].tag, shapes[i].channels, shapes[i].rate, shapes[i].bits);
        value("format tag", shapes[i].tag);
        value(" channels", shapes[i].channels);
        value(" rate", shapes[i].rate);
        value(" bits", shapes[i].bits);
        destroy(source_with(" got", engine, &wave, 0, 0x40000000, NULL));
    }
    wave_of(&wave, 1, 2, 44100, 16);
    wave.average = 1;
    destroy(source_with("format.average", engine, &wave, 0, 0x40000000, NULL));
    wave_of(&wave, 1, 2, 44100, 16);
    wave.align = 3;
    destroy(source_with("format.align", engine, &wave, 0, 0x40000000, NULL));
    wave_of(&wide.wave, 0xFFFE, 2, 48000, 32);
    wide.wave.extra = 22;
    wide.valid = 32;
    wide.mask = 3;
    wide.kind = 3;
    for (i = 0; i < 12; i++) {
        static const BYTE tail[] = {0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71};
        wide.rest[i] = tail[i];
    }
    destroy(source_with("format.extensible", engine, &wide.wave, 0, 0x40000000, NULL));
    wide.kind = 1;
    destroy(source_with("format.extensible.pcm", engine, &wide.wave, 0, 0x40000000, NULL));
    wide.mask = 0;
    destroy(source_with("format.extensible.mask", engine, &wide.wave, 0, 0x40000000, NULL));
    wide.wave.extra = 0;
    destroy(source_with("format.extensible.short", engine, &wide.wave, 0, 0x40000000, NULL));
    wave_of(&wave, 1, 2, 44100, 16);
    destroy(source_with("ratio.zero", engine, &wave, 0, 0, NULL));
    destroy(source_with("ratio.least", engine, &wave, 0, 0x3A800000, NULL));
    destroy(source_with("ratio.under", engine, &wave, 0, 0x3A7FFFFF, NULL));
    destroy(source_with("ratio.most", engine, &wave, 0, 0x44800000, NULL));
    destroy(source_with("ratio.over", engine, &wave, 0, 0x44800001, NULL));
    destroy(source_with("ratio.negative", engine, &wave, 0, 0xBF800000, NULL));
    destroy(source_with("flags.nopitch", engine, &wave, 2, 0x40000000, NULL));
    destroy(source_with("flags.nosrc", engine, &wave, 4, 0x40000000, NULL));
    destroy(source_with("flags.filter", engine, &wave, 8, 0x40000000, NULL));
    destroy(source_with("flags.one", engine, &wave, 1, 0x40000000, NULL));
    destroy(source_with("flags.sixteen", engine, &wave, 16, 0x40000000, NULL));
    destroy(source_with("format.null", engine, NULL, 0, 0x40000000, NULL));
}

static LONG submit(Object *voice, UINT flags, UINT bytes, UINT begin, UINT length, UINT loop_begin, UINT loop_length, UINT loops, DWORD context) {
    BUFFER buffer;
    buffer.flags = flags;
    buffer.bytes = bytes;
    buffer.data = pcm;
    buffer.begin = begin;
    buffer.length = length;
    buffer.loop_begin = loop_begin;
    buffer.loop_length = loop_length;
    buffer.loops = loops;
    buffer.context = (void *)context;
    return CALL(voice, 21, F2)(voice, (DWORD)&buffer, 0);
}

static void submits(Object *voice) {
    static const BUFFER buffer = {0, 400, NULL, 0, 0, 0, 0, 0, NULL};
    DWORD i;
    line("submit.none", (DWORD)submit(voice, 0, 0, 0, 0, 0, 0, 0, 1));
    line("submit.odd", (DWORD)submit(voice, 0, 402, 0, 0, 0, 0, 0, 1));
    line("submit.past", (DWORD)submit(voice, 0, 400, 100, 0, 0, 0, 0, 1));
    line("submit.length", (DWORD)submit(voice, 0, 400, 50, 51, 0, 0, 0, 1));
    line("submit.loop.zero", (DWORD)submit(voice, 0, 400, 0, 0, 10, 0, 0, 1));
    line("submit.loop.past", (DWORD)submit(voice, 0, 400, 0, 0, 10, 91, 1, 1));
    line("submit.loop.before", (DWORD)submit(voice, 0, 400, 50, 0, 10, 10, 1, 1));
    line("submit.loop.count", (DWORD)submit(voice, 0, 400, 0, 0, 0, 0, 256, 1));
    line("submit.flags", (DWORD)submit(voice, 1, 400, 0, 0, 0, 0, 0, 1));
    line("submit.nodata", (DWORD)CALL(voice, 21, F2)(voice, (DWORD)&buffer, 0));
    line("submit.nobuffer", (DWORD)CALL(voice, 21, F2)(voice, 0, 0));
    state_of("submit.state", voice, 0);
    for (i = 0; i < 66; i++) {
        LONG got = submit(voice, 0, 400, 0, 0, 0, 0, 0, 2);
        if (got != 0) {
            value("submit.full", i);
            line(" got", (DWORD)got);
            break;
        }
    }
    line("flush", (DWORD)CALL(voice, 22, F0)(voice));
    Sleep(60);
    state_of("flush.state", voice, 0);
    show_events("flush");
}

static void wait(Object *voice, DWORD ends) {
    DWORD i;
    for (i = 0; i < 300 && streams_ended < ends; i++) {
        Sleep(10);
    }
    Sleep(50);
    (void)voice;
}

static void play(Object *voice) {
    line("start", (DWORD)CALL(voice, 19, F2)(voice, 0, 0));
    line("start.again", (DWORD)CALL(voice, 19, F2)(voice, 0, 0));
    line("start.flag", (DWORD)CALL(voice, 19, F2)(voice, 1, 0));
    submit(voice, 0, 4000, 0, 0, 0, 0, 0, 1);
    submit(voice, 0x40, 4000, 100, 300, 0, 0, 0, 2);
    wait(voice, 1);
    show_events("two");
    state_of("two.state", voice, 0);
    submit(voice, 0x40, 4000, 0, 0, 0, 0, 0, 3);
    submit(voice, 0x40, 4000, 0, 0, 0, 0, 0, 4);
    wait(voice, 2);
    show_events("ends");
    submit(voice, 0x40, 4000, 0, 0, 100, 200, 3, 5);
    wait(voice, 1);
    show_events("loops");
    submit(voice, 0x40, 4000, 0, 0, 0, 0, 255, 6);
    Sleep(100);
    line("exitloop", (DWORD)CALL(voice, 24, F1)(voice, 0));
    wait(voice, 1);
    value("exitloop.events", event_count != 0);
    line(" last", event_count == 0 ? 0 : (DWORD)events[event_count - 1].kind);
    event_count = 0;
    streams_ended = 0;
    submit(voice, 0, 4000, 0, 0, 0, 0, 0, 7);
    line("discontinuity", (DWORD)CALL(voice, 23, F0)(voice));
    wait(voice, 1);
    show_events("discontinuity");
    line("discontinuity.empty", (DWORD)CALL(voice, 23, F0)(voice));
    Sleep(60);
    show_events("discontinuity.empty");
    submit(voice, 0, 400, 0, 0, 0, 0, 0, 8);
    Sleep(100);
    state_of("tail.state", voice, 0);
    state_of("tail.state.nosamples", voice, 0x100);
    line("stop", (DWORD)CALL(voice, 20, F2)(voice, 0, 0));
    line("stop.tails", (DWORD)CALL(voice, 20, F2)(voice, 0x20, 0));
    line("stop.flag", (DWORD)CALL(voice, 20, F2)(voice, 1, 0));
    show_events("tail");
    submit(voice, 0, 4000, 0, 0, 0, 0, 0, 9);
    submit(voice, 0, 4000, 0, 0, 0, 0, 0, 10);
    Sleep(60);
    state_of("stopped.state", voice, 0);
    show_events("stopped");
    CALL(voice, 22, F0)(voice);
    Sleep(60);
    state_of("flushed.state", voice, 0);
    show_events("flushed");
    CALL(voice, 19, F2)(voice, 0, 0);
    submit(voice, 0, 8000, 0, 0, 0, 0, 255, 11);
    submit(voice, 0, 4000, 0, 0, 0, 0, 0, 12);
    Sleep(60);
    CALL(voice, 22, F0)(voice);
    Sleep(60);
    CALL(voice, 20, F2)(voice, 0, 0);
    show_events("flush.playing");
    CALL(voice, 22, F0)(voice);
    Sleep(60);
    show_events("flush.after");
}

static void settings(Object *voice, Object *master) {
    static const DWORD volumes[] = {0x3F000000, 0, 0xBF800000, 0x4B800000, 0x4B800001, 0xCB800001, 0x7FC00000, 0x7F800000, 0x3F800000};
    static const DWORD ratios[] = {0x3FC00000, 0x40000000, 0x40000001, 0x3A800000, 0x3A7FFFFF, 0, 0xBF800000, 0x3F800000};
    static float levels[8] = {0.5f, 0.25f, 0.125f, 1.0f, 2.0f, 3.0f, 4.0f, 5.0f};
    FILTER filter = {0, 0.5f, 1.0f};
    DWORD i;
    volume_of("volume.first", voice);
    for (i = 0; i < sizeof volumes / sizeof volumes[0]; i++) {
        value("volume asked", volumes[i]);
        value(" got", (DWORD)set_volume(voice, volumes[i], 0));
        volume_of(" now", voice);
    }
    for (i = 0; i < sizeof ratios / sizeof ratios[0]; i++) {
        float now = 0;
        value("ratio asked", ratios[i]);
        value(" got", (DWORD)CALL(voice, 26, F2)(voice, ratios[i], 0));
        Sleep(40);
        CALL(voice, 27, F1)(voice, (DWORD)&now);
        line(" now", bits_of(now));
    }
    line("rate", (DWORD)CALL(voice, 28, F1)(voice, 22050));
    line("rate.low", (DWORD)CALL(voice, 28, F1)(voice, 999));
    line("rate.high", (DWORD)CALL(voice, 28, F1)(voice, 200001));
    details_of("rate.details", voice);
    line("rate.back", (DWORD)CALL(voice, 28, F1)(voice, 44100));
    line("levels", (DWORD)CALL(voice, 14, F3)(voice, 2, (DWORD)levels, 0));
    line("levels.count", (DWORD)CALL(voice, 14, F3)(voice, 1, (DWORD)levels, 0));
    line("levels.null", (DWORD)CALL(voice, 14, F3)(voice, 2, 0, 0));
    levels[0] = levels[1] = levels[2] = 9.0f;
    CALL(voice, 15, F2)(voice, 2, (DWORD)levels);
    value("levels.now", bits_of(levels[0]));
    value(",", bits_of(levels[1]));
    line(",", bits_of(levels[2]));
    for (i = 0; i < 2; i++) {
        DWORD k;
        for (k = 0; k < 8; k++) {
            levels[k] = 9.0f;
        }
        CALL(voice, 17, F4)(voice, i == 0 ? 0 : (DWORD)master, 2, 2, (DWORD)levels);
        put("matrix");
        for (k = 0; k < 5; k++) {
            value(" ", bits_of(levels[k]));
        }
        put("\r\n");
        levels[0] = 0.5f;
        levels[1] = 0.25f;
        levels[2] = 0.125f;
        levels[3] = 1.0f;
        line("matrix.set", (DWORD)CALL(voice, 16, F5)(voice, i == 0 ? 0 : (DWORD)master, 2, 2, (DWORD)levels, 0));
    }
    line("matrix.shape", (DWORD)CALL(voice, 16, F5)(voice, 0, 1, 2, (DWORD)levels, 0));
    line("matrix.to", (DWORD)CALL(voice, 16, F5)(voice, 0, 2, 3, (DWORD)levels, 0));
    line("matrix.self", (DWORD)CALL(voice, 16, F5)(voice, (DWORD)voice, 2, 2, (DWORD)levels, 0));
    line("filter", (DWORD)CALL(voice, 8, F2)(voice, (DWORD)&filter, 0));
}

void entry(void) {
    Object *other = NULL;
    Object *second = NULL;
    Object *submix = NULL;
    Object *voice;
    Object *filtered;
    SEND to[2];
    SENDS sends;
    WAVE wave;
    FILTER filter = {0, 0.5f, 1.0f};
    PERFORMANCE performance;
    DWORD mask = 0x55555555;
    float number;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudio: start\r\n");
    for (i = 0; i < sizeof pcm; i++) {
        pcm[i] = 0;
    }
    CoInitialize(NULL);
    line("create.null", (DWORD)XAudio2Create(NULL, 0, 1));
    line("create.flags", (DWORD)XAudio2Create((void **)&other, 0x10, 1));
    line("create.processor", (DWORD)XAudio2Create((void **)&other, 0, 0));
    if (other != NULL) {
        line("release.processor", (DWORD)CALL(other, 2, F0)(other));
    }
    line("create", (DWORD)XAudio2Create((void **)&engine, 0, 1));
    if (engine == NULL) {
        ExitProcess(1);
    }
    other = (Object *)0x55555555;
    value("query", (DWORD)CALL(engine, 0, F2)(engine, (DWORD)IID_XAUDIO2, (DWORD)&other));
    put(other == engine ? " same\r\n" : " other\r\n");
    value("query.unknown", (DWORD)CALL(engine, 0, F2)(engine, (DWORD)IID_UNKNOWN, (DWORD)&other));
    put(other == engine ? " same\r\n" : " other\r\n");
    value("query.other", (DWORD)CALL(engine, 0, F2)(engine, (DWORD)IID_OTHER, (DWORD)&other));
    put(other == NULL ? " null\r\n" : " kept\r\n");
    line("addref", (DWORD)CALL(engine, 1, F0)(engine));
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    line("register", (DWORD)CALL(engine, 3, F1)(engine, (DWORD)&engine_callback));
    line("register.again", (DWORD)CALL(engine, 3, F1)(engine, (DWORD)&engine_callback));
    line("register.null", (DWORD)CALL(engine, 3, F1)(engine, 0));
    CALL(engine, 4, F1)(engine, (DWORD)&engine_callback);
    wave_of(&wave, 1, 2, 44100, 16);
    source_with("source.nomaster", engine, &wave, 0, 0x40000000, NULL);
    line("submix.nomaster", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&submix, 2, 44100, 0, 0, 0, 0));
    line("master.channels", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 65, 44100, 0, 0, 0, 6));
    line("master.rate", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 999, 0, 0, 0, 6));
    line("master.rate.high", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 200001, 0, 0, 0, 6));
    line("master.flags", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 44100, 1, 0, 0, 6));
    line("master.null", (DWORD)CALL(engine, 7, F7)(engine, 0, 2, 44100, 0, 0, 0, 6));
    line("master", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6));
    if (master == NULL) {
        ExitProcess(2);
    }
    line("master.again", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&second, 2, 48000, 0, 0, 0, 6));
    details_of("master.details", master);
    value("master.mask", (DWORD)CALL(master, 19, F1)(master, (DWORD)&mask));
    line(" mask", mask);
    volume_of("master.volume", master);
    line("submix", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&submix, 2, 44100, 0, 0, 0, 0));
    details_of("submix.details", submix);
    line("submix.bad", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&second, 0, 44100, 0, 0, 0, 0));
    formats(engine);
    voice = source_with("source", engine, &wave, 0, 0x40000000, NULL);
    details_of("source.details", voice);
    state_of("source.state", voice, 0);
    settings(voice, master);
    submits(voice);
    play(voice);
    to[0].flags = 0;
    to[0].voice = submix;
    to[1].flags = 0;
    to[1].voice = master;
    sends.count = 2;
    sends.sends = to;
    line("sends.two", (DWORD)CALL(voice, 1, F1)(voice, (DWORD)&sends));
    line("matrix.ambiguous", (DWORD)CALL(voice, 16, F5)(voice, 0, 2, 2, (DWORD)&number, 0));
    sends.count = 1;
    line("sends.rate", (DWORD)CALL(voice, 1, F1)(voice, (DWORD)&sends));
    sends.count = 0;
    line("sends.none", (DWORD)CALL(voice, 1, F1)(voice, (DWORD)&sends));
    line("sends.master", (DWORD)CALL(voice, 1, F1)(voice, 0));
    CALL(submix, 18, F0)(submix);
    filtered = source_with("filtered", engine, &wave, 8, 0x40000000, NULL);
    line("filter.set", (DWORD)CALL(filtered, 8, F2)(filtered, (DWORD)&filter, 0));
    filter.frequency = 1.5f;
    line("filter.high", (DWORD)CALL(filtered, 8, F2)(filtered, (DWORD)&filter, 0));
    filter.frequency = 0.0f;
    CALL(filtered, 9, F1)(filtered, (DWORD)&filter);
    value("filter.now", filter.kind);
    value(" frequency", bits_of(filter.frequency));
    line(" q", bits_of(filter.one_over_q));
    set_volume(filtered, 0x3F000000, 7);
    volume_of("set.volume", filtered);
    line("commit", (DWORD)CALL(engine, 10, F1)(engine, 7));
    Sleep(60);
    volume_of("commit.volume", filtered);
    line("commit.none", (DWORD)CALL(engine, 10, F1)(engine, 9));
    line("commit.all", (DWORD)CALL(engine, 10, F1)(engine, 0));
    line("set.all", (DWORD)set_volume(filtered, 0x3F000000, 0xFFFFFFFFu));
    destroy(filtered);
    CALL(engine, 11, F1)(engine, (DWORD)&performance);
    value("performance.active", performance.active);
    line(" all", performance.all);
    CALL(engine, 9, F0)(engine);
    line("engine.start", (DWORD)CALL(engine, 8, F0)(engine));
    value("passes", passes != 0);
    line(" needed", needed);
    destroy(voice);
    destroy(master);
    line("master.anew", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 0, 0, 0, 0, 0, 6));
    details_of("master.default", master);
    line("last.release", (DWORD)CALL(engine, 2, F0)(engine));
    put("xaudio: end\r\n");
    ExitProcess(42);
}
