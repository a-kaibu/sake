/*
 * 音の圧縮の勧め (msacm32 の acmFormatSuggest) に、Windows の駆動部のどれも扱わない形式の元を渡す縦断シナリオ (体験版 7766 は、
 * Ogg Vorbis の音を PCM にする駆動部を、全ての駆動部を開いて探す)。
 *
 * 書くもの: 元の形式・開いた駆動部・求め方ごとの答えと最後のエラーと、写す先の中身 (変わらなければ untouched)。ハンドルの数値は書かない。
 */
#include "acm.h"

typedef HANDLE HACMDRIVERID;
typedef BOOL(CALLBACK *DRIVERENUM)(HACMDRIVERID id, DWORD instance, DWORD support);

IMPORT UINT WINAPI acmDriverEnum(DRIVERENUM callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI acmDriverOpen(HACMDRIVER *driver, HACMDRIVERID id, DWORD flags);
IMPORT UINT WINAPI acmDriverClose(HACMDRIVER driver, DWORD flags);
IMPORT UINT WINAPI acmDriverDetailsW(HACMDRIVERID id, void *details, DWORD flags);

#define DRIVERS 6

static HACMDRIVERID ids[DRIVERS];
/* 駆動部の wMid と wPid。 */
static DWORD makers[DRIVERS];
static DWORD count;

static BOOL CALLBACK collect(HACMDRIVERID id, DWORD instance, DWORD support) {
    (void)instance;
    (void)support;
    if (count < DRIVERS) {
        ids[count] = id;
    }
    count++;
    return TRUE;
}

/* 列挙の順は機械ごとに違うので、wMid と wPid の順に並べる。 */
static void sort(void) {
    static DWORD words[450];
    DWORD i;
    DWORD k;
    for (i = 0; i < count && i < DRIVERS; i++) {
        zero(words, sizeof words);
        words[0] = 1800;
        acmDriverDetailsW(ids[i], words, 0);
        makers[i] = words[3];
        for (k = i; k > 0 && makers[k - 1] > makers[k]; k--) {
            DWORD maker = makers[k];
            HACMDRIVERID id = ids[k];
            makers[k] = makers[k - 1];
            ids[k] = ids[k - 1];
            makers[k - 1] = maker;
            ids[k - 1] = id;
        }
    }
}

static void suggest(const char *name, HACMDRIVER driver, FORMAT *from, WORD want, DWORD size, DWORD flags) {
    FORMAT to;
    FORMAT before;
    int same = 1;
    int i;
    for (i = 0; i < 32; i++) {
        to.words[i] = 0xCCCC;
    }
    to.words[0] = want;
    to.words[1] = 1;
    to.words[2] = 22050;
    to.words[3] = 0;
    to.words[7] = 16;
    for (i = 0; i < 32; i++) {
        before.words[i] = to.words[i];
    }
    SetLastError(MARK);
    answer(name, acmFormatSuggest(driver, from, &to, size, flags));
    for (i = 0; i < 32; i++) {
        same &= to.words[i] == before.words[i];
    }
    if (same) {
        put(" untouched");
    } else {
        put_words(" format", (const BYTE *)&to, 26);
    }
    put("\r\n");
}

static void suggests(HACMDRIVER driver, FORMAT *from) {
    suggest("  any", driver, from, TAG_PCM, 50, 0);
    suggest("  any.18", driver, from, TAG_PCM, 18, 0);
    suggest("  any.17", driver, from, TAG_PCM, 17, 0);
    suggest("  pcm", driver, from, TAG_PCM, 50, 0x10000);
    suggest("  pcm.18", driver, from, TAG_PCM, 18, 0x10000);
    suggest("  pcm.16", driver, from, TAG_PCM, 16, 0x10000);
    suggest("  pcm.15", driver, from, TAG_PCM, 15, 0x10000);
    suggest("  pcm.zero", driver, from, TAG_PCM, 0, 0x10000);
    suggest("  pcm.channels", driver, from, TAG_PCM, 50, 0x30000);
    suggest("  pcm.rate", driver, from, TAG_PCM, 50, 0x50000);
    suggest("  pcm.bits", driver, from, TAG_PCM, 50, 0x90000);
    suggest("  pcm.all", driver, from, TAG_PCM, 50, 0xF0000);
    suggest("  channels", driver, from, TAG_PCM, 50, 0x20000);
    suggest("  ima", driver, from, TAG_IMA, 50, 0x10000);
    suggest("  ms", driver, from, TAG_MS, 50, 0x10000);
    suggest("  same", driver, from, from->words[0], 50, 0x10000);
    suggest("  other", driver, from, 0x7778, 50, 0x10000);
}

void entry(void) {
    FORMAT formats[4];
    DWORD i;
    DWORD f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmforeign: start\r\n");
    acmDriverEnum(collect, 0, 0);
    sort();
    /* Ogg Vorbis の mode 3+ (体験版の音の頭)、知らない番号、WAVE_FORMAT_EXTENSIBLE、番号 0。 */
    base_format(&formats[0], 0x6771, 2, 44100, 16, 1, 16000, 8);
    base_format(&formats[1], 0x7777, 1, 22050, 4, 512, 11000, 2);
    base_format(&formats[2], 0xFFFE, 2, 44100, 16, 4, 176400, 22);
    base_format(&formats[3], 0, 1, 22050, 8, 1, 22050, 0);
    for (f = 0; f < 4; f++) {
        put_value("format", formats[f].words[0]);
        put("\r\n any driver\r\n");
        suggests(NULL, &formats[f]);
        for (i = 0; i < count && i < DRIVERS; i++) {
            HACMDRIVER driver = NULL;
            put_value(" driver", makers[i]);
            put_value(" open", acmDriverOpen(&driver, ids[i], 0));
            put("\r\n");
            suggests(driver, &formats[f]);
            acmDriverClose(driver, 0);
        }
    }
    put("acmforeign: end\r\n");
    ExitProcess(42);
}
