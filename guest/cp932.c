/*
 * コードページ 932 (日本語の Shift_JIS、Windows の CP932) の縦断シナリオ: 変換の表の全体と、変換の
 * 関数の約束 (大きさを問う、足りない入れ物、終わりの 0、不正な列、知らないフラグとコードページ) を書く。
 *
 * - cpinfo: GetCPInfo(932) の MaxCharSize・DefaultChar・LeadByte。
 * - lead.XX: IsDBCSLeadByteEx(932, b) を 64 バイトずつ (0 か 1)。
 * - single.XX: 先頭のバイトでない 1 バイトを、MB_ERR_INVALID_CHARS 付きで変換した UTF-16 (16 個ずつ。
 *   変換できなければ ----)。
 * - dbcs.LL: 先頭のバイト LL と続きのバイト 00..FF の 2 バイトを、MB_ERR_INVALID_CHARS 付きで変換した
 *   UTF-16 (1 文字にならなければ ----)。
 * - loose.LL: 同じ 2 バイトをフラグ無しで変換した結果のうち、dbcs で ---- だったもの (続きのバイト:
 *   文字の列)。
 * - alone.LL: 先頭のバイトだけの 1 バイトの列を、フラグ付きとフラグ無しで変換した結果。
 * - enc.UUUU: UTF-16 の一文字 (0000..FFFF) を WideCharToMultiByte(932, 0) で変換した結果が、dbcs・single
 *   の表を逆に引いたものと違うか、既定の文字を使ったときだけ。WC_NO_BEST_FIT_CHARS の結果も並べる。
 *   表に無く、どちらのフラグでも既定の文字 ('?') 一つになる文字は書かない。
 * - seq.*: 3 バイト以上の列 (変換できない組の後を、どこから読み直すか)。フラグ無しとフラグ付き。
 * - api.*: 関数の約束。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#define CP 932u
#define MB_ERR_INVALID_CHARS 0x8u
#define WC_NO_BEST_FIT_CHARS 0x400u

typedef unsigned short WCHAR;

typedef struct {
    DWORD max_char_size;
    unsigned char default_char[2];
    unsigned char lead_byte[12];
} CPINFO;

IMPORT int WINAPI MultiByteToWideChar(DWORD cp, DWORD flags, const char *text, int len, WCHAR *wide, int wide_len);
IMPORT int WINAPI WideCharToMultiByte(DWORD cp, DWORD flags, const WCHAR *wide, int wide_len, char *text, int len,
                                      const char *default_char, BOOL *used_default);
IMPORT BOOL WINAPI IsDBCSLeadByteEx(DWORD cp, unsigned char byte);
IMPORT BOOL WINAPI GetCPInfo(DWORD cp, CPINFO *info);

static const char HEX[] = "0123456789abcdef";

/* 書きかけの行。 */
static char row[8192];
static DWORD at;

static void add(const char *text) {
    while (*text != 0 && at < sizeof(row) - 3) {
        row[at++] = *text++;
    }
}

static void add_hex(DWORD value, int digits) {
    int i;
    for (i = digits - 1; i >= 0 && at < sizeof(row) - 3; i--) {
        row[at++] = HEX[(value >> (4 * i)) & 0xFu];
    }
}

static void end_row(void) {
    row[at++] = '\r';
    row[at++] = '\n';
    row[at] = 0;
    put(row);
    at = 0;
}

/* フラグ付きで 1 文字になったものの逆引き (UTF-16 → バイト列。0 なら無い)。 */
static DWORD reverse[0x10000];

/* 変換した UTF-16 の列を書く (`,` 区切り)。0 なら "e" とエラーコード。 */
static void add_wide(int count, const WCHAR *wide) {
    int i;
    if (count <= 0) {
        add("e");
        add_hex(GetLastError(), 4);
        return;
    }
    for (i = 0; i < count; i++) {
        if (i > 0) {
            add(",");
        }
        add_hex(wide[i], 4);
    }
}

