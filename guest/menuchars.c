/*
 * 日本語版 Windows (ANSI のコードページ 932) のメニューの行の文字の幅を、932 の全ての文字で問うゲスト。体験版 4025deebff58
 * (「システム」「設定」など) と 2199ecb690a9 の日本語のメニューの行を並べるのに要る。
 *
 * 資源のメニュー (guest/menuchars.rc、項目は "A" 一つ) に AppendMenuA で文字の項目を足し、そのメニューの隠れたウィンドウを
 * 作る間に届く WM_UAHMEASUREMENUITEM を既定の処理に渡した後の、項目の幅 (語 3)・高さ (語 4)・文字の幅 (語 12)・文字の高さ
 * (語 13) を覚えて、ウィンドウを壊してから書く。
 *
 * - "single" と "row.LL" (LL は先頭のバイト): 一文字ずつの項目の文字の幅。"XX-YY:WW" は、続くバイト XX から YY までの文字の幅が
 *   どれも WW。932 で変換できない組は飛ばす。先頭のバイト F0-F9 (外字) は機械ごとに違うので問わない。& は一文字では
 *   書けないので "text" で問う。
 * - "odd": 一文字の項目で、高さか「項目の幅 - 文字の幅」が最初の項目 "A" (行 "seed") と違うもの。
 * - "text": 文字の並び (下線の印の & と && と、終わりの &、タブ、体験版の名前) の四つの値。
 *
 * 出力は 808 (日本語版 Windows) の guest/menuchars.ja-golden と比べる。sake の表 (build/menu.rs) もそこから作る。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI MultiByteToWideChar(UINT page, DWORD flags, LPCSTR text, int length, unsigned short *wide, int room);

#define WS_NSCRIPTER 0x02CA0000u
#define WM_UAHMEASUREMENUITEM 0x0094u
#define MB_ERR_INVALID_CHARS 0x0008u
#define ITEMS 257

/* 計った項目の四つの値 (位置の順)。 */
typedef struct {
    DWORD item;
    DWORD height;
    DWORD text;
    DWORD text_height;
} MEASURED;

static MEASURED measured[ITEMS];
static DWORD count;
static HINSTANCE instance;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_UAHMEASUREMENUITEM) {
        const DWORD *words = (const DWORD *)lparam;
        if (words[9] == count && count < ITEMS) {
            measured[count].item = words[3];
            measured[count].height = words[4];
            measured[count].text = words[12];
            measured[count].text_height = words[13];
            count++;
        }
    }
    return result;
}

static void put_byte(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char pair[3];
    pair[0] = digits[(value >> 4) & 15];
    pair[1] = digits[value & 15];
    pair[2] = 0;
    put(pair);
}

static void put_measured(const char *name, const MEASURED *value) {
    put(name);
    put(" item=");
    put_hex(value->item);
    put(" height=");
    put_hex(value->height);
    put(" text=");
    put_hex(value->text);
    put(" text_height=");
    put_hex(value->text_height);
    put("\r\n");
}

/* メニューの全ての項目を計る。計った項目の数が `want` でなければ書く。 */
static void measure(HMENU menu, DWORD want) {
    HWND window;
    count = 0;
    window = CreateWindowExA(0, "SakeChars", "chars", WS_NSCRIPTER, 0, 0, 640, 480, NULL, menu, instance, NULL);
    if (window == NULL || count != want) {
        line("measured.wrong", count);
    }
    DestroyWindow(window);
}

