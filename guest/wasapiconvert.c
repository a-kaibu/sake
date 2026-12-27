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

static void again(const char *name, DWORD flags, const FORMAT *wanted) {
    void *client = speaker(), *render = NULL, *block = NULL;
    DWORD size = 0, last = 0, seen = 0, started, drops = 0;
    put(name);
    put(" rate=");
    put_hex(wanted->rate);
    put(" flags=");
    put_hex(flags);
    put("\r\n");
    number("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 2000000, 0, wanted, NULL));
    SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &size);
    SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    SLOT(PICK_BLOCK, render, RENDER_GET_BUFFER)(render, size, &block);
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, size, 2);
    number("  filled", size);
    SLOT(PLAIN, client, CLIENT_START)(client);
    SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &last);
    number("  at.start", size - last);
    started = GetTickCount();
    while (GetTickCount() - started < 1500 && last != 0) {
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &seen);
        if (seen != last) {
            if (drops < 6) {
                number("  drop", last - seen);
            }
            drops++;
            last = seen;
        }
        Sleep(1);
    }
    number("  drops", drops);
    /* 空になった後に足すと、次の境からまた取る。 */
    Sleep(100);
    SLOT(PICK_BLOCK, render, RENDER_GET_BUFFER)(render, size, &block);
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, size, 2);
    last = size;
    started = GetTickCount();
    drops = 0;
    while (GetTickCount() - started < 1500 && last != 0 && drops < 4) {
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &seen);
        if (seen != last) {
            number("  refill.drop", last - seen);
            drops++;
            last = seen;
        }
        Sleep(1);
    }
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    Sleep(100);
    SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &last);
    SLOT(PLAIN, client, CLIENT_START)(client);
    started = GetTickCount();
    drops = 0;
    while (GetTickCount() - started < 1500 && last != 0 && drops < 3) {
        SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &seen);
        if (seen != last) {
            number("  restart.drop", last - seen);
            drops++;
            last = seen;
        }
        Sleep(1);
    }
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    release(render);
    release(client);
}

void entry(void) {
    static const DWORD RATES[] = {1, 2, 50, 99, 100, 199, 200, 500, 1000, 2000, 4000, 6000, 8000, 11024, 11025, 11026, 12000, 16000, 22050, 24000, 32000, 37800, 44056, 44100, 45000,
        47999, 48000, 48001, 50000, 64000, 88200, 96000, 96001, 144000, 176400, 192000, 288000, 352800, 384000};
    static const DWORD DRAINS[] = {100, 8000, 11025, 16000, 22050, 32000, 44100, 47999, 48001, 88200, 96000, 192000, 384000};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiconvert: start\r\n");
    line("initialize", CoInitialize(NULL));
    for (i = 0; i < sizeof RATES / sizeof RATES[0]; i++) {
        shape("least", CONVERT, 0, plain(1, RATES[i], 2, 16));
        shape("least.quality", CONVERT | QUALITY, 0, plain(1, RATES[i], 2, 16));
    }
    shape("least.mono", CONVERT | QUALITY, 0, plain(1, 44100, 1, 8));
    shape("least.six", CONVERT | QUALITY, 0, wide(44100, 6, 16, &PCM, 0x3f));
    for (k = 0; k < 2; k++) {
        again("drain.plain", 0, plain(1, 48000, 2, 16));
        again("drain.same", CONVERT | QUALITY, plain(1, 48000, 2, 16));
        again("drain.mono", CONVERT | QUALITY, plain(1, 48000, 1, 16));
        for (i = 0; i < sizeof DRAINS / sizeof DRAINS[0]; i++) {
            again("drain.fast", CONVERT, plain(1, DRAINS[i], 2, 16));
            again("drain.quality", CONVERT | QUALITY, plain(1, DRAINS[i], 2, 16));
        }
    }
    CoUninitialize();
    put("wasapiconvert: end\r\n");
    ExitProcess(42);
}