static void cpinfo(void) {
    CPINFO info;
    int i;
    BOOL ok = GetCPInfo(CP, &info);
    add("cpinfo=");
    add_hex((DWORD)ok, 1);
    add(" max=");
    add_hex(info.max_char_size, 1);
    add(" default=");
    add_hex(info.default_char[0], 2);
    add_hex(info.default_char[1], 2);
    add(" lead=");
    for (i = 0; i < 12; i++) {
        add_hex(info.lead_byte[i], 2);
    }
    end_row();
}

static void leads(void) {
    DWORD b;
    for (b = 0; b < 256; b++) {
        if (b % 64 == 0) {
            add("lead.");
            add_hex(b, 2);
            add("=");
        }
        add(IsDBCSLeadByteEx(CP, (unsigned char)b) ? "1" : "0");
        if (b % 64 == 63) {
            end_row();
        }
    }
}

static void singles(void) {
    DWORD b;
    for (b = 0; b < 256; b++) {
        char text[1];
        WCHAR wide[4];
        int count;
        if (b % 16 == 0) {
            add("single.");
            add_hex(b, 2);
            add("=");
        }
        add(b % 16 == 0 ? "" : " ");
        text[0] = (char)b;
        if (IsDBCSLeadByteEx(CP, (unsigned char)b)) {
            add("lead");
        } else {
            SetLastError(0);
            count = MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, text, 1, wide, 4);
            if (count == 1) {
                add_hex(wide[0], 4);
                if (reverse[wide[0]] == 0) {
                    reverse[wide[0]] = b | 0x10000u;
                }
            } else {
                add("----");
            }
        }
        if (b % 16 == 15) {
            end_row();
        }
    }
    /* 変換できない 1 バイトを、フラグ無しで変換した結果。 */
    add("single.loose=");
    for (b = 0; b < 256; b++) {
        char text[1];
        WCHAR wide[4];
        int count;
        text[0] = (char)b;
        if (IsDBCSLeadByteEx(CP, (unsigned char)b) || MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, text, 1, wide, 4) == 1) {
            continue;
        }
        SetLastError(0);
        count = MultiByteToWideChar(CP, 0, text, 1, wide, 4);
        add(" ");
        add_hex(b, 2);
        add(":");
        add_wide(count, wide);
    }
    end_row();
}

static void pairs(void) {
    DWORD lead;
    for (lead = 0; lead < 256; lead++) {
        DWORD trail;
        char alone[1];
        WCHAR wide[4];
        if (!IsDBCSLeadByteEx(CP, (unsigned char)lead)) {
            continue;
        }
        add("dbcs.");
        add_hex(lead, 2);
        add("=");
        for (trail = 0; trail < 256; trail++) {
            char text[2];
            int count;
            text[0] = (char)lead;
            text[1] = (char)trail;
            add(trail == 0 ? "" : " ");
            SetLastError(0);
            count = MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, text, 2, wide, 4);
            if (count == 1) {
                add_hex(wide[0], 4);
                if (reverse[wide[0]] == 0) {
                    reverse[wide[0]] = (lead << 8) | trail;
                }
            } else {
                add("----");
            }
        }
        end_row();
        add("loose.");
        add_hex(lead, 2);
        add("=");
        for (trail = 0; trail < 256; trail++) {
            char text[2];
            int count;
            text[0] = (char)lead;
            text[1] = (char)trail;
            if (MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, text, 2, wide, 4) == 1) {
                continue;
            }
            SetLastError(0);
            count = MultiByteToWideChar(CP, 0, text, 2, wide, 4);
            add(" ");
            add_hex(trail, 2);
            add(":");
            add_wide(count, wide);
        }
        end_row();
        alone[0] = (char)lead;
        add("alone.");
        add_hex(lead, 2);
        add("=");
        SetLastError(0);
        add_wide(MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, alone, 1, wide, 4), wide);
        add(" ");
        SetLastError(0);
        add_wide(MultiByteToWideChar(CP, 0, alone, 1, wide, 4), wide);
        end_row();
    }
}

