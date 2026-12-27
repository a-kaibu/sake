/*
 * 書体の代わりを探す決まりの表: 地域ごとに、もとの家族を渡さない MapCharacters が U+0000 から U+10FFFF の一文字ずつに選ぶ書体。
 *
 * - <地域> group: 結合しない文字の、続けて渡すと一度に覆われる組と、選ばれた書体 (無ければ none)。組の文字の範囲を次の行から並べる。
 * - <地域> mark: 結合する文字だけを渡したときの書体と、後に続けて一度に覆われる文字の組 (無ければ alone、二つより多ければ glue)。
 * - <地域> always: 前の文字の書体に無いのに、続けて覆われる組の在る文字。
 * - <地域> apart: always の文字のうち、その組の後には続かないもの。
 * - odd: 次の規則に合わない文字と相手の文字と、続けて覆われたか。always でない結合する文字は、前の組の書体が持つか、前の組に書体が無くて後に
 *   続く組と同じときだけ続く (before)。glue の後には、その書体が持つ文字だけが続く (after)。結合しない文字は、同じ組の文字にだけ続く (split)。
 * - <地域> as: 組も書体も全ての文字で同じ、先に調べた地域。初めてなら自分で、組を並べる。
 * - class: Windows の全ての地域のうち、分ける文字と 256 おきの文字に選ばれる書体が、初めの地域と違うものと、同じになる先に調べた地域 (無ければ地域の数)。
 * - lacks: 選ばれた家族ごとに、模倣していない書体と、その家族の選ばれたどれかの文字と結合する文字のうち、その書体に無い文字の範囲。
 *   glue の文字を持つ書体では、どれかの書体が選ばれた全ての文字のうち (glue の後に他の家族の文字が続きうる)。
 * - scales: 倍率が 1 でなかった文字の数。wrong: 失敗を答えたか、一文字を覆わなかった数。
 *
 * 調べる呼び出しは千万を超えるので、スレッドで分ける。どの答えも前の呼び出しに依らず、並びは番号で決めるので、出力は分け方に依らない。
 *
 * 表を作る地域は六つ。残りの三つの地域 (ja・fr-FR・空の名前) がどれも六つのうちの一つと同じ表になること (`as` の行) は、一つの guest が
 * 時間の上限に収まるように guest/dwfallsame.c (この源を SAME_TABLES を決めて作る) が調べる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

IMPORT LONG WINAPI InterlockedIncrement(volatile LONG *value);
IMPORT DWORD WINAPI EnumSystemLocalesEx(void *proc, DWORD flags, DWORD param, void *reserved);

#define END 0x110000u
#define GROUP_ROOM 1024u
#define SAMPLE_ROOM 4096u
/* 選ばれた書体と、比べるために一度だけ読んだ太さ・幅・傾き・模倣と家族の名前。書体が無ければ全て 0。 */
typedef struct {
    void *font;
    DWORD words[4];
    WCHAR name[64];
} Font;
typedef struct {
    Font font;
    DWORD first, last;
} Group;
static void *fallback;
#ifdef SAME_TABLES
#define NAME "dwfallsame"
/* 初めの二つが表を作る地域で、後の三つを照らす。 */
#define LOCALE_COUNT 5u
#else
#define NAME "dwfallmap"
#define LOCALE_COUNT 6u
#endif
static unsigned char chosen[END];
/* 一度に確かめる文字の数の上限。 */
#define RUN_ROOM 1024u
/* スレッドごとの、文字列を渡す側と、答えの数。初めの欄は COM の表なので、この構造体がそのまま IDWriteTextAnalysisSource になる。 */
typedef struct {
    const void *const *methods;
    const WCHAR *locale;
    DWORD length, scales, wrong;
    WCHAR units[2 * RUN_ROOM + 2];
    /* 組ごとの、結合する文字が後と前に続いたか。 */
    BOOL joined[2][GROUP_ROOM];
    /* 一つの地域で、調べる文字に選ばれた書体。 */
    Font found[SAMPLE_ROOM];
} Seeker;
/* 結合する文字 (Unicode の一般カテゴリ Mn・Mc・Me と、前の文字に付く他の文字)。 */
static const DWORD MARKS[][2] = {
    {0x300, 0x36F}, {0x483, 0x489}, {0x591, 0x5BD}, {0x5BF, 0x5BF}, {0x5C1, 0x5C2}, {0x5C4, 0x5C5}, {0x5C7, 0x5C7}, {0x610, 0x61A}, {0x640, 0x640},
    {0x64B, 0x65F}, {0x670, 0x670}, {0x6D6, 0x6DC}, {0x6DF, 0x6E4}, {0x6E7, 0x6E8}, {0x6EA, 0x6ED}, {0x711, 0x711}, {0x730, 0x74A}, {0x7A6, 0x7B0},
    {0x7EB, 0x7F3}, {0x7FA, 0x7FA}, {0x7FD, 0x7FD}, {0x816, 0x819}, {0x81B, 0x823}, {0x825, 0x827}, {0x829, 0x82D}, {0x859, 0x85B}, {0x897, 0x89F},
    {0x8CA, 0x8E1}, {0x8E3, 0x903}, {0x93A, 0x93C}, {0x93E, 0x94F}, {0x951, 0x957}, {0x962, 0x963}, {0x981, 0x983}, {0x9BC, 0x9BC}, {0x9BE, 0x9C4},
    {0x9C7, 0x9C8}, {0x9CB, 0x9CD}, {0x9D7, 0x9D7}, {0x9E2, 0x9E3}, {0x9FE, 0x9FE}, {0xA01, 0xA03}, {0xA3C, 0xA3C}, {0xA3E, 0xA42}, {0xA47, 0xA48},
    {0xA4B, 0xA4D}, {0xA51, 0xA51}, {0xA70, 0xA71}, {0xA75, 0xA75}, {0xA81, 0xA83}, {0xABC, 0xABC}, {0xABE, 0xAC5}, {0xAC7, 0xAC9}, {0xACB, 0xACD},
    {0xAE2, 0xAE3}, {0xAFA, 0xAFF}, {0xB01, 0xB03}, {0xB3C, 0xB3C}, {0xB3E, 0xB44}, {0xB47, 0xB48}, {0xB4B, 0xB4D}, {0xB55, 0xB57}, {0xB62, 0xB63},
    {0xB82, 0xB82}, {0xBBE, 0xBC2}, {0xBC6, 0xBC8}, {0xBCA, 0xBCD}, {0xBD7, 0xBD7}, {0xC00, 0xC04}, {0xC3C, 0xC3C}, {0xC3E, 0xC44}, {0xC46, 0xC48},
    {0xC4A, 0xC4D}, {0xC55, 0xC56}, {0xC62, 0xC63}, {0xC81, 0xC83}, {0xCBC, 0xCBC}, {0xCBE, 0xCC4}, {0xCC6, 0xCC8}, {0xCCA, 0xCCD}, {0xCD5, 0xCD6},
    {0xCE2, 0xCE3}, {0xCF3, 0xCF3}, {0xD00, 0xD03}, {0xD3B, 0xD3C}, {0xD3E, 0xD44}, {0xD46, 0xD48}, {0xD4A, 0xD4D}, {0xD57, 0xD57}, {0xD62, 0xD63},
    {0xD81, 0xD83}, {0xDCA, 0xDCA}, {0xDCF, 0xDD4}, {0xDD6, 0xDD6}, {0xDD8, 0xDDF}, {0xDF2, 0xDF3}, {0xE31, 0xE31}, {0xE34, 0xE3A}, {0xE47, 0xE4E},
    {0xEB1, 0xEB1}, {0xEB4, 0xEBC}, {0xEC8, 0xECE}, {0xF18, 0xF19}, {0xF35, 0xF35}, {0xF37, 0xF37}, {0xF39, 0xF39}, {0xF3E, 0xF3F}, {0xF71, 0xF84},
    {0xF86, 0xF87}, {0xF8D, 0xF97}, {0xF99, 0xFBC}, {0xFC6, 0xFC6}, {0x102B, 0x103E}, {0x1056, 0x1059}, {0x105E, 0x1060}, {0x1062, 0x1064},
    {0x1067, 0x106D}, {0x1071, 0x1074}, {0x1082, 0x108D}, {0x108F, 0x108F}, {0x109A, 0x109D}, {0x135D, 0x135F}, {0x1712, 0x1715}, {0x1732, 0x1734},
    {0x1752, 0x1753}, {0x1772, 0x1773}, {0x17B4, 0x17D3}, {0x17DD, 0x17DD}, {0x180A, 0x180D}, {0x180F, 0x180F}, {0x1885, 0x1886}, {0x18A9, 0x18A9},
    {0x1920, 0x192B}, {0x1930, 0x193B}, {0x1A17, 0x1A1B}, {0x1A55, 0x1A5E}, {0x1A60, 0x1A7C}, {0x1A7F, 0x1A7F}, {0x1AB0, 0x1ACE}, {0x1B00, 0x1B04},
    {0x1B34, 0x1B44}, {0x1B6B, 0x1B73}, {0x1B80, 0x1B82}, {0x1BA1, 0x1BAD}, {0x1BE6, 0x1BF3}, {0x1C24, 0x1C37}, {0x1CD0, 0x1CD2}, {0x1CD4, 0x1CE8},
    {0x1CED, 0x1CED}, {0x1CF4, 0x1CF4}, {0x1CF7, 0x1CF9}, {0x1DC0, 0x1DFF}, {0x200C, 0x200D}, {0x20D0, 0x20F0}, {0x2CEF, 0x2CF1}, {0x2D7F, 0x2D7F},
    {0x2DE0, 0x2DFF}, {0x302A, 0x302F}, {0x3099, 0x309A}, {0xA66F, 0xA672}, {0xA674, 0xA67D}, {0xA69E, 0xA69F}, {0xA6F0, 0xA6F1}, {0xA802, 0xA802},
    {0xA806, 0xA806}, {0xA80B, 0xA80B}, {0xA823, 0xA827}, {0xA82C, 0xA82C}, {0xA880, 0xA881}, {0xA8B4, 0xA8C5}, {0xA8E0, 0xA8F1}, {0xA8FF, 0xA8FF},
    {0xA926, 0xA92D}, {0xA947, 0xA953}, {0xA980, 0xA983}, {0xA9B3, 0xA9C0}, {0xA9E5, 0xA9E5}, {0xAA29, 0xAA36}, {0xAA43, 0xAA43}, {0xAA4C, 0xAA4D},
    {0xAA7B, 0xAA7D}, {0xAAB0, 0xAAB0}, {0xAAB2, 0xAAB4}, {0xAAB7, 0xAAB8}, {0xAABE, 0xAABF}, {0xAAC1, 0xAAC1}, {0xAAEB, 0xAAEF}, {0xAAF5, 0xAAF6},
    {0xABE3, 0xABEA}, {0xABEC, 0xABED}, {0xFB1E, 0xFB1E}, {0xFE00, 0xFE0F}, {0xFE20, 0xFE2F}, {0xFF9E, 0xFF9F}, {0x101FD, 0x101FD},
    {0x102E0, 0x102E0}, {0x10376, 0x1037A}, {0x10A01, 0x10A03}, {0x10A05, 0x10A06}, {0x10A0C, 0x10A0F}, {0x10A38, 0x10A3A}, {0x10A3F, 0x10A3F},
    {0x10AE5, 0x10AE6}, {0x10D24, 0x10D27}, {0x10D69, 0x10D6D}, {0x10EAB, 0x10EAC}, {0x10EFC, 0x10EFF}, {0x10F46, 0x10F50}, {0x10F82, 0x10F85},
    {0x11000, 0x11002}, {0x11038, 0x11046}, {0x11070, 0x11070}, {0x11073, 0x11074}, {0x1107F, 0x11082}, {0x110B0, 0x110BA}, {0x110C2, 0x110C2},
    {0x11100, 0x11102}, {0x11127, 0x11134}, {0x11145, 0x11146}, {0x11173, 0x11173}, {0x11180, 0x11182}, {0x111B3, 0x111C0}, {0x111C9, 0x111CC},
    {0x111CE, 0x111CF}, {0x1122C, 0x11237}, {0x1123E, 0x1123E}, {0x11241, 0x11241}, {0x112DF, 0x112EA}, {0x11300, 0x11303}, {0x1133B, 0x1133C},
    {0x1133E, 0x11344}, {0x11347, 0x11348}, {0x1134B, 0x1134D}, {0x11357, 0x11357}, {0x11362, 0x11363}, {0x11366, 0x1136C}, {0x11370, 0x11374},
    {0x113B8, 0x113C0}, {0x113C2, 0x113C2}, {0x113C5, 0x113C5}, {0x113C7, 0x113CA}, {0x113CC, 0x113D0}, {0x113D2, 0x113D2}, {0x113E1, 0x113E2},
    {0x11435, 0x11446}, {0x1145E, 0x1145E}, {0x114B0, 0x114C3}, {0x115AF, 0x115B5}, {0x115B8, 0x115C0}, {0x115DC, 0x115DD}, {0x11630, 0x11640},
    {0x116AB, 0x116B7}, {0x1171D, 0x1172B}, {0x1182C, 0x1183A}, {0x11930, 0x11935}, {0x11937, 0x11938}, {0x1193B, 0x1193E}, {0x11940, 0x11940},
    {0x11942, 0x11943}, {0x119D1, 0x119D7}, {0x119DA, 0x119E0}, {0x119E4, 0x119E4}, {0x11A01, 0x11A0A}, {0x11A33, 0x11A39}, {0x11A3B, 0x11A3E},
    {0x11A47, 0x11A47}, {0x11A51, 0x11A5B}, {0x11A8A, 0x11A99}, {0x11C2F, 0x11C36}, {0x11C38, 0x11C3F}, {0x11C92, 0x11CA7}, {0x11CA9, 0x11CB6},
    {0x11D31, 0x11D36}, {0x11D3A, 0x11D3A}, {0x11D3C, 0x11D3D}, {0x11D3F, 0x11D45}, {0x11D47, 0x11D47}, {0x11D8A, 0x11D8E}, {0x11D90, 0x11D91},
    {0x11D93, 0x11D97}, {0x11EF3, 0x11EF6}, {0x11F00, 0x11F01}, {0x11F03, 0x11F03}, {0x11F34, 0x11F3A}, {0x11F3E, 0x11F42}, {0x11F5A, 0x11F5A},
    {0x13440, 0x13440}, {0x13447, 0x13455}, {0x1611E, 0x1612F}, {0x16AF0, 0x16AF4}, {0x16B30, 0x16B36}, {0x16F4F, 0x16F4F}, {0x16F51, 0x16F87},
    {0x16F8F, 0x16F92}, {0x16FE4, 0x16FE4}, {0x16FF0, 0x16FF1}, {0x1BC9D, 0x1BC9E}, {0x1CF00, 0x1CF2D}, {0x1CF30, 0x1CF46}, {0x1D165, 0x1D169},
    {0x1D16D, 0x1D172}, {0x1D17B, 0x1D182}, {0x1D185, 0x1D18B}, {0x1D1AA, 0x1D1AD}, {0x1D242, 0x1D244}, {0x1DA00, 0x1DA36}, {0x1DA3B, 0x1DA6C},
    {0x1DA75, 0x1DA75}, {0x1DA84, 0x1DA84}, {0x1DA9B, 0x1DA9F}, {0x1DAA1, 0x1DAAF}, {0x1E000, 0x1E006}, {0x1E008, 0x1E018}, {0x1E01B, 0x1E021},
    {0x1E023, 0x1E024}, {0x1E026, 0x1E02A}, {0x1E08F, 0x1E08F}, {0x1E130, 0x1E136}, {0x1E2AE, 0x1E2AE}, {0x1E2EC, 0x1E2EF}, {0x1E4EC, 0x1E4EF},
    {0x1E5EE, 0x1E5EF}, {0x1E8D0, 0x1E8D6}, {0x1E944, 0x1E94A}, {0x1F3FB, 0x1F3FF}, {0xE0100, 0xE01EF},
};
#define MARK_ROOM 2513u
#define SPLIT_END 0x20000u
#define ODD_ROOM 2000u
/* 結合する文字の `Locale.of`: 上のビットと、後に続く組か次のどちらか。 */
#define MARKED 0x8000u
#define ALONE 0xFFFEu
#define GLUE 0xFFFFu
static unsigned short mark_of[END], mark_count;
static DWORD marks[MARK_ROOM + 1];
/* 一つの地域の表。`of` は文字ごとの組、`kept` は結合する文字ごとの、組の後に続けて覆われたか。 */
typedef struct {
    const WCHAR *name;
    DWORD group_count;
    unsigned short of[END];
    Group groups[GROUP_ROOM];
    Font mark_font[MARK_ROOM + 1];
    unsigned char always[END], kept[MARK_ROOM + 1][GROUP_ROOM];
} Locale;
static Locale locales[LOCALE_COUNT];
static struct {
    const char *kind;
    DWORD character, other;
    BOOL joined;
} odd_rows[ODD_ROOM];
static LONG odds;

