#include "wasapi.h"
/*
 * IAudioClient::GetService の時計と音量: IAudioClock・IAudioClock2・ISimpleAudioVolume・IAudioStreamVolume の照会と参照の数、
 * 各方法の答えと引数の誤り。混ぜる形式は 48000 Hz・2 チャンネル・32 ビットの浮動小数点。位置と時刻の値は走るたびに違うので、
 * 大小の関係だけを出す。
 */

int _fltused = 0;

typedef unsigned long long WIDE;
typedef DWORD(WINAPI *BUFFER)(void *object, DWORD frames, void **out);
typedef DWORD(WINAPI *SERVICE)(void *object, const GUID *iid, void **out);
typedef DWORD(WINAPI *WIDE_OUT)(void *object, WIDE *out);
typedef DWORD(WINAPI *POSITION)(void *object, WIDE *position, WIDE *time);
typedef DWORD(WINAPI *SET_MASTER)(void *object, float level, const GUID *context);
typedef DWORD(WINAPI *GET_LEVEL)(void *object, float *level);
typedef DWORD(WINAPI *SET_MUTE)(void *object, BOOL mute, const GUID *context);
typedef DWORD(WINAPI *GET_MUTE)(void *object, BOOL *mute);
typedef DWORD(WINAPI *SET_CHANNEL)(void *object, DWORD channel, float level);
typedef DWORD(WINAPI *GET_CHANNEL)(void *object, DWORD channel, float *level);
typedef DWORD(WINAPI *SET_ALL)(void *object, DWORD count, const float *levels);
typedef DWORD(WINAPI *GET_ALL)(void *object, DWORD count, float *levels);

static const GUID IID_CLOCK = {0xcd63314fu, 0x3fba, 0x4a1b, {0x81, 0x2c, 0xef, 0x96, 0x35, 0x87, 0x28, 0xe7}};
static const GUID IID_CLOCK2 = {0x6f49ff73u, 0x6727, 0x49ac, {0xa0, 0x08, 0xd9, 0x8c, 0xf5, 0xe7, 0x00, 0x48}};
static const GUID IID_SIMPLE = {0x87ce5498u, 0x68d6, 0x44e5, {0x92, 0x15, 0x6d, 0xa4, 0x7e, 0xf8, 0x83, 0xd8}};
static const GUID IID_STREAM_VOLUME = {0x93014887u, 0x242d, 0x4068, {0x8a, 0x15, 0xcf, 0x5e, 0x93, 0xb9, 0x0f, 0xe3}};

static DWORD bits(float value) {
    union { float f; DWORD word; } both;
    both.f = value;
    return both.word;
}

static float real(DWORD word) {
    union { float f; DWORD word; } both;
    both.word = word;
    return both.f;
}

static FORMAT *mix;

/* 用意した共有の流れ。 */
static void *stream(DWORD flags) {
    void *client = speaker();
    SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix);
    line("initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 1000000, 0, mix, NULL));
    SetLastError(1234u);
    return client;
}

static void *service(const char *name, void *client, const GUID *iid) {
    void *found = KEPT;
    answer(name, SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, iid, &found));
    pointer("made", found);
    return found;
}

/* IAudioClock2 の面から照会できるもの。 */
static void faces2(void *object) {
    static const GUID *const WANTED[] = {&IID_UNKNOWN, &IID_CLOCK, &IID_CLOCK2};
    static const char *const NAMES[] = {"clock2.unknown", "clock2.clock", "clock2.clock2"};
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *found = KEPT;
        SetLastError(1234u);
        answer(NAMES[i], SLOT(QUERY, object, QUERY_INTERFACE)(object, WANTED[i], &found));
        pointer(found == object ? "itself" : "other", found);
        if (usable(found)) {
            release(found);
        }
    }
}

