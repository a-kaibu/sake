#include "wasapi.h"
/*
 * IAudioClient2 と IAudioClient3: 照会と Activate の答え、分け合う参照の数、IsOffloadCapable・SetClientProperties・
 * GetBufferSizeLimits と、共有モードの周期 (GetSharedModeEnginePeriod・GetCurrentSharedModeEnginePeriod・
 * InitializeSharedAudioStream)。混ぜる形式は 48000 Hz・2 チャンネル・32 ビットの浮動小数点。
 */

IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);

typedef DWORD(WINAPI *SET_HANDLE)(void *object, HANDLE handle);
typedef DWORD(WINAPI *CAPABLE)(void *object, DWORD category, BOOL *out);
typedef DWORD(WINAPI *LIMITS)(void *object, const FORMAT *format, BOOL evented, long long *least, long long *most);
typedef DWORD(WINAPI *PERIODS)(void *object, const FORMAT *format, DWORD *usual, DWORD *step, DWORD *least, DWORD *most);
typedef DWORD(WINAPI *CURRENT)(void *object, FORMAT **format, DWORD *frames);
typedef DWORD(WINAPI *SHARED)(void *object, DWORD flags, DWORD period, const FORMAT *format, const GUID *session);

typedef struct { DWORD size; BOOL offload; DWORD category; DWORD options; } PROPERTIES;

enum { CLIENT2_IS_OFFLOAD_CAPABLE = 15, CLIENT2_SET_CLIENT_PROPERTIES, CLIENT2_GET_BUFFER_SIZE_LIMITS };
enum { CLIENT3_GET_SHARED_MODE_ENGINE_PERIOD = 18, CLIENT3_GET_CURRENT_SHARED_MODE_ENGINE_PERIOD, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM };

static const GUID IID_CLIENT2 = {0x726778cdu, 0xf60a, 0x4eda, {0x82, 0xde, 0xe4, 0x76, 0x10, 0xcd, 0x78, 0xaa}};
static const GUID IID_CLIENT3 = {0x7ed4ee07u, 0x8e67, 0x4cd4, {0x8c, 0x1a, 0x2b, 0x7a, 0x59, 0x87, 0xad, 0x42}};
static FORMAT *mix;

/* 既定の出力の終端の、`iid` のクライアント。 */
static void *activate(const char *name, const GUID *iid) {
    void *enumerator = NULL, *device = NULL, *client = KEPT;
    CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator);
    SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device);
    SetLastError(1234u);
    answer(name, SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, iid, 0x17, NULL, &client));
    pointer("made", client);
    release(device);
    release(enumerator);
    SetLastError(1234u);
    return client;
}

/* `object` の `iid` の面: 同じポインタか、参照の数を分け合うか、そこから IAudioClient へ戻れるか。 */
static void *face(const char *name, void *object, const GUID *iid) {
    void *found = KEPT, *back = KEPT;
    SetLastError(1234u);
    answer(name, SLOT(QUERY, object, QUERY_INTERFACE)(object, iid, &found));
    pointer(found == object ? "itself" : "other", found);
    if (!usable(found)) {
        return NULL;
    }
    line("  add", SLOT(PLAIN, object, ADD_REF)(object));
    line("  release", release(object));
    SLOT(QUERY, found, QUERY_INTERFACE)(found, &IID_CLIENT, &back);
    line("  back", back == object);
    if (usable(back)) {
        release(back);
    }
    SetLastError(1234u);
    return found;
}

static void offload(void *client, DWORD category) {
    BOOL capable = 0x55;
    line("category", category);
    line("  capable", SLOT(CAPABLE, client, CLIENT2_IS_OFFLOAD_CAPABLE)(client, category, &capable));
    line("  value", (DWORD)capable);
}

static void properties(void *client, const char *name, DWORD size, BOOL hardware, DWORD category, DWORD options) {
    PROPERTIES wanted;
    wanted.size = size;
    wanted.offload = hardware;
    wanted.category = category;
    wanted.options = options;
    put(name);
    put("\r\n");
    line("  category", category);
    line("  options", options);
    line("  set", SLOT(WORD_OUT, client, CLIENT2_SET_CLIENT_PROPERTIES)(client, &wanted));
}

static void limits(void *client, BOOL evented) {
    long long least = 0x55, most = 0x66;
    line("limits.evented", (DWORD)evented);
    line("  answer", SLOT(LIMITS, client, CLIENT2_GET_BUFFER_SIZE_LIMITS)(client, mix, evented, &least, &most));
    line("  least", (DWORD)least);
    line("  most", (DWORD)most);
}

