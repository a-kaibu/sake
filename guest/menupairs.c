/*
 * メニューの行の文字の組の幅を問うゲスト。隣り合う文字の幅が一文字ずつの幅の和と違う組 (字詰め。日本語版 Windows の Yu Gothic UI
 * では "Te" が 1 ピクセル狭い) を、機械の ANSI コードページの文字で探す。体験版 4025deebff58・2199ecb690a9 のメニューの行を並べる
 * のに要る。測り方は guest/menuchars.c と同じ (WM_UAHMEASUREMENUITEM の語 12)。
 *
 * - "ascii": 0x20 から 0x7E の一文字ずつの幅 "文字のバイト:幅"。
 * - "pair.XX" (XX は先の文字のバイト): 0x20 から 0x7E の組のうち、和と違うもの "続く文字のバイト:差"。& は && と書く。
 * - "long.XX" (932 だけ): 先の文字 a と漢字でない全ての文字 b (先頭のバイト 81-84・87 と半角のカタカナと 0x20 から 0x7E) を
 *   "a b a b' ... a" と RUN 個ずつ並べた名前のうち、幅が和と違うものの差の絶対値の合計。その後の "wide.XX" は、違ったときの組 "a b" の差。
 * - "kanji.XX" (932 だけ): 0x20 から 0x7E の文字と全ての漢字を同じように並べた幅が和と違うもの。"kanji.all" は漢字だけの並び。
 * - "text": 字詰めの組が続く名前と、間に下線の印 & のある名前の、幅と和との差。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT UINT WINAPI GetACP(void);
IMPORT int WINAPI MultiByteToWideChar(UINT page, DWORD flags, LPCSTR text, int length, unsigned short *wide, int room);

#define WS_NSCRIPTER 0x02CA0000u
#define WM_UAHMEASUREMENUITEM 0x0094u
#define MB_ERR_INVALID_CHARS 0x0008u
#define CHARS 1200
#define KANJI 7200
#define ASCII 95
/* どの文字でもない code。 */
#define NO_CODE 0
/* 一つの名前に並べる文字の数。 */
#define RUN 20

static DWORD widths[KANJI + 1];
static DWORD count;
static HINSTANCE instance;
/* 漢字でない文字と漢字。code は 1 バイトならそのバイト、2 バイトなら先頭のバイト * 256 + 続くバイト。 */
static unsigned short chars[CHARS];
static unsigned short kanji[KANJI];
static DWORD single[CHARS];
static DWORD kanji_widths[KANJI];
static DWORD sums[KANJI / RUN + 1];
static DWORD total;
static DWORD kanjis;
static char buffer[RUN * 4 + 8];

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_UAHMEASUREMENUITEM) {
        const DWORD *words = (const DWORD *)lparam;
        if (words[9] == count && count <= KANJI) {
            widths[count] = words[12];
            count++;
        }
    }
    return result;
}

/* 文字を一つ描く名前の続きを書く。& は && と書く。 */
static char *add(char *at, unsigned short code) {
    if (code > 0xFF) {
        *at++ = (char)(code >> 8);
    } else if (code == '&') {
        *at++ = '&';
    }
    *at++ = (char)code;
    return at;
}

static void put_code(unsigned short code) {
    static const char digits[] = "0123456789abcdef";
    char text[5];
    int i = 0;
    if (code > 0xFF) {
        text[i++] = digits[code >> 12];
        text[i++] = digits[(code >> 8) & 15];
    }
    text[i++] = digits[(code >> 4) & 15];
    text[i++] = digits[code & 15];
    text[i] = 0;
    put(text);
}

/* 差を "-3" か "+2" と書く。 */
static void put_signed(int value) {
    char text[12];
    int i = 11;
    DWORD left = value < 0 ? (DWORD)-value : (DWORD)value;
    text[i] = 0;
    do {
        text[--i] = (char)('0' + left % 10);
        left /= 10;
    } while (left != 0);
    text[--i] = value < 0 ? '-' : '+';
    put(text + i);
}

static HMENU seed(void) {
    return LoadMenuA(instance, "SAKESEED");
}

/* メニューの全ての項目を計る。widths[0] は資源の項目 "A"。 */
static void measure(HMENU menu, DWORD want) {
    HWND window;
    count = 0;
    window = CreateWindowExA(0, "SakePairs", "pairs", WS_NSCRIPTER, 0, 0, 640, 480, NULL, menu, instance, NULL);
    if (window == NULL || count != want) {
        line("measured.wrong", count);
    }
    DestroyWindow(window);
}

/* list の文字だけの名前の幅を list_widths へ書く。 */
static void alone(const unsigned short *list, DWORD *list_widths, DWORD length) {
    HMENU menu = seed();
    DWORD i;
    for (i = 0; i < length; i++) {
        *add(buffer, list[i]) = 0;
        AppendMenuA(menu, 0, 100 + i, buffer);
    }
    measure(menu, length + 1);
    for (i = 0; i < length; i++) {
        list_widths[i] = widths[i + 1];
    }
}

static void collect(void) {
    DWORD lead;
    DWORD byte;
    for (byte = 0x20; byte <= 0x7E; byte++) {
        chars[total++] = (unsigned short)byte;
    }
    if (GetACP() != 932) {
        return;
    }
    for (byte = 0xA1; byte <= 0xDF; byte++) {
        chars[total++] = (unsigned short)byte;
    }
    for (lead = 0x81; lead <= 0xFC; lead++) {
        if ((lead > 0x9F && lead < 0xE0) || (lead >= 0xF0 && lead <= 0xF9)) {
            continue;
        }
        for (byte = 0x40; byte <= 0xFC; byte++) {
            char text[2];
            unsigned short wide[4];
            unsigned short code = (unsigned short)(lead << 8 | byte);
            text[0] = (char)lead;
            text[1] = (char)byte;
            if (MultiByteToWideChar(932, MB_ERR_INVALID_CHARS, text, 2, wide, 4) != 1) {
                continue;
            }
            if (lead <= 0x84 || lead == 0x87) {
                chars[total++] = code;
            } else {
                kanji[kanjis++] = code;
            }
        }
    }
}

