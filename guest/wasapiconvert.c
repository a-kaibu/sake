#include "wasapi.h"
/*
 * AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM で、混ぜる形式 (48000 Hz・2 チャンネル・32 ビットの浮動小数点) と違う形式を用意したときの、
 * 区画の大きさ・遅れ・装置が取るフレームの数。
 */

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);

typedef DWORD(WINAPI *SET_HANDLE)(void *object, HANDLE handle);
typedef DWORD(WINAPI *PICK_BLOCK)(void *object, DWORD frames, void **out);

#define CONVERT 0x80000000u
#define QUALITY 0x08000000u

static const GUID PCM = {1, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
static const GUID FLOATING = {3, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
static FORMAT format;

static const FORMAT *plain(unsigned short tag, DWORD rate, unsigned short channels, unsigned short bits) {
    format.tag = tag;
    format.channels = channels;
    format.rate = rate;
    format.align = (unsigned short)(channels * bits / 8);
    format.average = rate * format.align;
    format.bits = bits;
    format.extra = 0;
    return &format;
}

static const FORMAT *wide(DWORD rate, unsigned short channels, unsigned short bits, const GUID *kind, DWORD mask) {
    plain(0xfffe, rate, channels, bits);
    format.extra = 22;
    format.valid = bits;
    format.mask = mask;
    format.kind = *kind;
    return &format;
}

static void number(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

/* 用意して、区画と溜まりを書く。 */
static void shape(const char *name, DWORD flags, DWORD length, const FORMAT *wanted) {
    void *client = speaker();
    DWORD words[2] = {0, 0}, result;
    put(name);
    put(" rate=");
    put_hex(wanted->rate);
    put(" channels=");
    put_hex(wanted->channels);
    put(" bits=");
    put_hex(wanted->bits);
    put(" tag=");
    put_hex(wanted->tag);
    put(" flags=");
    put_hex(flags);
    put(" length=");
    put_hex(length);
    put("\r\n");
    result = SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, (long long)(int)length, 0, wanted, NULL);
    number("  initialize", result);
    if (result == 0) {
        SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words);
        number("  size", words[0]);
        SLOT(WORD_OUT, client, CLIENT_GET_STREAM_LATENCY)(client, words);
        number("  latency", words[0]);
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, words);
        number("  padding", words[0]);
    }
    release(client);
}

/* 装置の n 回分の周期で取るフレームの数。extra は変換のフィルタが初めに余分に取る分の 96000 倍。 */
static DWORD after(DWORD rate, DWORD n, DWORD extra) {
    DWORD whole = n * rate;
    if (rate <= 48000) {
        return (whole + 99) / 100 + extra / 96000;
    }
    return (whole / 100 * 96000 + whole % 100 * 960 + extra) / 96000;
}

static DWORD extra_of(DWORD rate, DWORD flags) {
    DWORD quality = (flags & QUALITY) != 0;
    if (rate < 48000) {
        return (quality ? 33 : 7) * 96000;
    }
    if (rate == 48000) {
        return 0;
    }
    return 288000 + rate * (quality ? 60 : 9);
}

static BOOL listed(DWORD rate, DWORD extra, DWORD taken) {
    DWORD n;
    for (n = 1; n < 400; n++) {
        if (after(rate, n, extra) == taken) {
            return TRUE;
        }
    }
    return FALSE;
}

/* 周期の整数倍から 1 以内か。 */
static BOOL whole_periods(DWORD rate, DWORD taken) {
    DWORD n;
    for (n = 1; n < 400; n++) {
        DWORD wanted = n * rate / 100;
        if (taken + 1 >= wanted && taken <= wanted + 1) {
            return TRUE;
        }
    }
    return FALSE;
}

static void fill(void *render, DWORD frames) {
    void *block = NULL;
    if (frames != 0) {
        SLOT(PICK_BLOCK, render, RENDER_GET_BUFFER)(render, frames, &block);
        SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, frames, 2);
    }
}

static DWORD padding(void *client) {
    DWORD frames = 0;
    SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &frames);
    return frames;
}

/* 溜まりが区画の 4 分の 1 になるまで 1 ミリ秒ごとに見る。見た取った数がどの数え方どおりか。 */
static void watch(const char *name, void *client, DWORD rate, DWORD extra, DWORD from) {
    DWORD seen = from, last = from, started = GetTickCount(), changes = 0;
    BOOL primed = TRUE, steady = TRUE;
    while (GetTickCount() - started < 1500 && seen > from / 4) {
        seen = padding(client);
        if (seen != last) {
            last = seen;
            changes++;
            if (seen != 0) {
                primed = primed && listed(rate, extra, from - seen);
                steady = steady && whole_periods(rate, from - seen);
            }
        }
        Sleep(1);
    }
    put(name);
    put("\r\n");
    number("  primed", primed);
    number("  steady", steady);
    number("  several", changes >= 5);
}

static void *opened(DWORD flags, DWORD rate, unsigned short channels, void **render, DWORD *size) {
    void *client = speaker();
    number("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 4000000, 0, plain(1, rate, channels, 16), NULL));
    SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, size);
    number("  size", *size);
    SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, render);
    return client;
}

