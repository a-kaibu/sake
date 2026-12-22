/*
 * DirectSound の一次バッファと二次バッファに据えられる形式の縦断シナリオ (dsound の IDirectSoundBuffer と CreateSoundBuffer)。体験版 9ecf
 * (吉里吉里2) は、協調レベル 2 (PRIORITY) の一次バッファに WAVEFORMATEXTENSIBLE の形式を据え、音を鳴らす二次バッファも作る。
 *
 * 一次は据えた答えと GetFormat の答え (hr、書いた数、40 バイト)、二次は作った答えと GetFormat の答えを書く。形式ごとに同じ表を使い、
 * 一次は形式ごとに 44100 Hz・16 ビット・2 チャンネルの PCM へ据え直してから試す。協調レベル 1 では先に水準が断るかも見る。
 */
#include "out.h"
#include "gdi.h"

typedef DWORD HRESULT;
typedef HRESULT(WINAPI *CREATE)(const void *guid, void **made, void *outer);
typedef HRESULT(WINAPI *COOP)(void *self, HWND window, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, const void *desc, void **made, void *outer);
typedef HRESULT(WINAPI *GETFORMAT)(void *self, void *format, DWORD size, DWORD *written);
typedef HRESULT(WINAPI *SETFORMAT)(void *self, const void *format);
typedef HRESULT(WINAPI *PLAIN)(void *self);

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

/* 形式。平均のバイト数は `average` が 0 なら周波数 × フレーム。`extra` は cbSize で、22 なら続く欄も使う。 */
typedef struct {
    const char *name;
    WORD tag;
    WORD channels;
    DWORD rate;
    DWORD average;
    WORD align;
    WORD bits;
    WORD extra;
    WORD valid;
    DWORD mask;
    DWORD kind;
} CASE;

static const CASE cases[] = {
    {"pcm.stereo16", 1, 2, 44100, 0, 4, 16, 0, 0, 0, 0},
    {"pcm.mono8", 1, 1, 22050, 0, 1, 8, 0, 0, 0, 0},
    {"pcm.stereo24", 1, 2, 44100, 0, 6, 24, 0, 0, 0, 0},
    {"pcm.stereo32", 1, 2, 44100, 0, 8, 32, 0, 0, 0, 0},
    {"pcm.six16", 1, 6, 48000, 0, 12, 16, 0, 0, 0, 0},
    {"pcm.extra22", 1, 2, 44100, 0, 4, 16, 22, 16, 3, 1},
    {"pcm.align2", 1, 2, 44100, 0, 2, 16, 0, 0, 0, 0},
    {"pcm.average1", 1, 2, 44100, 1, 4, 16, 0, 0, 0, 0},
    {"pcm.channels0", 1, 0, 44100, 0, 4, 16, 0, 0, 0, 0},
    {"pcm.bits12", 1, 2, 44100, 0, 4, 12, 0, 0, 0, 0},
    {"pcm.rate50", 1, 2, 50, 0, 4, 16, 0, 0, 0, 0},
    {"pcm.rate300000", 1, 2, 300000, 0, 4, 16, 0, 0, 0, 0},
    {"float.stereo32", 3, 2, 44100, 0, 8, 32, 0, 0, 0, 0},
    {"ext.stereo16", 0xFFFE, 2, 44100, 0, 4, 16, 22, 16, 3, 1},
    {"ext.stereo16.mask0", 0xFFFE, 2, 44100, 0, 4, 16, 22, 16, 0, 1},
    {"ext.stereo16.valid0", 0xFFFE, 2, 44100, 0, 4, 16, 22, 0, 3, 1},
    {"ext.stereo16.valid8", 0xFFFE, 2, 44100, 0, 4, 16, 22, 8, 3, 1},
    {"ext.stereo16.valid24", 0xFFFE, 2, 44100, 0, 4, 16, 22, 24, 3, 1},
    {"ext.mono16", 0xFFFE, 1, 44100, 0, 2, 16, 22, 16, 4, 1},
    {"ext.stereo8", 0xFFFE, 2, 44100, 0, 2, 8, 22, 8, 3, 1},
    {"ext.stereo24", 0xFFFE, 2, 44100, 0, 6, 24, 22, 24, 3, 1},
    {"ext.stereo32", 0xFFFE, 2, 44100, 0, 8, 32, 22, 32, 3, 1},
    {"ext.stereo32.valid24", 0xFFFE, 2, 44100, 0, 8, 32, 22, 24, 3, 1},
    {"ext.six16", 0xFFFE, 6, 48000, 0, 12, 16, 22, 16, 0x3F, 1},
    {"ext.float32", 0xFFFE, 2, 44100, 0, 8, 32, 22, 32, 3, 3},
    {"ext.adpcm", 0xFFFE, 2, 44100, 0, 4, 16, 22, 16, 3, 2},
    {"ext.extra0", 0xFFFE, 2, 44100, 0, 4, 16, 0, 16, 3, 1},
    {"ext.extra30", 0xFFFE, 2, 44100, 0, 4, 16, 30, 16, 3, 1},
    {"adpcm", 2, 2, 44100, 44359, 2048, 4, 32, 0, 0, 0},
    {"mp3", 0x55, 2, 44100, 16000, 1, 0, 12, 0, 0, 0},
    {"zero", 0, 2, 44100, 0, 4, 16, 0, 0, 0, 0},
};