/* `object` の面と参照の数、二度目の GetService が同じ物か。 */
static void shared(const char *name, void *client, void *object, const GUID *own) {
    static const GUID *const WANTED[] = {&IID_UNKNOWN, &IID_CLOCK, &IID_CLOCK2, &IID_SIMPLE, &IID_STREAM_VOLUME, &IID_CLIENT, &IID_RENDER};
    static const char *const NAMES[] = {"unknown", "clock", "clock2", "simple", "streamvolume", "client", "render"};
    void *again = KEPT;
    DWORD i;
    put(name);
    put(".faces\r\n");
    line("  add", SLOT(PLAIN, object, ADD_REF)(object));
    line("  release", release(object));
    line("  client.add", SLOT(PLAIN, client, ADD_REF)(client));
    line("  client.release", release(client));
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *found = KEPT;
        put("  ");
        SetLastError(1234u);
        answer(NAMES[i], SLOT(QUERY, object, QUERY_INTERFACE)(object, WANTED[i], &found));
        pointer(found == object ? "itself" : "other", found);
        if (usable(found)) {
            line("  add", SLOT(PLAIN, found, ADD_REF)(found));
            release(found);
            release(found);
        }
    }
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, own, &again);
    line("  same", again == object);
    if (usable(again)) {
        line("  counted", release(again));
    }
    SetLastError(1234u);
}

static void position(const char *name, void *clock, WIDE *kept) {
    WIDE at = 0x55, when = 0x66;
    DWORD result = SLOT(POSITION, clock, 4)(clock, &at, &when);
    put(name);
    put("\r\n");
    line("  position", result);
    line("  zero", at == 0);
    line("  advanced", at > *kept);
    line("  back", at < *kept);
    line("  timed", when != 0 && when != 0x66);
    *kept = at;
}

static void clock(void) {
    void *client = stream(0), *object, *second = KEPT, *render = KEPT;
    WIDE frequency = 0x55, last = 0, at = 0x55;
    DWORD characteristics = 0x55;
    object = service("clock", client, &IID_CLOCK);
    if (!usable(object)) {
        return;
    }
    shared("clock", client, object, &IID_CLOCK);
    line("frequency", SLOT(WIDE_OUT, object, 3)(object, &frequency));
    line("  low", (DWORD)frequency);
    line("  high", (DWORD)(frequency >> 32));
    line("characteristics", SLOT(WORD_OUT, object, 5)(object, &characteristics));
    line("  value", characteristics);
    line("null.frequency", SLOT(WIDE_OUT, object, 3)(object, NULL));
    line("null.position", SLOT(POSITION, object, 4)(object, NULL, NULL));
    line("null.characteristics", SLOT(WORD_OUT, object, 5)(object, NULL));
    line("untimed", SLOT(POSITION, object, 4)(object, &at, NULL));
    line("  zero", at == 0);
    position("before", object, &last);
    SLOT(QUERY, object, QUERY_INTERFACE)(object, &IID_CLOCK2, &second);
    if (usable(second)) {
        WIDE frames = 0x55, when = 0x66;
        line("device.before", SLOT(POSITION, second, 3)(second, &frames, &when));
        line("  zero", frames == 0);
        line("  timed", when != 0 && when != 0x66);
        line("null.device", SLOT(POSITION, second, 3)(second, NULL, &when));
        line("null.device.time", SLOT(POSITION, second, 3)(second, &frames, NULL));
    }
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    if (usable(render)) {
        void *buffer = NULL;
        line("buffer", SLOT(BUFFER, render, RENDER_GET_BUFFER)(render, 4800, &buffer));
        SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 4800, 2);
        position("filled", object, &last);
        line("start", SLOT(PLAIN, client, CLIENT_START)(client));
        Sleep(50);
        position("running", object, &last);
        Sleep(300);
        position("drained", object, &last);
        line("  whole", last == 4800 * 8);
        Sleep(100);
        position("idle", object, &last);
        line("stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
        position("stopped", object, &last);
        Sleep(50);
        position("stopped.later", object, &last);
        line("reset", SLOT(PLAIN, client, CLIENT_RESET)(client));
        position("after.reset", object, &last);
        release(render);
    }
    if (usable(second)) {
        release(second);
    }
    line("release.client", release(client));
    line("orphan.frequency", SLOT(WIDE_OUT, object, 3)(object, &frequency));
    position("orphan", object, &last);
    line("release.object", release(object));
    SetLastError(1234u);
}

static void master(void *object, const char *name, DWORD level) {
    float now = real(0x55u);
    put(name);
    put("\r\n");
    line("  given", level);
    line("  set", SLOT(SET_MASTER, object, 3)(object, real(level), NULL));
    line("  get", SLOT(GET_LEVEL, object, 4)(object, &now));
    line("  now", bits(now));
}