/* WideCharToMultiByte の一つの結果を書く: バイト列か e エラーコード、既定の文字を使ったか。 */
static void add_encoded(int count, const unsigned char *text, BOOL used) {
    int i;
    if (count <= 0) {
        add("e");
        add_hex(GetLastError(), 4);
        return;
    }
    for (i = 0; i < count; i++) {
        add_hex(text[i], 2);
    }
    add(used ? "!" : "");
}

static void encodes(void) {
    DWORD unit;
    for (unit = 0; unit < 0x10000u; unit++) {
        WCHAR wide[1];
        unsigned char text[4];
        unsigned char strict[4];
        BOOL used = 0;
        BOOL strict_used = 0;
        int count;
        int strict_count;
        DWORD expected = reverse[unit];
        DWORD got;
        wide[0] = (WCHAR)unit;
        SetLastError(0);
        count = WideCharToMultiByte(CP, 0, wide, 1, (char *)text, 4, NULL, &used);
        SetLastError(0);
        strict_count = WideCharToMultiByte(CP, WC_NO_BEST_FIT_CHARS, wide, 1, (char *)strict, 4, NULL, &strict_used);
        got = count == 1 ? (text[0] | 0x10000u) : count == 2 ? ((DWORD)text[0] << 8 | text[1]) : 0;
        if (!used && !strict_used && expected != 0 && got == expected && strict_count == count &&
            (count < 1 || strict[0] == text[0]) && (count < 2 || strict[1] == text[1])) {
            continue;
        }
        /* 表に無く、どちらのフラグでも既定の文字 ('?') 一つになるものは書かない (書いた行と表から分かる)。 */
        if (expected == 0 && count == 1 && strict_count == 1 && text[0] == 0x3f && strict[0] == 0x3f && used && strict_used) {
            continue;
        }
        add("enc.");
        add_hex(unit, 4);
        add("=");
        add_encoded(count, text, used);
        add(" ");
        add_encoded(strict_count, strict, strict_used);
        end_row();
    }
}

/* api.<名前>=<返した値> <最後のエラーコード> <書いた内容> */
static void api_wide(const char *name, int result, const WCHAR *wide, int shown) {
    DWORD error = GetLastError();
    int i;
    add("api.");
    add(name);
    add("=");
    add_hex((DWORD)result, 8);
    add(" ");
    add_hex(error, 4);
    for (i = 0; i < shown; i++) {
        add(i == 0 ? " " : ",");
        add_hex(wide[i], 4);
    }
    end_row();
}

/* used は呼んだ後に読む (引数の値で渡すと、呼ぶ前に読まれることがある)。NULL なら used=none。 */
static void api_text(const char *name, int result, const unsigned char *text, int shown, const BOOL *used) {
    DWORD error = GetLastError();
    int i;
    add("api.");
    add(name);
    add("=");
    add_hex((DWORD)result, 8);
    add(" ");
    add_hex(error, 4);
    if (used == NULL) {
        add(" used=none");
    } else {
        add(" used=");
        add_hex((DWORD)*used, 8);
    }
    for (i = 0; i < shown; i++) {
        add(i == 0 ? " " : ",");
        add_hex(text[i], 2);
    }
    end_row();
}

