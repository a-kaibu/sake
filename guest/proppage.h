/*
 * comctl32 の CreatePropertySheetPage と DestroyPropertySheetPage を問う: 受け取る dwSize、最後のエラー、呼び返しの知らせと渡る構造体の中身。
 * アドレスは書かず、渡したものと同じか、写しか、0 かを書く。
 */
#include "out.h"
#include "user.h"

#ifdef PG_WIDE
typedef unsigned short CH;
#define PG(name) name##W
#else
typedef char CH;
#define PG(name) name##A
#endif

IMPORT void *WINAPI PG(CreatePropertySheetPage)(const DWORD *page);
IMPORT BOOL WINAPI DestroyPropertySheetPage(void *page);

#define WORDS 40
/* PROPSHEETPAGE の欄 (語の番号) */
enum { SIZE, FLAGS, INSTANCE, TEMPLATE, ICON, TITLE, PROC, PARAM, NOTIFIED, REFERENCE, HEADING, SUBHEADING, CONTEXT, BITMAP, EXTRA };

static DWORD src[WORDS];
static DWORD references;
static DWORD calls;
static DWORD seen;          /* 呼び返しに渡った構造体 */
static DWORD created;       /* 作ったページ */
static DWORD answer;        /* 呼び返しの答え */
static BOOL dumping;
static int change;          /* 呼び返しが書き換える欄 (0 なら書き換えない) */
static DWORD moment;        /* 書き換える知らせ */
static DWORD others;        /* 書き換えた先の数える所 */
static const CH title[] = {'t', 'i', 't', 'l', 'e', 0};
static const CH name[] = {'P', 'a', 'g', 'e', 0};
static const CH heading[] = {'h', 'e', 'a', 'd', 0};
static const CH subheading[] = {'s', 'u', 'b', 0};
static const CH empty[] = {0};
static DWORD large[0x4004];

static void text(DWORD at) {
    const CH *from = (const CH *)at;
    char one[2] = {0, 0};
    int i;
    put("\"");
    for (i = 0; from[i] != 0 && i < 16; i++) {
        one[0] = from[i] < 0x7f && from[i] >= 0x20 ? (char)from[i] : '?';
        put(one);
    }
    put("\"");
}

/* 欄 i の値: 渡したままなら =、違えば 0 か写し (文字列の欄はその中身) か値 */
static void field(const DWORD *page, int i) {
    static const char digits[] = "0123456789";
    char at[4] = {' ', (char)('0' + i / 10), digits[i % 10], 0};
    DWORD value = page[i];
    put(at);
    if (value == src[i]) {
        put("=");
    } else if (value == 0) {
        put(":0");
    } else if ((i == TITLE || i == TEMPLATE || i == HEADING || i == SUBHEADING || i == ICON) && src[i] >= 0x10000) {
        put(":copy");
        text(value);
    } else if (i == NOTIFIED || i == REFERENCE) {
        put(":other");
    } else {
        put(":");
        put_hex(value);
    }
}

static UINT WINAPI another(HWND window, UINT message, const DWORD *page) {
    (void)window;
    (void)page;
    put("  another ");
    put_hex(message);
    put("\r\n");
    return 0;
}

static UINT WINAPI callback(HWND window, UINT message, DWORD *page) {
    int i;
    calls++;
    put("  call ");
    put_hex(message);
    put(window == 0 ? " window=0" : " window");
    if (seen == 0) {
        seen = (DWORD)page;
    }
    put((DWORD)page == seen ? " same" : " other");
    put((DWORD)page == (DWORD)src ? " mine" : " theirs");
    if (created != 0) {
        put(" page-struct=");
        put_hex(created - (DWORD)page);
    }
    put(" last=");
    put_hex(GetLastError());
    put(" refs=");
    put_hex(references);
    if (dumping) {
        for (i = 0; i < (int)(page[SIZE] / 4) && i < WORDS; i++) {
            field(page, i);
        }
    }
    put("\r\n");
    if (message == moment && change == PARAM) {
        page[PARAM] = 0x99;
    } else if (message == moment && change == NOTIFIED) {
        page[NOTIFIED] = (DWORD)another;
    } else if (message == moment && change == REFERENCE) {
        page[REFERENCE] = (DWORD)&others;
    } else if (message == moment && change == FLAGS) {
        page[FLAGS] = 0;
    }
    SetLastError(77);
    return answer;
}

static void clear(DWORD size, DWORD flags) {
    int i;
    for (i = 0; i < WORDS; i++) {
        src[i] = 0;
    }
    src[SIZE] = size;
    src[FLAGS] = flags;
    src[NOTIFIED] = (DWORD)callback;
    calls = 0;
    seen = 0;
    created = 0;
    references = 5;
}

static void create(const char *what) {
    DWORD error;
    BOOL gone;
    put(what);
    put(" size=");
    put_hex(src[SIZE]);
    put(" flags=");
    put_hex(src[FLAGS]);
    put("\r\n");
    SetLastError(1234);
    created = (DWORD)PG(CreatePropertySheetPage)(src);
    error = GetLastError();
    put(created != 0 ? "  made" : "  none");
    put(" error=");
    put_hex(error);
    if (created != 0 && seen != 0) {
        put(" page-struct=");
        put_hex(created - seen);
    }
    put(" refs=");
    put_hex(references);
    put("\r\n");
    if (created != 0) {
        SetLastError(1234);
        gone = DestroyPropertySheetPage((void *)created);
        error = GetLastError();
        put("  destroyed=");
        put_hex((DWORD)gone);
        put(" error=");
        put_hex(error);
        put(" refs=");
        put_hex(references);
        put("\r\n");
    }
}