static void *method(void *object, int index) {
    return (*(void ***)object)[index];
}

/* `CASE` を WAVEFORMATEXTENSIBLE の並びにする。続きの欄は、使わない形式でも決まった値にする。 */
static void lay(const CASE *item, WORD *words) {
    static const WORD tail[6] = {0x0000, 0x0010, 0x0080, 0xAA00, 0x3800, 0x719B};
    DWORD average = item->average != 0 ? item->average : item->rate * item->align;
    int i;
    for (i = 0; i < 26; i++) {
        words[i] = 0;
    }
    words[0] = item->tag;
    words[1] = item->channels;
    words[2] = (WORD)item->rate;
    words[3] = (WORD)(item->rate >> 16);
    words[4] = (WORD)average;
    words[5] = (WORD)(average >> 16);
    words[6] = item->align;
    words[7] = item->bits;
    words[8] = item->extra;
    words[9] = item->valid;
    words[10] = (WORD)item->mask;
    words[11] = (WORD)(item->mask >> 16);
    words[12] = (WORD)item->kind;
    words[13] = (WORD)(item->kind >> 16);
    for (i = 0; i < 6; i++) {
        words[14 + i] = tail[i];
    }
}

static void shape(void *buffer) {
    unsigned char got[48];
    DWORD written = 0x5555;
    DWORD needed = 0x5555;
    int i;
    for (i = 0; i < 48; i++) {
        got[i] = 0xEE;
    }
    put(" get=");
    put_hex(((GETFORMAT)method(buffer, 5))(buffer, got, sizeof got, &written));
    put(" written=");
    put_hex(written);
    put(" need=");
    put_hex(((GETFORMAT)method(buffer, 5))(buffer, NULL, 0, &needed));
    put("/");
    put_hex(needed);
    put(" ");
    for (i = 0; i < 42; i++) {
        static const char digits[] = "0123456789abcdef";
        char text[3];
        text[0] = digits[got[i] >> 4];
        text[1] = digits[got[i] & 15];
        text[2] = 0;
        put(text);
    }
}

static void primary_formats(CREATE create, HWND window, DWORD level) {
    void *device = NULL;
    void *buffer = NULL;
    DWORD desc[9];
    WORD words[26];
    int i;
    create(NULL, &device, NULL);
    ((COOP)method(device, 6))(device, window, level);
    for (i = 0; i < 9; i++) {
        desc[i] = 0;
    }
    desc[0] = 0x24;
    desc[1] = 1;
    ((CSB)method(device, 3))(device, desc, &buffer, NULL);
    for (i = 0; i < (int)(sizeof cases / sizeof cases[0]); i++) {
        lay(&cases[0], words);
        ((SETFORMAT)method(buffer, 14))(buffer, words);
        lay(&cases[i], words);
        put("primary");
        put_hex(level);
        put(".");
        put(cases[i].name);
        put(" set=");
        put_hex(((SETFORMAT)method(buffer, 14))(buffer, words));
        shape(buffer);
        put("\r\n");
    }
    ((PLAIN)method(buffer, 2))(buffer);
    ((PLAIN)method(device, 2))(device);
}

static void secondary_formats(CREATE create, HWND window) {
    void *device = NULL;
    void *buffer;
    DWORD desc[9];
    WORD words[26];
    int i;
    int j;
    create(NULL, &device, NULL);
    ((COOP)method(device, 6))(device, window, 2);
    for (i = 0; i < (int)(sizeof cases / sizeof cases[0]); i++) {
        lay(&cases[i], words);
        for (j = 0; j < 9; j++) {
            desc[j] = 0;
        }
        desc[0] = 0x24;
        desc[1] = 0x000100E0u;
        desc[2] = 48000;
        desc[4] = (DWORD)words;
        buffer = (void *)0x5555;
        put("secondary.");
        put(cases[i].name);
        put(" make=");
        put_hex(((CSB)method(device, 3))(device, desc, &buffer, NULL));
        if (buffer != NULL && buffer != (void *)0x5555) {
            shape(buffer);
            ((PLAIN)method(buffer, 2))(buffer);
        } else {
            put(buffer == NULL ? " null" : " kept");
        }
        put("\r\n");
    }
    ((PLAIN)method(device, 2))(device);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeDsFormat"};
    HWND window;
    CREATE create;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    create = (CREATE)GetProcAddress(LoadLibraryA("dsound.dll"), "DirectSoundCreate");
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsFormat", "dsformat", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    primary_formats(create, window, 2);
    primary_formats(create, window, 1);
    secondary_formats(create, window);
    put("dsformat: exit\r\n");
    ExitProcess(42);
}