static void contracts(void) {
    /* 「日本語ABC」と終わりの 0。 */
    static const char sjis[] = "\x93\xfa\x96\x7b\x8c\xea" "ABC";
    static const WCHAR unicode[] = {0x65e5, 0x672c, 0x8a9e, 0x0041, 0x0042, 0x0043, 0};
    static const WCHAR odd[] = {0x0041, 0xd800, 0x0042, 0xdc00, 0x00e9, 0x2161, 0};
    WCHAR wide[16];
    unsigned char text[32];
    BOOL used;
    int i;

    for (i = 0; i < 16; i++) {
        wide[i] = 0xAAAA;
    }
    SetLastError(0);
    api_wide("mb.size", MultiByteToWideChar(CP, 0, sjis, -1, NULL, 0), wide, 0);
    SetLastError(0);
    api_wide("mb.size_counted", MultiByteToWideChar(CP, 0, sjis, 6, NULL, 0), wide, 0);
    SetLastError(0);
    api_wide("mb.whole", MultiByteToWideChar(CP, 0, sjis, -1, wide, 16), wide, 8);
    for (i = 0; i < 16; i++) {
        wide[i] = 0xAAAA;
    }
    SetLastError(0);
    api_wide("mb.short", MultiByteToWideChar(CP, 0, sjis, -1, wide, 3), wide, 5);
    for (i = 0; i < 16; i++) {
        wide[i] = 0xAAAA;
    }
    SetLastError(0);
    api_wide("mb.counted", MultiByteToWideChar(CP, 0, sjis, 7, wide, 16), wide, 5);
    SetLastError(0);
    api_wide("mb.split_pair", MultiByteToWideChar(CP, 0, sjis, 5, wide, 16), wide, 3);
    SetLastError(0);
    api_wide("mb.split_pair_strict", MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, sjis, 5, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.zero_length", MultiByteToWideChar(CP, 0, sjis, 0, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.null_text", MultiByteToWideChar(CP, 0, NULL, 3, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.negative_out", MultiByteToWideChar(CP, 0, sjis, -1, wide, -1), wide, 0);
    SetLastError(0);
    api_wide("mb.bad_flags", MultiByteToWideChar(CP, 0x100, sjis, -1, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.bad_code_page", MultiByteToWideChar(12345, 0, sjis, -1, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.null_out", MultiByteToWideChar(CP, 0, sjis, -1, NULL, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.flags_and_page", MultiByteToWideChar(12345, 0x100, sjis, -1, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.flags_and_zero", MultiByteToWideChar(CP, 0x100, sjis, 0, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.page_and_zero", MultiByteToWideChar(12345, 0, sjis, 0, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.null_and_zero", MultiByteToWideChar(CP, 0, NULL, 0, wide, 16), wide, 0);
    SetLastError(0);
    api_wide("mb.null_and_flags", MultiByteToWideChar(CP, 0x100, NULL, 3, wide, 16), wide, 0);
    /* 変換できない列の前の文字を書くか、足りない入れ物とどちらが先か、大きさを問うときはどうか。 */
    {
        static const char broken[] = "AB\x81";
        for (i = 0; i < 16; i++) {
            wide[i] = 0xAAAA;
        }
        SetLastError(0);
        api_wide("mb.strict_partial", MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, broken, 3, wide, 16), wide, 3);
        for (i = 0; i < 16; i++) {
            wide[i] = 0xAAAA;
        }
        SetLastError(0);
        api_wide("mb.strict_and_short", MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, broken, 3, wide, 1), wide, 2);
        for (i = 0; i < 16; i++) {
            wide[i] = 0xAAAA;
        }
        SetLastError(0);
        api_wide("mb.full_then_invalid", MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, broken + 1, 2, wide, 1), wide, 2);
        /* MB_COMPOSITE で二つに分かれる文字 (が) が、入れ物の境目にかかるとき。 */
        {
            static const char ga[] = "A\x82\xaa";
            for (i = 0; i < 16; i++) {
                wide[i] = 0xAAAA;
            }
            SetLastError(0);
            api_wide("mb.composite_split", MultiByteToWideChar(CP, 0x2, ga, 3, wide, 2), wide, 3);
            SetLastError(0);
            api_wide("mb.composite_size", MultiByteToWideChar(CP, 0x2, ga, 3, NULL, 0), wide, 0);
        }
        SetLastError(0);
        api_wide("mb.strict_size", MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, broken, 3, NULL, 0), wide, 0);
        SetLastError(0);
        api_wide("mb.loose_size", MultiByteToWideChar(CP, 0, broken, 3, NULL, 0), wide, 0);
    }

    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.size", WideCharToMultiByte(CP, 0, unicode, -1, NULL, 0, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.whole", WideCharToMultiByte(CP, 0, unicode, -1, (char *)text, 32, NULL, &used), text, 10, &used);
    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.short", WideCharToMultiByte(CP, 0, unicode, -1, (char *)text, 3, NULL, &used), text, 5, &used);
    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.odd", WideCharToMultiByte(CP, 0, odd, -1, (char *)text, 32, NULL, &used), text, 12, &used);
    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.odd_default", WideCharToMultiByte(CP, 0, odd, -1, (char *)text, 32, "#", &used), text, 12, &used);
    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.odd_no_best_fit", WideCharToMultiByte(CP, WC_NO_BEST_FIT_CHARS, odd, -1, (char *)text, 32, NULL, &used),
             text, 12, &used);
    {
        static const WCHAR pair[] = {0x0041, 0xd83d, 0xde00, 0x0042, 0};
        for (i = 0; i < 32; i++) {
            text[i] = 0xAA;
        }
        used = 7;
        SetLastError(0);
        api_text("wc.surrogate_pair", WideCharToMultiByte(CP, 0, pair, -1, (char *)text, 32, NULL, &used), text, 8, &used);
    }
    SetLastError(0);
    api_text("wc.zero_length", WideCharToMultiByte(CP, 0, unicode, 0, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.null_wide", WideCharToMultiByte(CP, 0, NULL, 3, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.bad_flags", WideCharToMultiByte(CP, 0x8, unicode, -1, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.bad_code_page", WideCharToMultiByte(12345, 0, unicode, -1, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.null_out", WideCharToMultiByte(CP, 0, unicode, -1, NULL, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.flags_and_page", WideCharToMultiByte(12345, 0x8, unicode, -1, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.flags_and_zero", WideCharToMultiByte(CP, 0x8, unicode, 0, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.page_and_zero", WideCharToMultiByte(12345, 0, unicode, 0, (char *)text, 32, NULL, NULL), text, 0, NULL);
    SetLastError(0);
    api_text("wc.null_and_zero", WideCharToMultiByte(CP, 0, NULL, 0, (char *)text, 32, NULL, NULL), text, 0, NULL);
    /* 大きさを問うときの used、足りない入れ物の used、長い既定の文字。先頭のバイトで始まる既定の文字は
     * 書かない (Windows 実機は返す長さに 2 バイトずつ数え、入れ物には 1 バイトずつしか残さない。sake は
     * 扱わない)。 */
    used = 7;
    SetLastError(0);
    api_text("wc.size_used", WideCharToMultiByte(CP, 0, odd, -1, NULL, 0, NULL, &used), text, 0, &used);
    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.short_used", WideCharToMultiByte(CP, 0, odd, -1, (char *)text, 3, NULL, &used), text, 5, &used);
    /* 入れ物が足りずに止まったとき、used は止まるまでに既定の文字を使ったかだけを言うか。 */
    {
        static const WCHAR later[] = {0x0041, 0x0042, 0x0043, 0xd800, 0};
        static const WCHAR next[] = {0x0041, 0xd800, 0};
        for (i = 0; i < 32; i++) {
            text[i] = 0xAA;
        }
        used = 7;
        SetLastError(0);
        api_text("wc.short_before_default", WideCharToMultiByte(CP, 0, later, -1, (char *)text, 1, NULL, &used), text, 3, &used);
        for (i = 0; i < 32; i++) {
            text[i] = 0xAA;
        }
        used = 7;
        SetLastError(0);
        api_text("wc.short_at_default", WideCharToMultiByte(CP, 0, next, -1, (char *)text, 1, NULL, &used), text, 3, &used);
    }
    for (i = 0; i < 32; i++) {
        text[i] = 0xAA;
    }
    used = 7;
    SetLastError(0);
    api_text("wc.default_long", WideCharToMultiByte(CP, 0, odd, -1, (char *)text, 32, "#$", &used), text, 12, &used);
    {
        static const WCHAR pair[] = {0x0041, 0xd83d, 0xde00, 0x0042, 0};
        SetLastError(0);
        api_text("wc.surrogate_size", WideCharToMultiByte(CP, 0, pair, -1, NULL, 0, NULL, NULL), text, 0, NULL);
    }
    /* フラグの一つずつ。 */
    {
        static const DWORD MB_FLAGS[] = {0x1, 0x2, 0x4, 0x9, 0x10, 0x20, 0x40, 0x80, 0x100, 0x80000000u};
        static const DWORD WC_FLAGS[] = {0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x480, 0x800, 0x80000000u};
        for (i = 0; i < (int)(sizeof(MB_FLAGS) / sizeof(MB_FLAGS[0])); i++) {
            add("api.mb.flags.");
            add_hex(MB_FLAGS[i], 8);
            add("=");
            SetLastError(0);
            add_wide(MultiByteToWideChar(CP, MB_FLAGS[i], sjis, -1, wide, 16), wide);
            end_row();
        }
        for (i = 0; i < (int)(sizeof(WC_FLAGS) / sizeof(WC_FLAGS[0])); i++) {
            int count;
            add("api.wc.flags.");
            add_hex(WC_FLAGS[i], 8);
            add("=");
            used = 7;
            SetLastError(0);
            count = WideCharToMultiByte(CP, WC_FLAGS[i], odd, -1, (char *)text, 32, NULL, &used);
            if (count <= 0) {
                add("e");
                add_hex(GetLastError(), 4);
            } else {
                add_encoded(count, text, 0);
                add(" used=");
                add_hex((DWORD)used, 8);
            }
            end_row();
        }
    }
    /* 他のコードページの有無と CPINFO。既定のコードページの名前 (CP_ACP など) は機械の設定で変わるので書かない。
     * 50220 (ISO-2022-JP) の GetCPInfo は Windows 実機で 2 分の制限の中に戻らなかった (CI の
     * windows-2025) ので書かない。 */
    {
        static const DWORD PAGES[] = {42, 437, 850, 936, 949, 950, 1252, 12345, 20932, 65001};
        for (i = 0; i < (int)(sizeof(PAGES) / sizeof(PAGES[0])); i++) {
            CPINFO info;
            BOOL ok;
            int j;
            for (j = 0; j < 12; j++) {
                info.lead_byte[j] = 0xAA;
            }
            info.max_char_size = 0xAAAAAAAAu;
            info.default_char[0] = 0xAA;
            info.default_char[1] = 0xAA;
            add("api.page.");
            add_hex(PAGES[i], 4);
            add("=");
            SetLastError(0);
            ok = GetCPInfo(PAGES[i], &info);
            add_hex((DWORD)ok, 1);
            add(" ");
            add_hex(GetLastError(), 4);
            if (ok) {
                add(" max=");
                add_hex(info.max_char_size, 8);
                add(" default=");
                add_hex(info.default_char[0], 2);
                add_hex(info.default_char[1], 2);
                add(" lead=");
                for (j = 0; j < 12; j++) {
                    add_hex(info.lead_byte[j], 2);
                }
            }
            end_row();
        }
    }
    SetLastError(0);
    api_wide("lead.bad_code_page", IsDBCSLeadByteEx(12345, 0x81), wide, 0);
    {
        CPINFO info;
        SetLastError(0);
        api_wide("cpinfo.bad_code_page", GetCPInfo(12345, &info), wide, 0);
    }
}

/* 受け付けるフラグが、1 バイトと 2 バイトの全ての列、UTF-16 の全ての一文字で、どのフラグの無い変換と違うか。
 * 違うものだけを書く (flag.mb.<フラグ>.<列>・flag.wc.<フラグ>.<文字>)。 */
static void flag_effects(void) {
    static const DWORD MB_FLAGS[] = {0x1, 0x2, 0x4, 0x9, 0xa, 0xc};
    static const DWORD WC_FLAGS[][2] = {{0x200, 0}, {0x600, 0x400}};
    int f;
    for (f = 0; f < (int)(sizeof(MB_FLAGS) / sizeof(MB_FLAGS[0])); f++) {
        DWORD flags = MB_FLAGS[f];
        DWORD base = flags & MB_ERR_INVALID_CHARS;
        DWORD code;
        for (code = 0; code < 0x10000u; code++) {
            char text[2];
            WCHAR plain[4];
            WCHAR flagged[4];
            int len = code < 0x100u ? 1 : 2;
            int plain_count;
            int flagged_count;
            DWORD plain_error;
            DWORD flagged_error;
            int i;
            int same;
            if (len == 1) {
                text[0] = (char)code;
            } else {
                if (!IsDBCSLeadByteEx(CP, (unsigned char)(code >> 8))) {
                    continue;
                }
                text[0] = (char)(code >> 8);
                text[1] = (char)code;
            }
            SetLastError(0);
            plain_count = MultiByteToWideChar(CP, base, text, len, plain, 4);
            plain_error = GetLastError();
            SetLastError(0);
            flagged_count = MultiByteToWideChar(CP, flags, text, len, flagged, 4);
            flagged_error = GetLastError();
            same = plain_count == flagged_count && plain_error == flagged_error;
            for (i = 0; same && i < plain_count; i++) {
                same = plain[i] == flagged[i];
            }
            if (same) {
                continue;
            }
            add("flag.mb.");
            add_hex(flags, 2);
            add(".");
            add_hex(code, len * 2);
            add("=");
            add_wide(flagged_count, flagged);
            end_row();
        }
    }
    for (f = 0; f < (int)(sizeof(WC_FLAGS) / sizeof(WC_FLAGS[0])); f++) {
        DWORD unit;
        for (unit = 0; unit < 0x10000u; unit++) {
            WCHAR wide[1];
            unsigned char plain[4];
            unsigned char flagged[4];
            BOOL plain_used = 0;
            BOOL flagged_used = 0;
            int plain_count;
            int flagged_count;
            int i;
            int same;
            wide[0] = (WCHAR)unit;
            SetLastError(0);
            plain_count = WideCharToMultiByte(CP, WC_FLAGS[f][1], wide, 1, (char *)plain, 4, NULL, &plain_used);
            SetLastError(0);
            flagged_count = WideCharToMultiByte(CP, WC_FLAGS[f][0], wide, 1, (char *)flagged, 4, NULL, &flagged_used);
            same = plain_count == flagged_count && plain_used == flagged_used;
            for (i = 0; same && i < plain_count; i++) {
                same = plain[i] == flagged[i];
            }
            if (same) {
                continue;
            }
            add("flag.wc.");
            add_hex(WC_FLAGS[f][0], 3);
            add(".");
            add_hex(unit, 4);
            add("=");
            add_encoded(flagged_count, flagged, flagged_used);
            end_row();
        }
    }
}

/* 3 バイト以上の列: 変換できない組の後のバイトを、どこから読み直すか。 */
static void sequences(void) {
    static const char *const SEQUENCES[] = {
        "\x81\x00\x41", "\x81\x7f\x41", "\x81\x81\x40", "\x81\x81\x41\x42", "\x81\xfd\x41", "\x81\x20\x81\x40",
        "\x41\xa0\x42", "\x41\xfd\xfe\xff\x42", "\x80\x81\x40", "\x85\x40\x41", "\xeb\x40\x41", "\xa0\x81",
    };
    static const int LENGTHS[] = {3, 3, 3, 4, 3, 4, 3, 5, 3, 3, 3, 2};
    int i;
    for (i = 0; i < (int)(sizeof(LENGTHS) / sizeof(LENGTHS[0])); i++) {
        WCHAR wide[8];
        int j;
        add("seq.");
        for (j = 0; j < LENGTHS[i]; j++) {
            add_hex((unsigned char)SEQUENCES[i][j], 2);
        }
        add("=");
        SetLastError(0);
        add_wide(MultiByteToWideChar(CP, 0, SEQUENCES[i], LENGTHS[i], wide, 8), wide);
        add(" ");
        SetLastError(0);
        add_wide(MultiByteToWideChar(CP, MB_ERR_INVALID_CHARS, SEQUENCES[i], LENGTHS[i], wide, 8), wide);
        end_row();
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cpinfo();
    leads();
    singles();
    pairs();
    encodes();
    flag_effects();
    sequences();
    contracts();
    ExitProcess(42);
}