static void periods(const char *name, void *client, const FORMAT *format) {
    DWORD usual = 0x55, step = 0x55, least = 0x55, most = 0x55;
    put(name);
    put("\r\n");
    line("  periods", SLOT(PERIODS, client, CLIENT3_GET_SHARED_MODE_ENGINE_PERIOD)(client, format, &usual, &step, &least, &most));
    line("  usual", usual);
    line("  step", step);
    line("  least", least);
    line("  most", most);
}

static void current(const char *name, void *client) {
    FORMAT *format = NULL;
    DWORD frames = 0x55;
    put(name);
    put("\r\n");
    line("  current", SLOT(CURRENT, client, CLIENT3_GET_CURRENT_SHARED_MODE_ENGINE_PERIOD)(client, &format, &frames));
    line("  frames", frames);
    if (format != NULL) {
        line("  rate", format->rate);
        line("  channels", format->channels);
        line("  bits", format->bits);
        CoTaskMemFree(format);
    }
}

/* 周期 `frames` の共有の流れを用意して、区画の大きさと、知らせの間隔を見る。 */
static void stream(const char *name, DWORD flags, DWORD frames) {
    void *client = activate(name, &IID_CLIENT3);
    DWORD words[2] = {0x55, 0x66};
    if (!usable(client)) {
        return;
    }
    line("  period", frames);
    line("  flags", flags);
    line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, flags, frames, mix, NULL));
    if (SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words) == 0) {
        line("  size", words[0]);
        if (flags & 0x40000u) {
            HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
            line("  event", event != NULL);
            line("  set", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
            line("  start", SLOT(PLAIN, client, CLIENT_START)(client));
            line("  signaled", WaitForSingleObject(event, 1000));
            line("  stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
        }
        line("  again", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, flags, frames, mix, NULL));
        current("  after", client);
    }
    release(client);
    SetLastError(1234u);
}

/* 引数の誤りと、誤りの重なったときの順。 */
static void edges(void) {
    static const DWORD CATEGORIES[] = {0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12};
    static const DWORD OPTIONS[] = {3, 4, 8, 0xFFFFFFFFu};
    static const DWORD SIZES[] = {0, 8, 11, 13, 15, 17};
    static const DWORD FLAGS[] = {1, 8, 0x10000, 0x80000, 0x100000, 0x200000, 0x10000000, 0x80000000u, 0x88000000u, 0x000C0000};
    void *client, *second;
    DWORD i, usual = 0;
    client = activate("edges", &IID_CLIENT3);
    if (!usable(client)) {
        return;
    }
    for (i = 0; i < sizeof CATEGORIES / sizeof CATEGORIES[0]; i++) {
        properties(client, "each.category", 16, FALSE, CATEGORIES[i], 0);
    }
    for (i = 0; i < sizeof OPTIONS / sizeof OPTIONS[0]; i++) {
        properties(client, "each.options", 16, FALSE, 0, OPTIONS[i]);
    }
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        properties(client, "each.size", SIZES[i], FALSE, 0, 0);
    }
    properties(client, "short.options", 12, FALSE, 6, 0x100);
    properties(client, "offload.value", 16, 2, 6, 0);
    properties(client, "offload.category", 16, TRUE, 99, 0);
    line("null.properties", SLOT(WORD_OUT, client, CLIENT2_SET_CLIENT_PROPERTIES)(client, NULL));
    line("null.capable", SLOT(CAPABLE, client, CLIENT2_IS_OFFLOAD_CAPABLE)(client, 0, NULL));
    line("null.periods", SLOT(PERIODS, client, CLIENT3_GET_SHARED_MODE_ENGINE_PERIOD)(client, NULL, &usual, &usual, &usual, &usual));
    line("null.usual", SLOT(PERIODS, client, CLIENT3_GET_SHARED_MODE_ENGINE_PERIOD)(client, mix, NULL, &usual, &usual, &usual));
    line("null.current.format", SLOT(CURRENT, client, CLIENT3_GET_CURRENT_SHARED_MODE_ENGINE_PERIOD)(client, NULL, &usual));
    {
        FORMAT *format = NULL;
        line("null.current.frames", SLOT(CURRENT, client, CLIENT3_GET_CURRENT_SHARED_MODE_ENGINE_PERIOD)(client, &format, NULL));
    }
    line("null.stream", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 480, NULL, NULL));
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        second = activate("flagged", &IID_CLIENT3);
        line("  flags", FLAGS[i]);
        line("  initialize", SLOT(SHARED, second, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(second, FLAGS[i], 480, mix, NULL));
        line("  period", SLOT(SHARED, second, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(second, FLAGS[i], 1, mix, NULL));
        release(second);
        SetLastError(1234u);
    }
    line("ready", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 480, mix, NULL));
    line("ready.flags", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 1, 480, mix, NULL));
    line("ready.period", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 1, mix, NULL));
    line("ready.initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    properties(client, "ready.size", 20, FALSE, 0, 0);
    release(client);
    SetLastError(1234u);
}