static void full(DWORD size, DWORD flags) {
    int i;
    clear(size, flags);
    src[INSTANCE] = (DWORD)GetModuleHandleA(NULL);
    src[TEMPLATE] = (DWORD)name;
    src[ICON] = (DWORD)name;
    src[TITLE] = (DWORD)title;
    src[PROC] = 0x11223344;
    src[PARAM] = 0x55667788;
    src[REFERENCE] = (DWORD)&references;
    src[HEADING] = (DWORD)heading;
    src[SUBHEADING] = (DWORD)subheading;
    src[CONTEXT] = 0;
    src[BITMAP] = 0;
    for (i = EXTRA; i < WORDS; i++) {
        src[i] = 0xe0000000u + (DWORD)i;
    }
}

/* 大きさ size だけを変えて作り、壊した答えを一行で書く */
static void bare(DWORD size) {
    DWORD error, page;
    large[SIZE] = size;
    put("bare size=");
    put_hex(size);
    SetLastError(1234);
    page = (DWORD)PG(CreatePropertySheetPage)(large);
    error = GetLastError();
    put(page != 0 ? " made error=" : " none error=");
    put_hex(error);
    if (page != 0) {
        SetLastError(1234);
        put(DestroyPropertySheetPage((void *)page) == TRUE ? " destroyed error=" : " kept error=");
        put_hex(GetLastError());
    }
    put("\r\n");
}

void entry(void) {
    static const DWORD sizes[] = {36, 40, 41, 42, 43, 44, 48, 52, 56, 60, 100, 160};
    static const DWORD limits[] = {0xfff, 0x1000, 0x1001, 0x1004, 0x2000, 0x7fff, 0x8000, 0xffff, 0x10000, 0x7fffffffu, 0x80000000u, 0xffffffffu};
    static const int changes[] = {PARAM, NOTIFIED, REFERENCE, FLAGS};
    DWORD size;
    int i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 初めの呼び出しと、全ての大きさ (呼び返し無し、0 の欄) */
    clear(40, 0);
    create("first");
    for (size = 0; size <= 160; size++) {
        bare(size);
    }
    for (i = 0; i < 12; i++) {
        bare(limits[i]);
    }
    /* 呼び返しの答えと大きさ */
    for (i = 0; i < 12; i++) {
        for (answer = 0; answer < 2; answer++) {
            clear(sizes[i], 0x80);
            create(answer ? "yes" : "no");
        }
    }
    answer = 0;
    clear(56, 0x80);
    src[NOTIFIED] = 0;
    create("nocall");
    clear(56, 0);
    create("noflag");
    dumping = TRUE;
    /* 旗の一つずつと、19 までの旗の二つずつの組を、全ての欄を埋めて */
    for (i = 0; i < 32; i++) {
        full(56, 0x80u | (1u << i));
        create("flag");
    }
    for (i = 0; i < 19; i++) {
        for (j = 0; j < i; j++) {
            full(56, 0x80u | (1u << i) | (1u << j));
            create("pair");
        }
    }
    full(56, 0x7ffff);
    create("all");
    full(56, 0x7ff7f);
    create("quiet");
    /* 大きさに入らない見出しの旗は範囲の外を読むので、見出しと小見出しは大きさ 48 から、見出しだけは 44 から */
    for (i = 6; i < 12; i++) {
        full(sizes[i], 0x80 | 0x8 | 0x40 | 0x1000 | 0x2000);
        create("full");
    }
    full(44, 0x80 | 0x1000);
    create("heading");
    full(44, 0x80 | 0x8 | 0x40);
    create("short");
    full(40, 0x80 | 0x8 | 0x40);
    create("short");
    /* 文字列の欄が 0 と資源の番号と空の文字列のとき */
    for (i = 0; i < 4; i++) {
        full(56, 0x80 | 0x8 | 0x4 | 0x1000 | 0x2000);
        src[TITLE] = i == 0 ? 0 : i == 1 ? 7 : i == 2 ? 0xffff : (DWORD)empty;
        src[TEMPLATE] = i == 0 ? 0 : i == 1 ? 8 : i == 2 ? 0xffff : (DWORD)empty;
        src[ICON] = i == 0 ? 0 : i == 1 ? 9 : i == 2 ? 0xffff : (DWORD)empty;
        src[HEADING] = i == 0 ? 0 : i == 1 ? 10 : i == 2 ? 0xffff : (DWORD)empty;
        src[SUBHEADING] = i == 0 ? 0 : i == 1 ? 11 : i == 2 ? 0xffff : (DWORD)empty;
        create(i == 0 ? "nulls" : i == 1 ? "numbers" : i == 2 ? "largest" : "empties");
    }
    /* 親の数の場所が NULL のとき */
    full(56, 0x80 | 0x40);
    src[REFERENCE] = 0;
    create("noparent");
    /* 作るときと壊すときの呼び返しが、渡された構造体を書き換えたとき */
    for (i = 0; i < 8; i++) {
        full(56, 0x80 | 0x8 | 0x40);
        change = changes[i % 4];
        moment = i < 4 ? 0 : 1;
        others = 9;
        create(moment == 0 ? "change" : "late");
        change = 0;
        line("  others", others);
    }
    ExitProcess(42);
}
