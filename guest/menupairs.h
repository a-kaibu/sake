/*
 * メニューの行の文字の組の幅を問う guest/menupairs.c・guest/menukanji.c の共通の部分。機械の ANSI コードページの文字を集め、
 * WM_UAHMEASUREMENUITEM の語 12 (文字の幅) を読んで、一文字ずつの幅と、並べた名前の幅と和との差を計る。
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
/* 一つのメニューに一文字ずつの名前を並べる数。 */
#define ALONE 700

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

/* list の文字だけの名前の幅を list_widths へ書く。Windows は一つのメニューの全ての項目を並べられるとは限らない (808 では 1168 個で
 * 止まった) ので、ALONE 個ずつ計る。 */
static void alone(const unsigned short *list, DWORD *list_widths, DWORD length) {
    DWORD first;
    for (first = 0; first < length; first += ALONE) {
        HMENU menu = seed();
        DWORD some = length - first < ALONE ? length - first : ALONE;
        DWORD i;
        for (i = 0; i < some; i++) {
            *add(buffer, list[first + i]) = 0;
            AppendMenuA(menu, 0, 100 + i, buffer);
        }
        measure(menu, some + 1);
        for (i = 0; i < some; i++) {
            list_widths[first + i] = widths[i + 1];
        }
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

/* 文字を集め、漢字でない文字を一文字ずつ計る。 */
static void prepare(const char *title) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(title);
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
}