/* 形式の誤りと、まだ見ていない値。 */
static void formats(void) {
    static const DWORD CATEGORIES[] = {13, 14, 15};
    static const DWORD FLAGS[] = {0x20000000, 0x40000000, 0x70040000};
    FORMAT rate = *mix, broken = *mix;
    long long least = 0, most = 0;
    DWORD i, usual = 0, step = 0, low = 0, high = 0;
    void *client = activate("formats", &IID_CLIENT3);
    if (!usable(client)) {
        return;
    }
    rate.rate = 44100;
    rate.average = 44100u * rate.align;
    broken.align = 7;
    for (i = 0; i < sizeof CATEGORIES / sizeof CATEGORIES[0]; i++) {
        properties(client, "later.category", 16, FALSE, CATEGORIES[i], 0);
    }
    properties(client, "later.options", 16, FALSE, 0, 0x10);
    properties(client, "later.options", 16, FALSE, 0, 0x20);
    offload(client, 99);
    line("periods.broken", SLOT(PERIODS, client, CLIENT3_GET_SHARED_MODE_ENGINE_PERIOD)(client, &broken, &usual, &step, &low, &high));
    line("limits.rate", SLOT(LIMITS, client, CLIENT2_GET_BUFFER_SIZE_LIMITS)(client, &rate, FALSE, &least, &most));
    line("limits.null", SLOT(LIMITS, client, CLIENT2_GET_BUFFER_SIZE_LIMITS)(client, NULL, FALSE, &least, &most));
    line("limits.out", SLOT(LIMITS, client, CLIENT2_GET_BUFFER_SIZE_LIMITS)(client, mix, FALSE, NULL, NULL));
    properties(client, "offload.raw", 16, TRUE, 0, 1);
    release(client);
    SetLastError(1234u);
    {
        const FORMAT *wanted[] = {&rate, &rate, &broken, mix, mix};
        static const DWORD PERIODS_WANTED[] = {480, 1, 480, 480, 480};
        for (i = 0; i < 5; i++) {
            client = activate("fresh", &IID_CLIENT3);
            line("  case", i);
            line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, PERIODS_WANTED[i], wanted[i], i == 4 ? &IID_CLIENT : NULL));
            release(client);
            SetLastError(1234u);
        }
    }
    for (i = 0; i < 4; i++) {
        static const DWORD LAST[] = {0, 12, 13, 14};
        client = activate("categorized", &IID_CLIENT3);
        properties(client, "first", 16, FALSE, LAST[i], 0);
        line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 480, mix, NULL));
        release(client);
        SetLastError(1234u);
    }
    for (i = 0; i < 2; i++) {
        static const DWORD OPTION[] = {4, 8};
        client = activate("optioned", &IID_CLIENT3);
        properties(client, "first", 16, FALSE, 0, OPTION[i]);
        line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 480, mix, NULL));
        release(client);
        SetLastError(1234u);
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        client = activate("session.flags", &IID_CLIENT3);
        line("  flags", FLAGS[i]);
        line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, FLAGS[i], 480, mix, NULL));
        release(client);
        SetLastError(1234u);
    }
}

/* 性質を据えた後の用意。`shared` なら InitializeSharedAudioStream、他は Initialize。 */
static void categorized(DWORD category, DWORD options, BOOL shared) {
    PROPERTIES wanted = {16, FALSE, 0, 0};
    void *client = activate("set.then.initialize", &IID_CLIENT3);
    wanted.category = category;
    wanted.options = options;
    line("  category", category);
    line("  options", options);
    line("  shared", (DWORD)shared);
    line("  set", SLOT(WORD_OUT, client, CLIENT2_SET_CLIENT_PROPERTIES)(client, &wanted));
    if (shared) {
        line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 480, mix, NULL));
    } else {
        line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    }
    wanted.category = 0;
    wanted.options = 0;
    line("  reset", SLOT(WORD_OUT, client, CLIENT2_SET_CLIENT_PROPERTIES)(client, &wanted));
    line("  retry", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    release(client);
    SetLastError(1234u);
}

