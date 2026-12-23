/*
 * 形式の勧め (acmFormatSuggest) が、駆動部と求めの組ごとに書くものと、小さい構造体への acmDriverDetailsW の縦断シナリオ。
 *
 * 書くもの: 駆動部・元の形式・求める種類ごとに、欄の旗と置いた値の組の全ての答えと最後のエラーと写した先の初めの十語から作った
 * 一つの数。一つ目の元の形式で駆動部の扱う種類と、二つ目の ADPCM は、答えの行もそのまま書く。
 */
#include "acm.h"

typedef HANDLE HACMDRIVERID;
typedef BOOL(CALLBACK *DRIVERENUM)(HACMDRIVERID id, DWORD instance, DWORD support);

IMPORT UINT WINAPI acmDriverEnum(DRIVERENUM callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI acmDriverOpen(HACMDRIVER *driver, HACMDRIVERID id, DWORD flags);
IMPORT UINT WINAPI acmDriverDetailsW(HACMDRIVERID id, void *details, DWORD flags);

/** 今の組の答えから作った数 (FNV-1a) と、答えの行を書くか。 */
static DWORD sum;
static int shown;

static void mix(const void *bytes, DWORD size) {
    const BYTE *at = bytes;
    DWORD i;
    for (i = 0; i < size; i++) {
        sum = (sum ^ at[i]) * 16777619;
    }
}

static HACMDRIVERID ids[16];
static DWORD count;

static BOOL CALLBACK collect(HACMDRIVERID id, DWORD instance, DWORD support) {
    (void)instance;
    (void)support;
    if (count < 16) {
        ids[count++] = id;
    }
    return TRUE;
}

static void ask(HACMDRIVER driver, FORMAT *from, DWORD mode, DWORD flags, WORD tag, WORD channels, DWORD rate, WORD bits, DWORD room) {
    FORMAT to;
    WORD before[10];
    UINT got;
    DWORD error;
    int i;
    int same = 1;
    for (i = 0; i < 32; i++) {
        to.words[i] = 0xCCCC;
    }
    to.words[0] = tag;
    to.words[1] = channels;
    to.words[2] = (WORD)rate;
    to.words[3] = (WORD)(rate >> 16);
    to.words[7] = bits;
    for (i = 0; i < 10; i++) {
        before[i] = to.words[i];
    }
    SetLastError(MARK);
    got = acmFormatSuggest(driver, from, &to, room, flags << 16);
    error = GetLastError();
    for (i = 0; i < 10; i++) {
        same &= before[i] == to.words[i];
    }
    mix(&flags, 4);
    mix(&mode, 4);
    mix(&got, 4);
    mix(&error, 4);
    mix(&to, 20);
    if (!shown) {
        return;
    }
    put_value("  ", flags << 8 | mode);
    put_value("", got);
    put(error == MARK ? " kept" : " clear");
    if (same) {
        put(" untouched\r\n");
    } else {
        put_words(" ", (const BYTE *)&to, 10);
        put("\r\n");
    }
}

static void asked(HACMDRIVER driver, FORMAT *from, WORD tag) {
    DWORD flags;
    for (flags = 0; flags < 16; flags++) {
        if ((flags & 1) != 0 || tag == TAG_PCM) {
            ask(driver, from, 0, flags, tag, 7, 1000, 12, 50);
            if ((flags & 2) != 0) {
                ask(driver, from, 1, flags, tag, from->words[1], 1000, 12, 50);
            }
            if ((flags & 4) != 0) {
                ask(driver, from, 2, flags, tag, 7, from->words[2], 12, 50);
            }
            if ((flags & 6) == 6) {
                ask(driver, from, 3, flags, tag, from->words[1], from->words[2], 12, 50);
            }
            if ((flags & 8) != 0) {
                ask(driver, from, 4, flags, tag, from->words[1], from->words[2], 8, 50);
                ask(driver, from, 5, flags, tag, from->words[1], from->words[2], 4, 50);
            }
        }
    }
    /* 種類を決めないとき、置いた種類の代わりに駆動部が書くもの。 */
    ask(driver, from, 8, 0, 0x99, 7, 1000, 12, 50);
    ask(driver, from, 8, 8, 0x99, 7, 1000, 12, 50);
    ask(driver, from, 8, 6, 0x99, from->words[1], 1000, 12, 50);
    ask(driver, from, 8, 2, 0x99, 7, 1000, 12, 50);
    ask(driver, from, 6, 0x10, tag, 7, 1000, 12, 50);
    ask(driver, from, 6, 0x11, tag, 7, 1000, 12, 50);
    ask(driver, from, 7, 0, tag, 7, 1000, 12, 17);
    ask(driver, from, 7, 1, tag, 7, 1000, 12, 17);
    ask(driver, from, 7, 0, tag, 7, 1000, 12, 15);
    ask(driver, from, 7, 1, tag, 7, 1000, 12, 15);
}

void entry(void) {
    static const WORD tags[] = {TAG_PCM, TAG_IMA, TAG_MS, 6, 7, 0x31, 0x55};
    static const DWORD own[] = {1, 6, 2, 3, 5};
    FORMAT from[6];
    HACMDRIVER driver = NULL;
    DWORD d;
    DWORD f;
    DWORD t;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmleft: start\r\n");
    acmDriverEnum(collect, 0, 0);
    for (d = 0; d < count; d++) {
        for (t = 0x14; t <= 0x20; t++) {
            static DWORD words[450];
            for (f = 0; f < 450; f++) {
                words[f] = 0xEEEEEEEE;
            }
            words[0] = t;
            SetLastError(MARK);
            answer("details", acmDriverDetailsW(ids[d], words, 0));
            put_value(" size", t);
            put_words(" words", (const BYTE *)words, 18);
            put("\r\n");
        }
    }
    pcm_format(&from[0], 1, 22050, 16);
    pcm_format(&from[1], 2, 11025, 16);
    pcm_format(&from[2], 1, 8000, 8);
    pcm_format(&from[3], 2, 44100, 8);
    ima_format(&from[4], 1, 22050, 512);
    ms_format(&from[5], 2, 11025, 512);
    for (d = 0; d <= count; d++) {
        if (d > 0) {
            acmDriverOpen(&driver, ids[d - 1], 0);
        }
        for (f = 0; f < 6; f++) {
            for (t = 0; t < 7; t++) {
                put_value("driver", d);
                put_value(" from", f);
                put_value(" tag", tags[t]);
                /* 駆動部は IMA・MP3・Microsoft・G.711・GSM・PCM の順で、扱う形式は tags の中の番号。 */
                shown = (f == 0 || f == 5) && (tags[t] == TAG_PCM || (d > 0 && d < 6 && t == own[d - 1]));
                if (shown) {
                    put("\r\n");
                }
                sum = 2166136261u;
                asked(driver, &from[f], tags[t]);
                put_value(" sum", sum);
                put("\r\n");
            }
        }
    }
    put("acmleft: end\r\n");
    ExitProcess(42);
}