static HRESULT WINAPI seeker_query(void *self, const GUID *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI seeker_count(void *self) {
    (void)self;
    return 1;
}
static HRESULT WINAPI seeker_at(Seeker *self, DWORD position, const WCHAR **text_at, DWORD *length) {
    *text_at = position < self->length ? self->units + position : NULL;
    *length = position < self->length ? self->length - position : 0;
    return 0;
}
static HRESULT WINAPI seeker_before(Seeker *self, DWORD position, const WCHAR **text_before, DWORD *length) {
    *text_before = position > 0 && position <= self->length ? self->units : NULL;
    *length = position > 0 && position <= self->length ? position : 0;
    return 0;
}
static DWORD WINAPI seeker_direction(void *self) {
    (void)self;
    return 0;
}
static HRESULT WINAPI seeker_named(Seeker *self, DWORD position, DWORD *length, const WCHAR **locale) {
    *length = self->length - position;
    *locale = self->locale;
    return 0;
}
static HRESULT WINAPI seeker_numbers(Seeker *self, DWORD position, DWORD *length, void **substitution) {
    *length = self->length - position;
    *substitution = NULL;
    return 0;
}
static const void *const SEEKER_METHODS[] = {(const void *)seeker_query,  (const void *)seeker_count,     (const void *)seeker_count, (const void *)seeker_at,
                                             (const void *)seeker_before, (const void *)seeker_direction, (const void *)seeker_named, (const void *)seeker_numbers};

#define THREADS 4u
static Seeker seekers[THREADS];
static void (*work)(Seeker *seeker, DWORD index);
static DWORD work_count;
static LONG work_taken;
static DWORD WINAPI worker(void *seeker) {
    DWORD index;
    while ((index = (DWORD)InterlockedIncrement(&work_taken) - 1) < work_count) {
        work((Seeker *)seeker, index);
    }
    return 0;
}
/* `does` を 0 から `count` の前までの番号で一度ずつ、スレッドに分けて呼び、全て終わるまで待つ。 */
static void shared_out(void (*does)(Seeker *seeker, DWORD index), DWORD count) {
    HANDLE threads[THREADS];
    DWORD i;
    work = does;
    work_count = count;
    work_taken = 0;
    for (i = 0; i < THREADS; i++) {
        seekers[i].methods = SEEKER_METHODS;
        threads[i] = CreateThread(NULL, 0, worker, &seekers[i], 0, NULL);
    }
    for (i = 0; i < THREADS; i++) {
        WaitForSingleObject(threads[i], INFINITE);
        CloseHandle(threads[i]);
    }
}

static DWORD put_unit(WCHAR *units, DWORD at, DWORD character) {
    if (character < 0x10000u) {
        units[at] = (WCHAR)character;
        return at + 1;
    }
    units[at] = (WCHAR)(0xD800u + ((character - 0x10000u) >> 10));
    units[at + 1] = (WCHAR)(0xDC00u + (character & 0x3FFu));
    return at + 2;
}
static void read_font(Font *read, void *font) {
    static const DWORD SLOTS[] = {4, 5, 6, 10};
    void *family = NULL, *strings = NULL;
    DWORD i;
    read->font = font;
    read->name[0] = 0;
    for (i = 0; i < COUNT(SLOTS); i++) {
        read->words[i] = font == NULL ? 0 : SLOT(font, SLOTS[i], GETFN)(font);
    }
    if (font != NULL) {
        SLOT(font, 3, OUTFN)(font, &family);
        SLOT(family, 6, OUTFN)(family, &strings);
        SLOT(strings, 8, TEXTFN)(strings, 0, read->name, COUNT(read->name));
        release(strings);
        release(family);
    }
}
static BOOL same_family(const Font *a, const Font *b) {
    DWORD i;
    for (i = 0; a->name[i] == b->name[i]; i++) {
        if (a->name[i] == 0) {
            return 1;
        }
    }
    return 0;
}
static BOOL alike(const Font *a, const Font *b) {
    DWORD i;
    for (i = 0; i < COUNT(a->words); i++) {
        if (a->words[i] != b->words[i]) {
            return 0;
        }
    }
    return same_family(a, b);
}
static DWORD covered(Seeker *seeker, DWORD length, void **font) {
    DWORD answer = 0, scale = 0;
    HRESULT hr;
    seeker->length = length;
    *font = NULL;
    hr = SLOT(fallback, 3, MAPFN)(fallback, seeker, 0, length, NULL, NULL, 400, 0, 5, &answer, font, &scale);
    seeker->wrong += hr != 0;
    seeker->scales += scale != F_ONE;
    return answer;
}
/* `before` の後に `character` を続けて渡すと、一度に覆われるか。 */
static BOOL together(Seeker *seeker, DWORD before, DWORD character) {
    DWORD length = put_unit(seeker->units, put_unit(seeker->units, 0, before), character);
    void *font;
    BOOL whole = covered(seeker, length, &font) == length;
    if (font != NULL) {
        release(font);
    }
    return whole;
}
static BOOL has(const Font *read, DWORD character) {
    void *font = read->font;
    BOOL answer = 0;
    if (font != NULL) {
        SLOT(font, 12, HASFN)(font, character, &answer);
    }
    return answer;
}
static void odd(const char *kind, DWORD character, DWORD other, BOOL joined) {
    DWORD at = (DWORD)InterlockedIncrement(&odds) - 1;
    if (at < ODD_ROOM) {
        odd_rows[at].kind = kind;
        odd_rows[at].character = character;
        odd_rows[at].other = other;
        odd_rows[at].joined = joined;
    }
}
static void shown_odds(void) {
    DWORD i;
    for (i = 0; i < (DWORD)odds && i < ODD_ROOM; i++) {
        add("odd ");
        add(odd_rows[i].kind);
        add(" ");
        add_hex(odd_rows[i].character, 6);
        add(" ");
        add_hex(odd_rows[i].other, 6);
        add_field(" ", odd_rows[i].joined);
        flush();
    }
}
/* 番号 `index` の地域と結合する文字を調べ、後に続く組を決める。 */
static void led(Seeker *seeker, DWORD index) {
    Locale *locale = &locales[index / mark_count];
    const Group *groups = locale->groups;
    DWORD mark = index % mark_count + 1, character = marks[mark], g, after = 0, length = put_unit(seeker->units, 0, character);
    BOOL (*joined)[GROUP_ROOM] = seeker->joined, always = 0;
    unsigned short lead = ALONE;
    Font *font = &locale->mark_font[mark];
    void *object;
    seeker->locale = locale->name;
    seeker->wrong += covered(seeker, length, &object) != length;
    read_font(font, object);
    for (g = 0; g < locale->group_count; g++) {
        joined[0][g] = together(seeker, groups[g].first, character);
        joined[1][g] = together(seeker, character, groups[g].first);
        always |= joined[0][g] && groups[g].font.font != NULL && !has(&groups[g].font, character);
        locale->kept[mark][g] = (unsigned char)joined[0][g];
        if (joined[1][g]) {
            lead = after++ == 0 ? (unsigned short)(MARKED | g) : GLUE;
        }
    }
    for (g = 0; g < locale->group_count; g++) {
        if (!always && joined[0][g] != (has(&groups[g].font, character) || (groups[g].font.font == NULL && lead == (MARKED | g)))) {
            odd("before", character, groups[g].first, joined[0][g]);
        }
        if (lead == GLUE && joined[1][g] != has(font, groups[g].first)) {
            odd("after", character, groups[g].first, joined[1][g]);
        }
    }
    locale->always[character] = (unsigned char)always;
    locale->of[character] = lead;
}
#define SPLIT_ROWS 256u
/* 初めの地域の、番号 `index` の 256 文字のうち結合しないものが、他の組の文字にも続かないか。 */
static void split(Seeker *seeker, DWORD index) {
    const Locale *locale = &locales[0];
    const Group *groups = locale->groups;
    DWORD g, character;
    seeker->locale = locale->name;
    for (character = index * SPLIT_ROWS; character < (index + 1) * SPLIT_ROWS; character++) {
        for (g = 0; mark_of[character] == 0 && g < locale->group_count && g < 64; g++) {
            if (g != locale->of[character] && has(&groups[g].font, character) && together(seeker, groups[g].first, character)) {
                odd("split", character, groups[g].first, 1);
            }
        }
    }
}
static DWORD group_of(Seeker *seeker, Locale *locale, DWORD character) {
    Group *groups = locale->groups;
    DWORD i, length = put_unit(seeker->units, 0, character);
    void *object;
    Font font;
    seeker->wrong += covered(seeker, length, &object) != length;
    read_font(&font, object);
    if (character > 0 && mark_of[character - 1] == 0 && alike(&groups[locale->of[character - 1]].font, &font) && together(seeker, character - 1, character)) {
        i = locale->of[character - 1];
    } else {
        for (i = 0; i < locale->group_count && !(alike(&groups[i].font, &font) && together(seeker, groups[i].first, character)); i++) {
        }
    }
    if (i == locale->group_count) {
        read_font(&groups[i].font, object);
        groups[i].first = character;
        locale->group_count++;
    } else if (object != NULL) {
        release(object);
    }
    return i;
}
/* `before` の組の文字の後に、続く `count` 個の文字が全て一度に覆われるか。覆われれば、どれも `before` の組 (結合しない文字は、同じ組の文字に
 * だけ続く)。対を作るサロゲートの範囲と、結合する文字を含むなら 0。 */
static BOOL runs(Seeker *seeker, const Locale *locale, DWORD before, DWORD count) {
    DWORD i, length = 0;
    void *object;
    Font font;
    BOOL whole;
    if (before + count >= END || (before + count >= 0xD800 && before <= 0xDFFF)) {
        return 0;
    }
    for (i = 0; i <= count; i++) {
        if (mark_of[before + i] != 0) {
            return 0;
        }
        length = put_unit(seeker->units, length, before + i);
    }
    whole = covered(seeker, length, &object) == length;
    read_font(&font, object);
    whole = whole && alike(&locale->groups[locale->of[before]].font, &font);
    if (object != NULL) {
        release(object);
    }
    return whole;
}
/* 番号 `index` の地域で、結合しない全ての文字の組を決める。同じ組の続く所は、続く間だけ倍に増やしながらまとめて確かめる。 */
static void grouped(Seeker *seeker, DWORD index) {
    Locale *locale = &locales[index];
    DWORD k = 0, count = 1, i;
    seeker->locale = locale->name;
    while (k < END) {
        if (count > 1 && k > 0 && runs(seeker, locale, k - 1, count)) {
            for (i = 0; i < count; i++) {
                locale->of[k + i] = locale->of[k - 1];
            }
            k += count;
            count = count < RUN_ROOM ? count * 2 : count;
        } else if (count > 2) {
            count /= 2;
        } else {
            if (mark_of[k] == 0) {
                locale->of[k] = (unsigned short)group_of(seeker, locale, k);
            }
            k++;
            count = 2;
        }
    }
    for (k = 0; k < END; k++) {
        if (mark_of[k] == 0) {
            locale->groups[locale->of[k]].last = k;
        }
    }
}
static BOOL (*inside)(DWORD character);
/* `from` から `to` の前までの、今の条件に合う文字の範囲を、一行に 16 ずつ並べる。 */
static void ranges(DWORD from, DWORD to) {
    DWORD first = END, on_line = 0, k;
    for (k = from; k <= to; k++) {
        BOOL now = k < to && inside(k);
        if (now && first == END) {
            first = k;
        } else if (!now && first != END) {
            add(on_line == 0 ? " " : ",");
            add_hex(first, 4 + (first > 0xFFFFu) + (first > 0xFFFFFu));
            if (first != k - 1) {
                add("-");
                add_hex(k - 1, 4 + (k - 1 > 0xFFFFu) + (k - 1 > 0xFFFFFu));
            }
            first = END;
            if (++on_line == 16) {
                flush();
                on_line = 0;
            }
        }
    }
    if (on_line != 0) {
        flush();
    }
}
/* 今並べている地域。 */
static const Locale *now;
static DWORD shown_group;
static const Font *shown_font;
/* `shown_font` が glue の文字を持つか。 */
static BOOL shown_glue;
static BOOL is_covered(DWORD character);
static BOOL in_group(DWORD character) { return now->of[character] == shown_group; }
static BOOL is_lacking(DWORD character) {
    return (chosen[character] != 0 || (shown_glue && is_covered(character))) && !has(shown_font, character);
}
static BOOL is_marked(DWORD character) { return mark_of[character] != 0 && now->of[character] == shown_group && alike(&now->mark_font[mark_of[character]], shown_font); }
static BOOL is_always(DWORD character) { return now->always[character]; }
static BOOL is_apart(DWORD character) { return now->always[character] && !now->kept[mark_of[character]][shown_group]; }
static void shown_marks(void) {
    DWORD i, k;
    for (i = 1; i <= mark_count; i++) {
        shown_group = now->of[marks[i]];
        shown_font = &now->mark_font[i];
        for (k = 1; k < i && !is_marked(marks[k]); k++) {
        }
        if (k < i) {
            continue;
        }
        add_wide(now->name);
        if (shown_group == ALONE || shown_group == GLUE) {
            add(shown_group == GLUE ? " mark glue " : " mark alone ");
        } else {
            add_field(" mark ", shown_group & ~MARKED);
            add(" ");
        }
        add_font(shown_font->font);
        flush();
        inside = is_marked;
        ranges(0, END);
    }
    add_wide(now->name);
    add(" always");
    flush();
    inside = is_always;
    ranges(0, END);
    inside = is_apart;
    for (shown_group = 0; shown_group < now->group_count; shown_group++) {
        for (k = 1; k <= mark_count && !is_apart(marks[k]); k++) {
        }
        if (k <= mark_count) {
            add_wide(now->name);
            add_field(" apart ", shown_group);
            flush();
            ranges(0, END);
        }
    }
}
static void shown(void) {
    for (shown_group = 0; shown_group < now->group_count; shown_group++) {
        add_wide(now->name);
        add_field(" group ", shown_group);
        add(" ");
        add_font(now->groups[shown_group].font.font);
        flush();
        inside = in_group;
        ranges(now->groups[shown_group].first, now->groups[shown_group].last + 1);
    }
}
/* `i` 番目の地域で、一文字に選ばれた書体。 */
static const Font *font_at(DWORD i, DWORD character) {
    const Locale *locale = &locales[i];
    return mark_of[character] != 0 ? &locale->mark_font[mark_of[character]] : &locale->groups[locale->of[character]].font;
}
static BOOL is_covered(DWORD character) {
    DWORD i;
    for (i = 0; i < LOCALE_COUNT && font_at(i, character)->font == NULL; i++) {
    }
    return i < LOCALE_COUNT;
}
/* `at` 番目の地域の表と全ての文字で同じ、先に調べた地域の番号 (無ければ `at`)。 */
static DWORD same_as(DWORD at) {
    const Locale *here = &locales[at];
    DWORD i, k;
    for (i = 0; i < at; i++) {
        const Locale *there = &locales[i];
        for (k = 0; k < END && there->of[k] == here->of[k]; k++) {
        }
        if (k < END) {
            continue;
        }
        for (k = 0; k < here->group_count && alike(&there->groups[k].font, &here->groups[k].font); k++) {
        }
        if (k < here->group_count) {
            continue;
        }
        for (k = 1; k <= mark_count && alike(&there->mark_font[k], &here->mark_font[k]); k++) {
        }
        if (k > mark_count) {
            return i;
        }
    }
    return at;
}
/* 選ばれた家族ごとの、書体に無い文字。 */
static void lacking(void) {
    static const Font *families[64];
    static unsigned char family_of[LOCALE_COUNT][GROUP_ROOM];
    DWORD count = 0, f, i, k;
    for (i = 0; i < LOCALE_COUNT; i++) {
        for (k = 0; k < locales[i].group_count; k++) {
            const Font *font = &locales[i].groups[k].font;
            family_of[i][k] = 0xFF;
            if (font->font != NULL) {
                for (f = 0; f < count && !same_family(families[f], font); f++) {
                }
                if (f == count) {
                    families[count++] = font;
                }
                family_of[i][k] = (unsigned char)f;
            }
        }
    }
    for (f = 0; f < count; f++) {
        void *family = NULL;
        DWORD fonts;
        for (k = 0; k < END; k++) {
            chosen[k] = mark_of[k] != 0;
            for (i = 0; i < LOCALE_COUNT && mark_of[k] == 0; i++) {
                chosen[k] |= family_of[i][locales[i].of[k]] == f;
            }
        }
        SLOT(families[f]->font, 3, OUTFN)(families[f]->font, &family);
        fonts = SLOT(family, 4, GETFN)(family);
        for (i = 0; i < fonts; i++) {
            Font font;
            void *object = NULL;
            SLOT(family, 5, ATFN)(family, i, &object);
            read_font(&font, object);
            shown_font = &font;
            if (font.words[3] == 0) {
                add_field("lacks ", i);
                add(" ");
                add_font(object);
                flush();
                shown_glue = 0;
                for (k = 1; k <= mark_count; k++) {
                    shown_glue |= locales[0].of[marks[k]] == GLUE && has(shown_font, marks[k]);
                }
                inside = is_lacking;
                ranges(0, END);
            }
            release(object);
        }
        release(family);
    }
}

static DWORD samples[SAMPLE_ROOM], sample_count;
/* 地域を分ける文字と、256 おきの文字を集める。 */
static void sampled(void) {
    static unsigned short seen[256][LOCALE_COUNT];
    DWORD k, i, j, count = 0;
    for (k = 0; k < END; k++) {
        BOOL split = 0;
        for (i = 1; i < LOCALE_COUNT; i++) {
            split |= !alike(font_at(i, k), font_at(0, k));
        }
        if (split) {
            for (j = 0; j < count; j++) {
                for (i = 0; i < LOCALE_COUNT && seen[j][i] == locales[i].of[k]; i++) {
                }
                if (i == LOCALE_COUNT) {
                    break;
                }
            }
            split = j == count && count < COUNT(seen);
            for (i = 0; split && i < LOCALE_COUNT; i++) {
                seen[count][i] = locales[i].of[k];
            }
            count += split;
        }
        if (split || (k % 256 == 0x40 && k < 0x40000u)) {
            samples[sample_count++] = k;
        }
    }
    line("splitting", count);
}
/* 調べる地域の名前と、その分け方 (同じになる先に調べた地域の番号)。 */
#define NAME_ROOM 2048u
static WCHAR asked[NAME_ROOM][96];
static DWORD asked_count, class_of[NAME_ROOM];
static BOOL WINAPI listed(const WCHAR *name, DWORD flags, DWORD extra) {
    DWORD i;
    (void)flags;
    (void)extra;
    for (i = 0; name[i] != 0; i++) {
        asked[asked_count][i] = name[i];
    }
    asked[asked_count++][i] = 0;
    return 1;
}
static void classed(Seeker *seeker, DWORD index) {
    Font *found = seeker->found;
    void *object;
    DWORD i, k;
    seeker->locale = asked[index];
    for (k = 0; k < sample_count; k++) {
        covered(seeker, put_unit(seeker->units, 0, samples[k]), &object);
        read_font(&found[k], object);
    }
    for (i = 0; i < LOCALE_COUNT; i++) {
        for (k = 0; k < sample_count && alike(&found[k], font_at(i, samples[k])); k++) {
        }
        if (k == sample_count) {
            break;
        }
    }
    for (k = 0; k < sample_count; k++) {
        if (found[k].font != NULL) {
            release(found[k].font);
        }
    }
    class_of[index] = i;
}
static void shown_classes(DWORD from, DWORD to) {
    for (; from < to; from++) {
        if (class_of[from] != 0) {
            add_wide(asked[from]);
            add_field(" class ", class_of[from]);
            flush();
        }
    }
}
/* 機械に無い地域と、大文字小文字の違う地域。 */
static const char *const OTHERS[] = {"ja-jp", "JA", "ja-us", "jav", "ko-kr", "ko-us", "KO", "zh", "zh-cn", "zh-us", "zh-hans", "zh-hans-us", "zh-hant", "zh-hant-us", "zh-hant-hk", "zh-hk", "zh-HK-x", "zh-tw", "zh-mo", "zh-sg", "en-JP", "x-ja"};

void entry(void) {
    static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
#ifdef SAME_TABLES
    static const WCHAR NEUTRAL[] = {'j', 'a', 0};
    static const WCHAR FRENCH[] = {'f', 'r', '-', 'F', 'R', 0};
    static const WCHAR EMPTY[] = {0};
#else
    static const WCHAR SIMPLIFIED[] = {'z', 'h', '-', 'C', 'N', 0};
    static const WCHAR TRADITIONAL[] = {'z', 'h', '-', 'T', 'W', 0};
    static const WCHAR KOREAN[] = {'k', 'o', '-', 'K', 'R', 0};
    static const WCHAR HONG_KONG[] = {'z', 'h', '-', 'H', 'K', 0};
#endif
#ifdef SAME_TABLES
    static const WCHAR *const LOCALES[LOCALE_COUNT] = {ENGLISH, JAPANESE, NEUTRAL, FRENCH, EMPTY};
#else
    static const WCHAR *const LOCALES[LOCALE_COUNT] = {ENGLISH, JAPANESE, SIMPLIFIED, TRADITIONAL, KOREAN, HONG_KONG};
#endif
    DWORD i, k, scales = 0, wrong = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts(NAME);
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    for (i = 0; i < COUNT(MARKS); i++) {
        for (k = MARKS[i][0]; k <= MARKS[i][1]; k++) {
            mark_of[k] = ++mark_count;
            marks[mark_count] = k;
        }
    }
    for (i = 0; i < LOCALE_COUNT; i++) {
        locales[i].name = LOCALES[i];
    }
    shared_out(grouped, LOCALE_COUNT);
    shared_out(led, LOCALE_COUNT * mark_count);
    shared_out(split, SPLIT_END / SPLIT_ROWS);
    shown_odds();
#ifdef SAME_TABLES
    for (i = 2; i < LOCALE_COUNT; i++) {
        add_wide(locales[i].name);
        add_field(" as ", same_as(i));
        flush();
    }
#else
    for (i = 0; i < LOCALE_COUNT; i++) {
        DWORD as = same_as(i);
        now = &locales[i];
        add_wide(now->name);
        add_field(" as ", as);
        flush();
        if (as == i) {
            shown();
            shown_marks();
        }
    }
    sampled();
    EnumSystemLocalesEx((void *)listed, 0, 0, NULL);
    DWORD system = asked_count;
    for (i = 0; i < COUNT(OTHERS); i++) {
        for (k = 0; OTHERS[i][k] != 0; k++) {
            asked[asked_count][k] = (WCHAR)OTHERS[i][k];
        }
        asked[asked_count++][k] = 0;
    }
    shared_out(classed, asked_count);
    shown_classes(0, system);
    line("locales", system);
    lacking();
    shown_classes(system, asked_count);
#endif
    for (i = 0; i < THREADS; i++) {
        scales += seekers[i].scales;
        wrong += seekers[i].wrong;
    }
    line("scales", scales);
    line("wrong", wrong);
    line("odds", (DWORD)odds);
    put(NAME ": done\r\n");
    ExitProcess(42);
}
