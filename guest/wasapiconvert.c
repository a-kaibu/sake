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

static const GUID __attribute__((unused)) PCM = {1, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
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

static const FORMAT *__attribute__((unused)) wide(DWORD rate, unsigned short channels, unsigned short bits, const GUID *kind, DWORD mask) {
    plain(0xfffe, rate, channels, bits);
    format.extra = 22;
    format.valid = bits;
    format.mask = mask;
    format.kind = *kind;
    return &format;
}

static void __attribute__((unused)) number(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

/* 用意して、区画・遅れ・溜まりを書く。 */
static void __attribute__((unused)) shape(const char *name, DWORD flags, DWORD length, const FORMAT *wanted) {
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

static DWORD least(DWORD flags, DWORD rate) {
    void *client = speaker();
    DWORD size = 0;
    if (SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 0, 0, plain(1, rate, 2, 16), NULL) == 0) {
        SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &size);
    }
    release(client);
    return size;
}

/* 一行に、周波数と、最小の区画の大きさ (速い・質の良い)。 */
static void row(DWORD rate) {
    put_hex(rate);
    put(" ");
    put_hex(least(CONVERT, rate));
    put(" ");
    put_hex(least(CONVERT | QUALITY, rate));
    put("\r\n");
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CoInitialize(NULL);
    for (i = 10; i < 1200; i++) {
        row(i);
    }
    for (i = 10950; i < 11100; i++) {
        row(i);
    }
    for (i = 21950; i < 22150; i++) {
        row(i);
    }
    for (i = 43900; i < 44300; i++) {
        row(i);
    }
    for (i = 47800; i < 48400; i++) {
        row(i);
    }
    for (i = 1200; i < 384000; i += 491) {
        row(i);
    }
    CoUninitialize();
    ExitProcess(42);
}
