/*
 * 書体の代わりを探す決まりの表: 地域ごとに、もとの家族を渡さない MapCharacters が U+0000 から U+323AF の一文字ずつに選ぶ書体。
 *
 * - <地域> group: 続けて渡すと一度に覆われる文字の組と、選ばれた書体 (無ければ none)。組の文字の範囲を次の行から並べる。
 * - <地域> differs: 初めの地域 (en-us) と、組の番号か書体の違う文字の数。
 * - scales: 倍率が 1 でなかった文字の数。wrong: 失敗を答えたか、一文字を覆わなかった数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

#define END 0x323B0u
typedef struct {
    void *font;
    DWORD first;
} Group;
static void *fallback;
static unsigned short groups_of[END], english_of[END];
static Group groups[1024], english[1024];
static DWORD group_count, scales, wrong;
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
static BOOL alike(void *a, void *b) {
    static const DWORD SLOTS[] = {4, 5, 6, 10};
    static WCHAR names[2][64];
    void *fonts[2];
    DWORD i;
    if (a == NULL || b == NULL) {
        return a == b;
    }
    fonts[0] = a;
    fonts[1] = b;
    for (i = 0; i < COUNT(SLOTS); i++) {
        if (SLOT(a, SLOTS[i], GETFN)(a) != SLOT(b, SLOTS[i], GETFN)(b)) {
            return 0;
        }
    }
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
static void shown(const WCHAR *locale) {
    DWORD i, k;
    for (i = 0; i < group_count; i++) {
        DWORD first = END, on_line = 0;
        add_wide(locale);
        add_field(" group ", i);
        add(" ");
        add_font(groups[i].font);
        flush();
        for (k = 0; k <= END; k++) {
            BOOL inside = k < END && groups_of[k] == i;
            if (inside && first == END) {
                first = k;
            } else if (!inside && first != END) {
                add(on_line == 0 ? " " : ",");
                add_hex(first, 4 + (first > 0xFFFFu));
                if (first != k - 1) {
                    add("-");
                    add_hex(k - 1, 4 + (k - 1 > 0xFFFFu));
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
}
static DWORD differing(void) {
    DWORD k, count = 0;
    for (k = 0; k < END; k++) {
        count += groups_of[k] != english_of[k] || (groups[groups_of[k]].first == k && !alike(groups[groups_of[k]].font, english[english_of[k]].font));
    }
    return count;
}

void entry(void) {
    static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
    static const WCHAR NEUTRAL[] = {'j', 'a', 0};
    static const WCHAR FRENCH[] = {'f', 'r', '-', 'F', 'R', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR WRONG[] = {'!', '!', 0};
    static const WCHAR SIMPLIFIED[] = {'z', 'h', '-', 'C', 'N', 0};
    static const WCHAR TRADITIONAL[] = {'z', 'h', '-', 'T', 'W', 0};
    static const WCHAR KOREAN[] = {'k', 'o', '-', 'K', 'R', 0};
    static const WCHAR *const LOCALES[] = {ENGLISH, JAPANESE, NEUTRAL, FRENCH, EMPTY, WRONG, SIMPLIFIED, TRADITIONAL, KOREAN};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfallmap");
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    source_text = units;
    for (i = 0; i < COUNT(LOCALES); i++) {
        source_locale = LOCALES[i];
        group_count = 0;
        for (k = 0; k < END; k++) {
            groups_of[k] = (unsigned short)group_of(k);
        }
        if (i < 2) {
            shown(LOCALES[i]);
        }
        add_wide(LOCALES[i]);
        if (i == 0) {
            for (k = 0; k < END; k++) {
                ((volatile unsigned short *)english_of)[k] = groups_of[k];
            }
            for (k = 0; k < group_count; k++) {
                english[k].font = groups[k].font;
                english[k].first = groups[k].first;
            }
        }
        line(" differs", differing());
    }
    line("scales", scales);
    line("wrong", wrong);
    put("dwfallmap: done\r\n");
    ExitProcess(42);
}
