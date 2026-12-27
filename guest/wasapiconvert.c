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

/* 用意して、区画・遅れ・溜まりを書く。 */
static void shape(const char *name, DWORD flags, DWORD length, const FORMAT *wanted) {
    void *client = speaker();
    DWORD words[2], result;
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
    result = SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, length, 0, wanted, NULL);
    number("  initialize", result);
    if (result == 0) {
        words[0] = words[1] = 0;
        SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words);
        number("  size", words[0]);
        number("  latency.hr", SLOT(WORD_OUT, client, CLIENT_GET_STREAM_LATENCY)(client, words));
        number("  latency", words[0]);
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, words);
        number("  padding", words[0]);
    }
    release(client);
}

/* 区画を全部埋めて鳴らし、溜まりの減り方を書く。減るのは装置の周期ごとなので、1 ミリ秒ごとに見れば一回ずつ分かる。 */
static void drain(const char *name, const FORMAT *wanted, DWORD length, DWORD filled) {
    void *client = speaker(), *render = NULL, *block = NULL;
    DWORD size = 0, last = 0, seen = 0, started, drops = 0, total = 0;
    shape(name, CONVERT | QUALITY, length, wanted);
    if (SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, CONVERT | QUALITY, length, 0, wanted, NULL) != 0) {
        release(client);
        return;
    }
    SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &size);
    SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    if (filled == 0 || filled > size) {
        filled = size;
    }
    number("  get", SLOT(PICK_BLOCK, render, RENDER_GET_BUFFER)(render, filled, &block));
    number("  put", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, filled, 2));
    SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &last);
    number("  filled", last);
    SLOT(PLAIN, client, CLIENT_START)(client);
    started = GetTickCount();
    while (GetTickCount() - started < 1500) {
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &seen);
        if (seen != last) {
            if (drops < 30) {
                number("  drop", last - seen);
            }
            drops++;
            total += last - seen;
            last = seen;
            if (seen == 0) {
                break;
            }
        }
        Sleep(1);
    }
    number("  left", last);
    number("  total", total);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    release(render);
    release(client);
}

void entry(void) {
    static const DWORD RATES[] = {100, 999, 1000, 4000, 7999, 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44099, 44100, 47999, 48000, 48001, 88200, 96000, 176400, 192000, 200000, 384000, 384001, 768000};
    static const unsigned short CHANNELS[] = {1, 2, 3, 6, 8, 9, 18, 32};
    static const DWORD LENGTHS[] = {0, 100000, 200000, 219999, 220000, 300000, 400000, 1000000, 10000000, 12345678};
    void *client;
    FORMAT *closest;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiconvert: start\r\n");
    line("initialize", CoInitialize(NULL));
    for (i = 0; i < sizeof RATES / sizeof RATES[0]; i++) {
        shape("rate", CONVERT, 1000000, plain(1, RATES[i], 2, 16));
        shape("rate.quality", CONVERT | QUALITY, 1000000, plain(1, RATES[i], 2, 16));
    }
    for (i = 0; i < sizeof CHANNELS / sizeof CHANNELS[0]; i++) {
        shape("channels", CONVERT | QUALITY, 1000000, plain(1, 44100, CHANNELS[i], 16));
        shape("channels.wide", CONVERT | QUALITY, 1000000, wide(48000, CHANNELS[i], 16, &PCM, 0));
    }
    for (i = 0; i < sizeof LENGTHS / sizeof LENGTHS[0]; i++) {
        shape("length.44100", CONVERT | QUALITY, LENGTHS[i], plain(1, 44100, 2, 16));
        shape("length.22050", CONVERT | QUALITY, LENGTHS[i], plain(1, 22050, 2, 16));
        shape("length.8000", CONVERT | QUALITY, LENGTHS[i], plain(1, 8000, 1, 8));
        shape("length.96000", CONVERT | QUALITY, LENGTHS[i], plain(1, 96000, 2, 16));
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
    shape("same", CONVERT | QUALITY, 0, plain(1, 48000, 2, 16));
    shape("same.quality.only", QUALITY, 0, plain(1, 48000, 2, 16));
    client = speaker();
    closest = KEPT;
    number("supported.44100", SLOT(SUPPORTED, client, CLIENT_IS_FORMAT_SUPPORTED)(client, 0, plain(1, 44100, 2, 16), &closest));
    pointer("closest", closest);
    release(client);
    drain("drain.44100", plain(1, 44100, 2, 16), 1000000, 0);
    drain("drain.22050", plain(1, 22050, 2, 16), 1000000, 0);
    drain("drain.11025", plain(1, 11025, 1, 16), 1000000, 0);
    drain("drain.8000", plain(1, 8000, 1, 8), 1000000, 0);
    drain("drain.32000", plain(1, 32000, 2, 16), 1000000, 0);
    drain("drain.96000", plain(1, 96000, 2, 16), 1000000, 0);
    drain("drain.192000", plain(1, 192000, 2, 16), 500000, 0);
    drain("drain.mono", plain(1, 48000, 1, 16), 500000, 0);
    drain("drain.six", plain(1, 48000, 6, 16), 500000, 0);
    drain("drain.short", plain(1, 44100, 2, 16), 1000000, 100);
    drain("drain.one", plain(1, 44100, 2, 16), 1000000, 1);
    drain("drain.period", plain(1, 44100, 2, 16), 1000000, 441);
    CoUninitialize();
    put("wasapiconvert: end\r\n");
    ExitProcess(42);
}