static void simple(void) {
    void *client = stream(0), *object;
    BOOL muted = 0x55;
    object = service("simple", client, &IID_SIMPLE);
    if (!usable(object)) {
        return;
    }
    shared("simple", client, object, &IID_SIMPLE);
    master(object, "initial.one", 0x3f800000u);
    master(object, "half", 0x3f000000u);
    master(object, "zero", 0);
    master(object, "third", 0x3eaaaaabu);
    master(object, "negative", 0xbf000000u);
    master(object, "above", 0x3fc00000u);
    master(object, "nan", 0x7fc00000u);
    master(object, "minus.zero", 0x80000000u);
    line("mute.get", SLOT(GET_MUTE, object, 6)(object, &muted));
    line("  value", (DWORD)muted);
    line("mute.set", SLOT(SET_MUTE, object, 5)(object, TRUE, NULL));
    line("mute.again", SLOT(SET_MUTE, object, 5)(object, TRUE, NULL));
    SLOT(GET_MUTE, object, 6)(object, &muted);
    line("  value", (DWORD)muted);
    line("mute.two", SLOT(SET_MUTE, object, 5)(object, 2, NULL));
    SLOT(GET_MUTE, object, 6)(object, &muted);
    line("  value", (DWORD)muted);
    line("mute.off", SLOT(SET_MUTE, object, 5)(object, FALSE, NULL));
    line("null.level", SLOT(GET_LEVEL, object, 4)(object, NULL));
    line("null.mute", SLOT(GET_MUTE, object, 6)(object, NULL));
    master(object, "restored", 0x3f800000u);
    line("release.client", release(client));
    line("orphan.get", SLOT(GET_MUTE, object, 6)(object, &muted));
    line("release.object", release(object));
    SetLastError(1234u);
}

static void channels(void *object, const char *name) {
    float levels[3] = {0, 0, 0};
    put(name);
    put("\r\n");
    line("  all", SLOT(GET_ALL, object, 7)(object, 2, levels));
    line("  left", bits(levels[0]));
    line("  right", bits(levels[1]));
}

static void volume(DWORD flags) {
    void *client = stream(flags), *object;
    DWORD count = 0x55, i;
    float level = real(0x55u), pair[3];
    static const DWORD GIVEN[] = {0, 0x3f000000u, 0xbf000000u, 0x3fc00000u, 0x7fc00000u};
    object = service("streamvolume", client, &IID_STREAM_VOLUME);
    if (!usable(object)) {
        line("release.client", release(client));
        return;
    }
    shared("streamvolume", client, object, &IID_STREAM_VOLUME);
    line("count", SLOT(WORD_OUT, object, 3)(object, &count));
    line("  value", count);
    channels(object, "initial");
    for (i = 0; i < sizeof GIVEN / sizeof GIVEN[0]; i++) {
        line("set", GIVEN[i]);
        line("  result", SLOT(SET_CHANNEL, object, 4)(object, 1, real(GIVEN[i])));
        channels(object, "  after");
    }
    line("set.index", SLOT(SET_CHANNEL, object, 4)(object, 2, real(0x3f000000u)));
    line("get.index", SLOT(GET_CHANNEL, object, 5)(object, 2, &level));
    line("  value", bits(level));
    line("get.right", SLOT(GET_CHANNEL, object, 5)(object, 1, &level));
    line("  value", bits(level));
    pair[0] = real(0x3e800000u);
    pair[1] = real(0x3f400000u);
    pair[2] = real(0x3f800000u);
    line("all.set", SLOT(SET_ALL, object, 6)(object, 2, pair));
    channels(object, "  after");
    line("all.short", SLOT(SET_ALL, object, 6)(object, 1, pair));
    line("all.long", SLOT(SET_ALL, object, 6)(object, 3, pair));
    pair[1] = real(0x3fc00000u);
    line("all.bad", SLOT(SET_ALL, object, 6)(object, 2, pair));
    channels(object, "  after");
    line("get.short", SLOT(GET_ALL, object, 7)(object, 1, pair));
    line("get.long", SLOT(GET_ALL, object, 7)(object, 3, pair));
    line("null.count", SLOT(WORD_OUT, object, 3)(object, NULL));
    line("null.get", SLOT(GET_CHANNEL, object, 5)(object, 0, NULL));
    line("null.set.all", SLOT(SET_ALL, object, 6)(object, 2, NULL));
    line("null.get.all", SLOT(GET_ALL, object, 7)(object, 2, NULL));
    line("release.client", release(client));
    line("orphan.count", SLOT(WORD_OUT, object, 3)(object, &count));
    line("release.object", release(object));
    SetLastError(1234u);
}