/* 先頭のバイト `lead` (0 なら 1 バイトの文字) の一文字ずつの項目を計り、幅の同じ続きをまとめて書く。 */
static void row(DWORD lead) {
    static unsigned char bytes[ITEMS];
    HMENU menu = LoadMenuA(instance, "SAKESEED");
    DWORD total = 0;
    DWORD i;
    DWORD byte;
    for (byte = lead != 0 ? 0x40u : 0x20u; byte <= 0xFFu; byte++) {
        char text[3];
        unsigned short wide[4];
        int length = lead != 0 ? 2 : 1;
        text[0] = (char)(lead != 0 ? lead : byte);
        text[1] = (char)(lead != 0 ? byte : 0);
        text[2] = 0;
        if ((lead == 0 && byte == '&') || MultiByteToWideChar(932, MB_ERR_INVALID_CHARS, text, length, wide, 4) != 1) {
            continue;
        }
        AppendMenuA(menu, 0, 100 + total, text);
        bytes[total] = (unsigned char)byte;
        total++;
    }
    if (total == 0) {
        return;
    }
    measure(menu, total + 1);
    if (lead != 0) {
        put("row.");
        put_byte(lead);
    } else {
        put("single");
    }
    for (i = 0; i < total;) {
        DWORD last = i;
        while (last + 1 < total && bytes[last + 1] == bytes[last] + 1 && measured[last + 2].text == measured[i + 1].text) {
            last++;
        }
        put(" ");
        put_byte(bytes[i]);
        put("-");
        put_byte(bytes[last]);
        put(":");
        put_byte(measured[i + 1].text);
        i = last + 1;
    }
    put("\r\n");
    for (i = 0; i < total; i++) {
        const MEASURED *one = &measured[i + 1];
        const MEASURED *seed = &measured[0];
        if (one->height != seed->height || one->text_height != seed->text_height || one->item - one->text != seed->item - seed->text) {
            put("odd.");
            put_byte(lead);
            put_byte(bytes[i]);
            put_measured("", one);
        }
    }
}

/* 文字の並びの項目 (UTF-8 で書いた名前と、932 のバイト)。 */
static const struct {
    const char *name;
    const char *text;
} texts[] = {
    {"AB", "AB"},
    {"AV", "AV"},
    {"amp.first", "&A"},
    {"amp.middle", "A&B"},
    {"amp.two", "A&&B"},
    {"amp.three", "A&&&B"},
    {"amp.last", "A&"},
    {"amp.only", "&"},
    {"amp.only_two", "&&"},
    {"amp.space", "A& B"},
    {"amp.each", "&A&B"},
    {"amp.kanji", "\x89\xe6&\x96\xca"},
    {"tab", "A\tB"},
    {"file", "\x83\x74\x83\x40\x83\x43\x83\x8b(&F)"},
    {"system", "\x83\x56\x83\x58\x83\x65\x83\x80"},
    {"setting", "\x90\xdd\x92\xe8"},
    {"text", "\x83\x65\x83\x4c\x83\x58\x83\x67"},
    {"font", "\x83\x74\x83\x48\x83\x93\x83\x67"},
    {"skip", "\x83\x58\x83\x4c\x83\x62\x83\x76"},
    {"help", "\x83\x77\x83\x8b\x83\x76"},
    {"option", "\x90\xdd\x92\xe8/\x83\x51\x81\x5b\x83\x80(&E)"},
    {"halfwidth", "\xbc\xbd\xc3\xd1"},
    {"dakuten", "\xb6\xde\xca\xdf"},
};
#define TEXTS (sizeof texts / sizeof texts[0])

void entry(void) {
    WNDCLASSA wc;
    HMENU menu;
    DWORD i;
    DWORD lead;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menuchars: start\r\n");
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
    wc.class_name = "SakeChars";
    line("class", RegisterClassA(&wc) != 0);

    menu = LoadMenuA(instance, "SAKESEED");
    for (i = 0; i < TEXTS; i++) {
        AppendMenuA(menu, 0, 100 + i, texts[i].text);
    }
    measure(menu, TEXTS + 1);
    put_measured("seed", &measured[0]);
    for (i = 0; i < TEXTS; i++) {
        put("text.");
        put_measured(texts[i].name, &measured[i + 1]);
    }

    row(0);
    for (lead = 0x81; lead <= 0xFC; lead++) {
        if ((lead <= 0x9F || lead >= 0xE0) && (lead < 0xF0 || lead > 0xF9)) {
            row(lead);
        }
    }
    put("menuchars: end\r\n");
    ExitProcess(42);
}