/* chars[first] と全ての chars[0..limit] の組を計り、和と違うものを書く。 */
static void pairs(const char *name, DWORD first, DWORD limit) {
    HMENU menu = seed();
    DWORD i;
    BOOL any = FALSE;
    for (i = 0; i < limit; i++) {
        *add(add(buffer, chars[first]), chars[i]) = 0;
        AppendMenuA(menu, 0, 100 + i, buffer);
    }
    measure(menu, limit + 1);
    for (i = 0; i < limit; i++) {
        int off = (int)widths[i + 1] - (int)(single[first] + single[i]);
        if (off != 0) {
            if (!any) {
                put(name);
                put_code(chars[first]);
                any = TRUE;
            }
            put(" ");
            put_code(chars[i]);
            put(":");
            put_signed(off);
        }
    }
    if (any) {
        put("\r\n");
    }
}

/* `text` 一つの項目の幅。 */
static DWORD width_of(const char *text) {
    HMENU menu = seed();
    AppendMenuA(menu, 0, 100, text);
    measure(menu, 2);
    return widths[1];
}

/*
 * between と list の文字を代わりばんこに RUN 個ずつ並べた名前の、幅と和との差の絶対値の合計。名前は between で始まり between で終わるので、
 * 両方の順の組が全て入る。between が NO_CODE なら list だけを並べ、次の名前は前の名前の最後の文字から始める。
 */
static int runs(unsigned short between, DWORD between_width, const unsigned short *list, const DWORD *list_widths, DWORD length) {
    HMENU menu = seed();
    DWORD items = 0;
    DWORD first;
    int off = 0;
    for (first = 0; first < length; first += RUN) {
        DWORD sum = 0;
        char *at = buffer;
        DWORD i;
        if (between != NO_CODE) {
            at = add(at, between);
            sum += between_width;
        } else if (first != 0) {
            at = add(at, list[first - 1]);
            sum += list_widths[first - 1];
        }
        for (i = first; i < length && i < first + RUN; i++) {
            at = add(at, list[i]);
            sum += list_widths[i];
            if (between != NO_CODE) {
                at = add(at, between);
                sum += between_width;
            }
        }
        *at = 0;
        AppendMenuA(menu, 0, 100 + items, buffer);
        sums[items++] = sum;
    }
    measure(menu, items + 1);
    for (first = 0; first < items; first++) {
        int one = (int)widths[first + 1] - (int)sums[first];
        off += one < 0 ? -one : one;
    }
    return off;
}

/* 差が 0 でなければ書く。 */
static BOOL report(const char *name, unsigned short code, int off) {
    if (off == 0) {
        return FALSE;
    }
    put(name);
    if (code != NO_CODE) {
        put_code(code);
    }
    put("=");
    put_signed(off);
    put("\r\n");
    return TRUE;
}

static DWORD single_of(unsigned char byte) {
    DWORD i;
    for (i = 0; i < total && chars[i] != byte; i++) {
    }
    return i < total ? single[i] : 0;
}

static const char *const texts[] = {
    "TeTeTeTeTe", "AVAVAVAVAV", "LTLTLTLTLT", "To. Ty, Yo", "WAVE", "Text", "T&ext", "&Text", "Te&xt", "A&V", "T&&e", "T e", "File", "&File", "Tools", "&Tools", "View", "&View",
};

void entry(void) {
    WNDCLASSA wc;
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menupairs: start\r\n");
    /* AppendMenuA の後の最初の GetSystemMetrics の準備は問わないので、先に済ませる。 */
    line("screen", GetSystemMetrics(0) != 0);
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakePairs";
    line("class", RegisterClassA(&wc) != 0);
    collect();
    line("chars", total);
    line("kanji", kanjis);
    alone(chars, single, total);
    put("ascii");
    for (i = 0; i < ASCII; i++) {
        put(" ");
        put_code(chars[i]);
        put(":");
        put_code((unsigned short)single[i]);
    }
    put("\r\n");
    for (i = 0; i < ASCII; i++) {
        pairs("pair.", i, ASCII);
    }
    for (i = 0; i < sizeof texts / sizeof texts[0]; i++) {
        DWORD width = width_of(texts[i]);
        DWORD sum = 0;
        const char *at;
        for (at = texts[i]; *at != 0; at++) {
            if (*at == '&' && *++at == 0) {
                break;
            }
            sum += single_of((unsigned char)*at);
        }
        put("text ");
        put(texts[i]);
        put(" width=");
        put_hex(width);
        put(" off=");
        put_signed((int)width - (int)sum);
        put("\r\n");
    }
    if (kanjis != 0) {
        alone(kanji, kanji_widths, kanjis);
        report("kanji.all", NO_CODE, runs(NO_CODE, 0, kanji, kanji_widths, kanjis));
        for (j = 0; j < ASCII; j++) {
            report("kanji.", chars[j], runs(chars[j], single[j], kanji, kanji_widths, kanjis));
        }
        for (j = 0; j < total; j++) {
            if (report("long.", chars[j], runs(chars[j], single[j], chars, single, total))) {
                pairs("wide.", j, total);
            }
        }
    }
    put("menupairs: end\r\n");
    ExitProcess(42);
}