static void early(void) {
    void *client = speaker();
    static const GUID *const IIDS[] = {&IID_CLOCK, &IID_SIMPLE, &IID_STREAM_VOLUME};
    static const char *const NAMES[] = {"early.clock", "early.simple", "early.streamvolume"};
    DWORD i;
    for (i = 0; i < 3; i++) {
        service(NAMES[i], client, IIDS[i]);
    }
    release(client);
    SetLastError(1234u);
}

/* 別の形式の流れの時計の刻み。 */
static void format(const char *name, DWORD rate, unsigned short width) {
    void *client = speaker(), *object, *render = KEPT, *buffer = NULL;
    FORMAT wanted = *mix;
    WIDE frequency = 0x55, at = 0x55;
    DWORD size = 0x55;
    wanted.tag = 1;
    wanted.rate = rate;
    wanted.bits = width;
    wanted.align = (unsigned short)(wanted.channels * width / 8);
    wanted.average = rate * wanted.align;
    wanted.extra = 0;
    put(name);
    put("\r\n");
    line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0x88000000u, 1000000, 0, &wanted, NULL));
    SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &size);
    object = service("  clock", client, &IID_CLOCK);
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    if (usable(object) && usable(render)) {
        line("  frequency", SLOT(WIDE_OUT, object, 3)(object, &frequency));
        line("  value", (DWORD)frequency);
        line("  buffer", SLOT(BUFFER, render, RENDER_GET_BUFFER)(render, 1000, &buffer));
        SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 1000, 2);
        SLOT(PLAIN, client, CLIENT_START)(client);
        Sleep(400);
        SLOT(POSITION, object, 4)(object, &at, NULL);
        line("  drained", (DWORD)at);
        SLOT(PLAIN, client, CLIENT_STOP)(client);
        release(render);
        release(object);
    }
    release(client);
    SetLastError(1234u);
}

/* 鳴っている間の位置と、溜まりと、装置の位置の関係。 */
static void running(void) {
    void *client = stream(0), *object = KEPT, *second = KEPT, *render = KEPT, *buffer = NULL;
    DWORD i, padding = 0, agreed = 0, whole = 0, ahead = 0, ordered = 0;
    WIDE at = 0, frames = 0, when = 0, earlier = 0;
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, &IID_CLOCK, &object);
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    SLOT(QUERY, object, QUERY_INTERFACE)(object, &IID_CLOCK2, &second);
    if (!usable(second) || !usable(render)) {
        return;
    }
    faces2(second);
    SLOT(BUFFER, render, RENDER_GET_BUFFER)(render, 4800, &buffer);
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 4800, 2);
    SLOT(PLAIN, client, CLIENT_START)(client);
    Sleep(30);
    for (i = 0; i < 20; i++) {
        DWORD before;
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &before);
        SLOT(POSITION, object, 4)(object, &at, &when);
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &padding);
        if (before == padding && (DWORD)at == (4800 - padding) * 8) {
            agreed++;
        }
        if ((DWORD)at % 3840 == 0) {
            whole++;
        }
        if (when >= earlier) {
            ordered++;
        }
        earlier = when;
        Sleep(1);
    }
    line("agreed", agreed >= 18);
    line("whole.periods", whole == 20);
    line("ordered", ordered == 20);
    Sleep(400);
    SLOT(POSITION, object, 4)(object, &at, &when);
    SLOT(POSITION, second, 3)(second, &frames, &when);
    line("drained.position", (DWORD)at);
    line("device.ahead", frames > 4800);
    line("device.periods", (DWORD)frames % 480);
    earlier = frames;
    Sleep(100);
    SLOT(POSITION, second, 3)(second, &frames, &when);
    line("device.advances", frames > earlier);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    SLOT(POSITION, second, 3)(second, &earlier, &when);
    Sleep(100);
    SLOT(POSITION, second, 3)(second, &frames, &when);
    line("device.stopped", frames == earlier);
    ahead = frames != 0;
    line("device.kept", ahead);
    SLOT(PLAIN, client, CLIENT_RESET)(client);
    SLOT(POSITION, second, 3)(second, &frames, &when);
    line("device.reset", frames == 0);
    release(second);
    release(render);
    release(object);
    release(client);
    SetLastError(1234u);
}

