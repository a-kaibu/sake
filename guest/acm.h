/* 音の圧縮の変換 (msacm32) のゲストが使う宣言と道具。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_ACM_H
#define SAKE_GUEST_ACM_H

#include "out.h"
#include "winmm.h"

typedef void *HACMSTREAM;
typedef void *HACMDRIVER;
/* DWORD_PTR。 */
typedef __SIZE_TYPE__ UPTR;

/* msacm.h は 1 バイトに詰める (x64 は 124 バイト)。 */
typedef struct __attribute__((packed)) {
    DWORD size;
    DWORD status;
    UPTR user;
    BYTE *source;
    DWORD source_length;
    DWORD source_used;
    UPTR source_user;
    BYTE *target;
    DWORD target_length;
    DWORD target_used;
    UPTR target_user;
    DWORD reserved[sizeof(void *) == 8 ? 15 : 10];
} ACMSTREAMHEADER;

/* WAVEFORMATEX と、形式ごとの後ろの欄。欄は 2 バイト境界なので、語の並びで持つ。 */
typedef struct {
    WORD words[32];
} FORMAT;

IMPORT UINT WINAPI acmStreamOpen(HACMSTREAM *stream, HACMDRIVER driver, const FORMAT *source, const FORMAT *target, const void *filter, UPTR callback, UPTR instance, DWORD flags);
IMPORT UINT WINAPI acmStreamClose(HACMSTREAM stream, DWORD flags);
IMPORT UINT WINAPI acmStreamSize(HACMSTREAM stream, DWORD input, DWORD *output, DWORD flags);
IMPORT UINT WINAPI acmStreamPrepareHeader(HACMSTREAM stream, ACMSTREAMHEADER *header, DWORD flags);
IMPORT UINT WINAPI acmStreamUnprepareHeader(HACMSTREAM stream, ACMSTREAMHEADER *header, DWORD flags);
IMPORT UINT WINAPI acmStreamConvert(HACMSTREAM stream, ACMSTREAMHEADER *header, DWORD flags);
IMPORT UINT WINAPI acmStreamReset(HACMSTREAM stream, DWORD flags);
IMPORT UINT WINAPI acmFormatSuggest(HACMDRIVER driver, FORMAT *source, FORMAT *target, DWORD size, DWORD flags);
IMPORT UINT WINAPI acmMetrics(HANDLE object, UINT metric, void *value);

#define MARK 1234u
#define TAG_PCM 1
#define TAG_MS 2
#define TAG_IMA 0x11
#define BLOCKALIGN 0x4u
#define START 0x10u
#define END 0x20u
#define QUERY 1u
#define NONREALTIME 4u
#define DESTINATION 1u

static inline void zero(void *at, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        ((BYTE *)at)[i] = 0;
    }
}

/* 書かれなかったバイトが分かるように、変換の先を 0xCC で埋める。size は 4 の倍数。 */
static inline void refill(void *at, DWORD size) {
    DWORD i;
    for (i = 0; i < size / 4; i++) {
        ((DWORD *)at)[i] = 0xCCCCCCCCu;
    }
}

static inline void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 名前・答え・最後のエラー (呼び手が呼び出しの前に MARK にしておく)。行は終えない。 */
static inline void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put_value(name, got);
    put_value(" error", error);
}

/* 頭の 18 バイト。 */
static inline void base_format(FORMAT *format, WORD tag, WORD channels, DWORD rate, WORD bits, WORD align, DWORD average, WORD extra) {
    zero(format, sizeof *format);
    format->words[0] = tag;
    format->words[1] = channels;
    format->words[2] = (WORD)rate;
    format->words[3] = (WORD)(rate >> 16);
    format->words[4] = (WORD)average;
    format->words[5] = (WORD)(average >> 16);
    format->words[6] = align;
    format->words[7] = bits;
    format->words[8] = extra;
}

static inline void pcm_format(FORMAT *format, WORD channels, DWORD rate, WORD bits) {
    WORD align = (WORD)(channels * bits / 8);
    base_format(format, TAG_PCM, channels, rate, bits, align, rate * align, 0);
}

static inline void ima_format(FORMAT *format, WORD channels, DWORD rate, WORD align) {
    WORD samples = (WORD)((align - 4 * channels) * 8 / (4 * channels) + 1);
    base_format(format, TAG_IMA, channels, rate, 4, align, rate * align / samples, 2);
    format->words[9] = samples;
}

static inline void ms_format(FORMAT *format, WORD channels, DWORD rate, WORD align) {
    static const short pairs[14] = {256, 0, 512, -256, 0, 0, 192, 64, 240, 0, 460, -208, 392, -232};
    WORD samples = (WORD)((align - 7 * channels) * 8 / (4 * channels) + 2);
    int i;
    base_format(format, TAG_MS, channels, rate, 4, align, rate * align / samples, 32);
    format->words[9] = samples;
    format->words[10] = 7;
    for (i = 0; i < 14; i++) {
        format->words[11 + i] = (WORD)pairs[i];
    }
}

/* 16 ビットの語を、詰めた 16 進の行で書く。 */
static inline void put_words(const char *name, const BYTE *at, DWORD count) {
    static const char digits[] = "0123456789abcdef";
    char text[6];
    DWORD i;
    put(name);
    put("=");
    text[4] = ' ';
    text[5] = 0;
    for (i = 0; i < count; i++) {
        text[0] = digits[at[2 * i + 1] >> 4];
        text[1] = digits[at[2 * i + 1] & 15];
        text[2] = digits[at[2 * i] >> 4];
        text[3] = digits[at[2 * i] & 15];
        put(text);
    }
}

static inline DWORD sum_of(const BYTE *at, DWORD count) {
    DWORD sum = 0;
    DWORD i;
    for (i = 0; i < count; i++) {
        sum = sum * 31 + at[i];
    }
    return sum;
}

#endif
