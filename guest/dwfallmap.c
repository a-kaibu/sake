/*
 * 書体の代わりを探す決まりの表: 地域ごとに、もとの家族を渡さない MapCharacters が U+0000 から U+10FFFF の一文字ずつに選ぶ書体。
 *
 * - <地域> group: 続けて渡すと一度に覆われる文字の組と、選ばれた書体 (無ければ none)。組の文字の範囲を次の行から並べる。
 * - <地域> as: 組も書体も全ての文字で同じ、先に調べた地域。初めてなら自分で、組を並べる。
 * - class: Windows の全ての地域のうち、分ける文字と 256 おきの文字に選ばれる書体が、初めの地域と違うものと、同じになる先に調べた地域 (無ければ 9)。
 * - lacks: 選ばれた家族ごとに、模倣していない書体と、その家族の選ばれたどれかの文字のうち、その書体に無い文字の範囲。
 * - scales: 倍率が 1 でなかった文字の数。wrong: 失敗を答えたか、一文字を覆わなかった数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

IMPORT DWORD WINAPI EnumSystemLocalesEx(void *proc, DWORD flags, DWORD param, void *reserved);

#define END 0x110000u
typedef struct {
    void *font;
    DWORD first;
} Group;
static void *fallback;
#define LOCALE_COUNT 9u
static unsigned short all_of[LOCALE_COUNT][END], *groups_of;
static Group all_groups[LOCALE_COUNT][1024], *groups;
static DWORD group_count, scales, wrong;
static unsigned char chosen[END];
static WCHAR units[4];

static DWORD put_unit(DWORD at, DWORD character) {
    if (character < 0x10000u) {
        units[at] = (WCHAR)character;
        return at + 1;
    }
    units[at] = (WCHAR)(0xD800u + ((character - 0x10000u) >> 10));
    units[at + 1] = (WCHAR)(0xDC00u + (character & 0x3FFu));
    return at + 2;
}
static BOOL same_family(void *a, void *b) {
    static WCHAR names[2][64];
    void *fonts[2];
    DWORD i;
    fonts[0] = a;
    fonts[1] = b;
    for (i = 0; i < 2; i++) {
        void *family = NULL, *strings = NULL;
        SLOT(fonts[i], 3, OUTFN)(fonts[i], &family);
        SLOT(family, 6, OUTFN)(family, &strings);
        names[i][0] = 0;
        SLOT(strings, 8, TEXTFN)(strings, 0, names[i], COUNT(names[i]));
        release(strings);
        release(family);
    }
    for (i = 0; names[0][i] == names[1][i]; i++) {
        if (names[0][i] == 0) {
            return 1;
        }
    }
    return 0;
}
static BOOL alike(void *a, void *b) {
    static const DWORD SLOTS[] = {4, 5, 6, 10};
    DWORD i;
    if (a == NULL || b == NULL) {
        return a == b;
    }
    for (i = 0; i < COUNT(SLOTS); i++) {
        if (SLOT(a, SLOTS[i], GETFN)(a) != SLOT(b, SLOTS[i], GETFN)(b)) {
            return 0;
        }
    }
    return same_family(a, b);
}
static DWORD covered(DWORD length, void **font) {
    DWORD answer = 0, scale = 0;
    HRESULT hr;
    source_length = length;
    *font = NULL;
    hr = SLOT(fallback, 3, MAPFN)(fallback, (void *)&source, 0, length, NULL, NULL, 400, 0, 5, &answer, font, &scale);
    wrong += hr != 0;
    scales += scale != F_ONE;
    return answer;
}
/* `before` の後に `character` を続けて渡すと、一度に覆われるか。 */
static BOOL together(DWORD before, DWORD character) {
    DWORD length = put_unit(put_unit(0, before), character);
    void *font;
    BOOL whole = covered(length, &font) == length;
    if (font != NULL) {
        release(font);
    }
    return whole;
}
static DWORD group_of(DWORD character) {
    DWORD i, length = put_unit(0, character);
    void *font;
    wrong += covered(length, &font) != length;
    if (character > 0 && alike(groups[groups_of[character - 1]].font, font) && together(character - 1, character)) {
        i = groups_of[character - 1];
    } else {
        for (i = 0; i < group_count && !(alike(groups[i].font, font) && together(groups[i].first, character)); i++) {
        }
    }
    if (i == group_count) {
        groups[i].font = font;
        groups[i].first = character;
        group_count++;
    } else if (font != NULL) {
        release(font);
    }
    return i;
}
static BOOL (*inside)(DWORD character);
/* 今の条件に合う文字の範囲を、一行に 16 ずつ並べる。 */
static void ranges(void) {
    DWORD first = END, on_line = 0, k;
    for (k = 0; k <= END; k++) {
        BOOL now = k < END && inside(k);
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
static DWORD shown_group;
static void *shown_font;
static BOOL in_group(DWORD character) { return groups_of[character] == shown_group; }
static BOOL is_lacking(DWORD character) {
    BOOL has = 0;
    if (chosen[character] == 0) {
        return 0;
    }
    SLOT(shown_font, 12, HASFN)(shown_font, character, &has);
    return !has;
}
static void shown(const WCHAR *locale) {
    for (shown_group = 0; shown_group < group_count; shown_group++) {
        add_wide(locale);
        add_field(" group ", shown_group);
        add(" ");
        add_font(groups[shown_group].font);
        flush();
        inside = in_group;
        ranges();
    }
}
/* 今の地域の表と全ての文字で同じ、先に調べた地域の番号 (無ければ `now`)。 */
static DWORD same_as(DWORD now) {
    DWORD i, k;
    for (i = 0; i < now; i++) {
        for (k = 0; k < END && all_of[i][k] == all_of[now][k]; k++) {
        }
        if (k < END) {
            continue;
        }
        for (k = 0; k < group_count && alike(all_groups[i][k].font, all_groups[now][k].font); k++) {
        }
        if (k == group_count) {
            return i;
        }
    }
    return now;
}
/* 選ばれた家族ごとの、書体に無い文字。 */
static void lacking(void) {
    static void *families[64];
    static unsigned char family_of[LOCALE_COUNT][1024];
    DWORD count = 0, f, i, k;
    for (i = 0; i < LOCALE_COUNT; i++) {
        for (k = 0; k < COUNT(all_groups[i]) && (k == 0 || all_groups[i][k].first != 0); k++) {
            void *font = all_groups[i][k].font;
            family_of[i][k] = 0xFF;
            if (font != NULL) {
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
            chosen[k] = 0;
            for (i = 0; i < LOCALE_COUNT; i++) {
                chosen[k] |= family_of[i][all_of[i][k]] == f;
            }
        }
        SLOT(families[f], 3, OUTFN)(families[f], &family);
        fonts = SLOT(family, 4, GETFN)(family);
        for (i = 0; i < fonts; i++) {
            SLOT(family, 5, ATFN)(family, i, &shown_font);
            if (SLOT(shown_font, 10, GETFN)(shown_font) == 0) {
                add_field("lacks ", i);
                add(" ");
                add_font(shown_font);
                flush();
                inside = is_lacking;
                ranges();
            }
            release(shown_font);
        }
        release(family);
    }
}

static DWORD samples[4096], sample_count, locale_total;
/* 地域を分ける文字と、256 おきの文字を集める。 */
static void sampled(void) {
    static unsigned short seen[256][LOCALE_COUNT];
    DWORD k, i, j, count = 0;
    for (k = 0; k < END; k++) {
        BOOL split = 0;
        for (i = 1; i < LOCALE_COUNT; i++) {
            split |= !alike(all_groups[i][all_of[i][k]].font, all_groups[0][all_of[0][k]].font);
        }
        if (split) {
            for (j = 0; j < count; j++) {
                for (i = 0; i < LOCALE_COUNT && seen[j][i] == all_of[i][k]; i++) {
                }
                if (i == LOCALE_COUNT) {
                    break;
                }
            }
            split = j == count && count < COUNT(seen);
            for (i = 0; split && i < LOCALE_COUNT; i++) {
                seen[count][i] = all_of[i][k];
            }
            count += split;
        }
        if (split || (k % 256 == 0x40 && k < 0x40000u)) {
            samples[sample_count++] = k;
        }
    }
    line("splitting", count);
}
static BOOL WINAPI classed(const WCHAR *name, DWORD flags, DWORD extra) {
    static void *found[4096];
    DWORD i, k;
    (void)flags;
    (void)extra;
    locale_total++;
    source_locale = name;
    for (k = 0; k < sample_count; k++) {
        covered(put_unit(0, samples[k]), &found[k]);
    }
    for (i = 0; i < LOCALE_COUNT; i++) {
        for (k = 0; k < sample_count && alike(found[k], all_groups[i][all_of[i][samples[k]]].font); k++) {
        }
        if (k == sample_count) {
            break;
        }
    }
    for (k = 0; k < sample_count; k++) {
        if (found[k] != NULL) {
            release(found[k]);
        }
    }
    if (i != 0) {
        add_wide(name);
        add_field(" class ", i);
        flush();
    }
    return 1;
}
/* 機械に無い地域と、大文字小文字の違う地域。 */
static const char *const OTHERS[] = {"ja-jp", "JA", "ja-us", "jav", "ko-kr", "ko-us", "KO", "zh", "zh-cn", "zh-us", "zh-hans", "zh-hans-us", "zh-hant", "zh-hant-us", "zh-hant-hk", "zh-hk", "zh-HK-x", "zh-tw", "zh-mo", "zh-sg", "en-JP", "x-ja"};
static WCHAR wide_name[32];

void entry(void) {
    static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
    static const WCHAR NEUTRAL[] = {'j', 'a', 0};
    static const WCHAR FRENCH[] = {'f', 'r', '-', 'F', 'R', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR SIMPLIFIED[] = {'z', 'h', '-', 'C', 'N', 0};
    static const WCHAR TRADITIONAL[] = {'z', 'h', '-', 'T', 'W', 0};
    static const WCHAR KOREAN[] = {'k', 'o', '-', 'K', 'R', 0};
    static const WCHAR HONG_KONG[] = {'z', 'h', '-', 'H', 'K', 0};
    static const WCHAR *const LOCALES[LOCALE_COUNT] = {ENGLISH, JAPANESE, NEUTRAL, FRENCH, EMPTY, SIMPLIFIED, TRADITIONAL, KOREAN, HONG_KONG};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfallmap");
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    source_text = units;
    for (i = 0; i < LOCALE_COUNT; i++) {
        DWORD as;
        source_locale = LOCALES[i];
        group_count = 0;
        groups_of = all_of[i];
        groups = all_groups[i];
        for (k = 0; k < END; k++) {
            groups_of[k] = (unsigned short)group_of(k);
        }
        as = same_as(i);
        add_wide(LOCALES[i]);
        add_field(" as ", as);
        flush();
        if (as == i) {
            shown(LOCALES[i]);
        }
    }
    sampled();
    EnumSystemLocalesEx((void *)classed, 0, 0, NULL);
    line("locales", locale_total);
    lacking();
    for (i = 0; i < COUNT(OTHERS); i++) {
        for (k = 0; OTHERS[i][k] != 0; k++) {
            wide_name[k] = (WCHAR)OTHERS[i][k];
        }
        wide_name[k] = 0;
        classed(wide_name, 0, 0);
    }
    line("scales", scales);
    line("wrong", wrong);
    put("dwfallmap: done\r\n");
    ExitProcess(42);
}