static void properties_then_initialize(void) {
    DWORD i;
    FORMAT rate = *mix;
    void *client;
    for (i = 0; i <= 14; i++) {
        categorized(i, 0, TRUE);
    }
    categorized(0, 2, TRUE);
    categorized(6, 4, TRUE);
    categorized(1, 0, FALSE);
    categorized(12, 0, FALSE);
    categorized(14, 0, FALSE);
    categorized(0, 2, FALSE);
    categorized(0, 4, FALSE);
    categorized(0, 8, FALSE);
    categorized(12, 8, FALSE);
    rate.rate = 44100;
    rate.average = 44100u * rate.align;
    client = activate("rate.zero", &IID_CLIENT3);
    line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0, 0, &rate, NULL));
    release(client);
    SetLastError(1234u);
}

/* 二度目の用意や今の周期の問いの後の SetEventHandle。`between` は 0 なら二度目の InitializeSharedAudioStream、1 なら
 * GetCurrentSharedModeEnginePeriod、2 なら Initialize の後の二度目の Initialize。 */
static void later(const char *name, DWORD between) {
    void *client = activate(name, &IID_CLIENT3);
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
    if (!usable(client)) {
        return;
    }
    line("  between", between);
    if (between == 2) {
        line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0x40000u, 400000, 0, mix, NULL));
        line("  again", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0x40000u, 400000, 0, mix, NULL));
    } else {
        line("  initialize", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0x40000u, 480, mix, NULL));
        if (between == 0) {
            line("  again", SLOT(SHARED, client, CLIENT3_INITIALIZE_SHARED_AUDIO_STREAM)(client, 0x40000u, 480, mix, NULL));
        } else {
            current("  current", client);
        }
    }
    line("  set", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  start", SLOT(PLAIN, client, CLIENT_START)(client));
    line("  stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    release(client);
    SetLastError(1234u);
}

void entry(void) {
    static const DWORD CATEGORIES[] = {0, 1, 2, 3, 6, 11, 12, 13};
    static const DWORD FRAMES[] = {0, 1, 128, 479, 480, 481, 960, 4800};
    void *client, *second, *third;
    FORMAT other;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiclient3: start\r\n");
    line("initialize", CoInitialize(NULL));

    client = activate("client", &IID_CLIENT);
    second = face("client2", client, &IID_CLIENT2);
    third = face("client3", client, &IID_CLIENT3);
    answer("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    for (i = 0; i < sizeof CATEGORIES / sizeof CATEGORIES[0]; i++) {
        offload(second, CATEGORIES[i]);
    }
    limits(second, FALSE);
    limits(second, TRUE);
    periods("periods", third, mix);
    other = *mix;
    other.rate = 44100;
    other.average = 44100u * other.align;
    periods("periods.other", third, &other);
    current("current.before", third);

    properties(second, "small", 12, FALSE, 6, 0);
    properties(second, "large", 20, FALSE, 6, 0);
    properties(second, "offload", 16, TRUE, 6, 0);
    properties(second, "unknown.category", 16, FALSE, 99, 0);
    properties(second, "unknown.options", 16, FALSE, 6, 0x100);
    properties(second, "raw", 16, FALSE, 6, 1);
    properties(second, "match", 16, FALSE, 6, 2);
    properties(second, "ordinary", 16, FALSE, 6, 0);
    line("initialize.client", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    properties(second, "after.initialize", 16, FALSE, 6, 0);
    current("current.after", third);
    release(second);
    release(third);
    line("release", release(client));

    client = activate("direct2", &IID_CLIENT2);
    if (usable(client)) {
        face("direct2.client", client, &IID_CLIENT);
        release(client);
        line("release", release(client));
    }
    client = activate("direct3", &IID_CLIENT3);
    if (usable(client)) {
        line("release", release(client));
    }
    for (i = 0; i < sizeof FRAMES / sizeof FRAMES[0]; i++) {
        stream("stream", 0, FRAMES[i]);
        stream("stream.evented", 0x40000u, FRAMES[i]);
    }
    {
        /* 混ぜる形式でない形式 (16 ビットの整数) の共有の流れ。 */
        FORMAT *kept = mix, shorter = *mix;
        shorter.bits = 16;
        shorter.valid = 16;
        shorter.align = (unsigned short)(shorter.channels * 2);
        shorter.average = shorter.rate * shorter.align;
        shorter.kind.a = 1;
        third = activate("periods.int16", &IID_CLIENT3);
        periods("periods.int16", third, &shorter);
        release(third);
        mix = &shorter;
        stream("stream.int16", 0, 480);
        mix = kept;
    }
    stream("stream.evented.flagged", 0x80040000u, 480);
    stream("stream.convert", 0x80000000u, 480);
    stream("stream.loopback", 0x20000u, 480);

    edges();
    formats();
    properties_then_initialize();
    later("later.again", 0);
    later("later.current", 1);
    later("later.classic", 2);
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapiclient3: end\r\n");
    ExitProcess(42);
}