/* 音量を分け合う相手: 別のクライアント、手放した後の新しいクライアント、別のセッション。 */
static void sessions(void) {
    static const GUID OTHER = {0x12345678u, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}};
    void *first = stream(0), *second = stream(0), *third, *one = KEPT, *two = KEPT, *three = KEPT;
    float now = real(0x55u);
    BOOL muted = 0x55;
    SLOT(SERVICE, first, CLIENT_GET_SERVICE)(first, &IID_SIMPLE, &one);
    SLOT(SET_MASTER, one, 3)(one, real(0x3e800000u), NULL);
    SLOT(SET_MUTE, one, 5)(one, TRUE, NULL);
    SLOT(SERVICE, second, CLIENT_GET_SERVICE)(second, &IID_SIMPLE, &two);
    line("shared.same", one == two);
    line("shared.get", SLOT(GET_LEVEL, two, 4)(two, &now));
    line("  now", bits(now));
    SLOT(GET_MUTE, two, 6)(two, &muted);
    line("  muted", (DWORD)muted);
    third = speaker();
    line("other.initialize", SLOT(INITIALIZE, third, CLIENT_INITIALIZE)(third, 0, 0, 1000000, 0, mix, &OTHER));
    SLOT(SERVICE, third, CLIENT_GET_SERVICE)(third, &IID_SIMPLE, &three);
    SLOT(GET_LEVEL, three, 4)(three, &now);
    line("other.now", bits(now));
    release(one);
    release(two);
    release(three);
    release(first);
    release(second);
    release(third);
    first = stream(0);
    one = KEPT;
    SLOT(SERVICE, first, CLIENT_GET_SERVICE)(first, &IID_SIMPLE, &one);
    SLOT(GET_LEVEL, one, 4)(one, &now);
    line("again.now", bits(now));
    SLOT(GET_MUTE, one, 6)(one, &muted);
    line("again.muted", (DWORD)muted);
    SLOT(SET_MASTER, one, 3)(one, real(0x3f800000u), NULL);
    SLOT(SET_MUTE, one, 5)(one, FALSE, NULL);
    release(one);
    release(first);
    SetLastError(1234u);
}

/* 鳴っている間の値そのもの (規則を読むための走りで、値は走るたびに違う)。 */
static void raw(void) {
    void *client = stream(0), *object = KEPT, *second = KEPT, *render = KEPT, *buffer = NULL;
    DWORD i, padding = 0;
    WIDE at = 0, frames = 0, when = 0, first = 0, ignored = 0;
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, &IID_CLOCK, &object);
    SLOT(SERVICE, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    SLOT(QUERY, object, QUERY_INTERFACE)(object, &IID_CLOCK2, &second);
    SLOT(BUFFER, render, RENDER_GET_BUFFER)(render, 4800, &buffer);
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 4800, 2);
    SLOT(POSITION, object, 4)(object, &at, &first);
    SLOT(PLAIN, client, CLIENT_START)(client);
    for (i = 0; i < 16; i++) {
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &padding);
        SLOT(POSITION, object, 4)(object, &at, &when);
        SLOT(POSITION, second, 3)(second, &frames, &ignored);
        line("raw.padding", padding);
        line("raw.position", (DWORD)at);
        line("raw.device", (DWORD)frames);
        line("raw.time", (DWORD)(when - first));
        line("raw.device.time", (DWORD)(ignored - first));
        if (i < 8) {
            Sleep(1);
        } else if (i < 12) {
            Sleep(7);
        } else {
            SLOT(PLAIN, client, CLIENT_STOP)(client);
            Sleep(15);
        }
    }
    SLOT(PLAIN, client, CLIENT_START)(client);
    Sleep(20);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &padding);
    SLOT(POSITION, object, 4)(object, &at, &when);
    SLOT(POSITION, second, 3)(second, &frames, &ignored);
    line("raw.again.padding", padding);
    line("raw.again.position", (DWORD)at);
    line("raw.again.device", (DWORD)frames);
    SLOT(PLAIN, client, CLIENT_RESET)(client);
    SLOT(POSITION, object, 4)(object, &at, &when);
    SLOT(POSITION, second, 3)(second, &frames, &ignored);
    line("raw.reset.position", (DWORD)at);
    line("raw.reset.device", (DWORD)frames);
    release(second);
    release(render);
    release(object);
    release(client);
    SetLastError(1234u);
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    CoInitialize(NULL);
    put("wasapiservice: start\r\n");
    SetLastError(1234u);
    early();
    clock();
    simple();
    volume(0);
    format("format.int16", 48000, 16);
    format("format.cd", 44100, 16);
    running();
    sessions();
    raw();
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapiservice: end\r\n");
    ExitProcess(42);
}