static void drain(const char *name, DWORD flags, DWORD rate, unsigned short channels) {
    void *client, *render = NULL;
    DWORD size = 0, extra = extra_of(rate, flags);
    put(name);
    put(" rate=");
    put_hex(rate);
    put(" channels=");
    put_hex(channels);
    put(" flags=");
    put_hex(flags);
    put("\r\n");
    client = opened(flags, rate, channels, &render, &size);
    fill(render, size);
    SLOT(PLAIN, client, CLIENT_START)(client);
    watch("  first", client, rate, extra, size);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    Sleep(50);
    fill(render, size - padding(client));
    SLOT(PLAIN, client, CLIENT_START)(client);
    watch("  after.stop", client, rate, extra, size);
    Sleep(600);
    number("  left", padding(client));
    fill(render, size);
    watch("  after.empty", client, rate, extra, size);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    SLOT(PLAIN, client, CLIENT_RESET)(client);
    number("  reset.left", padding(client));
    fill(render, size);
    SLOT(PLAIN, client, CLIENT_START)(client);
    watch("  after.reset", client, rate, extra, size);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    release(render);
    release(client);
    /* 少しだけ溜めると、初めの境で全部取る。 */
    client = opened(flags, rate, channels, &render, &size);
    fill(render, 1);
    SLOT(PLAIN, client, CLIENT_START)(client);
    Sleep(100);
    number("  one.left", padding(client));
    fill(render, size);
    watch("  after.one", client, rate, extra, size);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    release(render);
    release(client);
}

void entry(void) {
    static const DWORD RATES[] = {8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 88200, 96000, 176400, 192000};
    static const DWORD LENGTHS[] = {100000, 300000, 1000000, 12345678, 100000000};
    static const unsigned short CHANNELS[] = {1, 2, 3, 6, 8, 9, 18, 32};
    void *client;
    FORMAT *closest;
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiconvert: start\r\n");
    line("initialize", CoInitialize(NULL));
    for (i = 0; i < sizeof RATES / sizeof RATES[0]; i++) {
        shape("least", CONVERT, 0, plain(1, RATES[i], 2, 16));
        shape("least", CONVERT | QUALITY, 0, plain(1, RATES[i], 2, 16));
        for (k = 0; k < sizeof LENGTHS / sizeof LENGTHS[0]; k++) {
            shape("length", CONVERT | QUALITY, LENGTHS[k], plain(1, RATES[i], 2, 16));
        }
    }
    shape("rate.low", CONVERT, 0, plain(1, 1, 2, 16));
    shape("rate.low", CONVERT, 0, plain(1, 2, 2, 16));
    shape("rate.high", CONVERT, 0, plain(1, 384001, 2, 16));
    shape("rate.high", CONVERT, 0, plain(1, 768000, 2, 16));
    for (i = 0; i < sizeof CHANNELS / sizeof CHANNELS[0]; i++) {
        shape("channels", CONVERT | QUALITY, 1000000, plain(1, 44100, CHANNELS[i], 16));
        shape("channels.wide", CONVERT | QUALITY, 1000000, wide(48000, CHANNELS[i], 16, &PCM, 0));
    }
    shape("bits8", CONVERT, 1000000, plain(1, 44100, 1, 8));
    shape("bits24", CONVERT, 1000000, plain(1, 44100, 2, 24));
    shape("bits32", CONVERT, 1000000, plain(1, 44100, 2, 32));
    shape("float32", CONVERT, 1000000, plain(3, 44100, 2, 32));
    shape("float64", CONVERT, 1000000, plain(3, 44100, 2, 64));
    shape("float16", CONVERT, 1000000, plain(3, 44100, 2, 16));
    shape("wide.float", CONVERT, 1000000, wide(44100, 2, 32, &FLOATING, 3));
    shape("wide.mask", CONVERT, 1000000, wide(44100, 6, 16, &PCM, 0x3f));
    shape("bits12", CONVERT, 1000000, plain(1, 44100, 2, 12));
    shape("zero.channels", CONVERT, 1000000, plain(1, 44100, 0, 16));
    shape("zero.rate", CONVERT, 1000000, plain(1, 0, 2, 16));
    shape("alaw", CONVERT, 1000000, plain(6, 8000, 1, 8));
    shape("mulaw", CONVERT, 1000000, plain(7, 8000, 1, 8));
    plain(1, 44100, 2, 16);
    format.average = 0;
    shape("average", CONVERT, 1000000, &format);
    plain(1, 44100, 2, 16);
    format.align = 8;
    shape("align", CONVERT, 1000000, &format);
    shape("negative", CONVERT, 0xffffffffu, plain(1, 44100, 2, 16));
    shape("quality.only", QUALITY, 0, plain(1, 44100, 2, 16));
    client = speaker();
    closest = KEPT;
    number("supported.44100", SLOT(SUPPORTED, client, CLIENT_IS_FORMAT_SUPPORTED)(client, 0, plain(1, 44100, 2, 16), &closest));
    pointer("closest", closest);
    release(client);
    for (i = 0; i < sizeof RATES / sizeof RATES[0]; i++) {
        drain("drain", CONVERT, RATES[i], 2);
        drain("drain", CONVERT | QUALITY, RATES[i], 2);
    }
    drain("drain.mono", CONVERT | QUALITY, 48000, 1);
    drain("drain.mono", CONVERT | QUALITY, 22050, 1);
    CoUninitialize();
    put("wasapiconvert: end\r\n");
    ExitProcess(42);
}
