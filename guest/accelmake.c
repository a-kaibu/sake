/*
 * アクセラレータの表を作る・写す・消す縦断シナリオ (user32 の CreateAcceleratorTableA・CreateAcceleratorTableW・
 * CopyAcceleratorTableA・CopyAcceleratorTableW・DestroyAcceleratorTable・LoadAcceleratorsW)。
 *
 * 行は ACCEL の 6 バイトをそのまま書く (入れ物は 0xEE で埋めてから写す)。ハンドルの数値は書かず、NULL か、どれと同じかだけを
 * 書く。各呼び出しの前に最後のエラーを 1234 にする。
 * - make.*: 数が 0・負 (W だけ。A は負の数で落ちる)・32767・32768、NULL と読めない行 (W だけ)、表の終わりの印 0x80 の付いた行、同じ中身で二度作ったときのハンドル。
 * - conv.*: 文字の行と仮想キーの行の 0x00 から 0x1FF のキーが、A で作って W で写す・W で作って A で写すと何になるか (変わるものだけを 元:後 で)。
 * - copy.*: 表でない値 (NULL・消した表・ウィンドウでない値)、NULL の入れ物、0 と負の数、書けない入れ物、行より小さい数と大きい数。
 * - load.*: LoadAcceleratorsW の名前・番号・"#7"・無い名前と、LoadAcceleratorsA と同じハンドルか。
 * - drop.*: 作った表と、読んだ回数の違う資源の表を続けて消したときの答えと、その後も写せるか、もう一度読んだハンドル。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;
typedef unsigned char ROW[6];

IMPORT HANDLE WINAPI CreateAcceleratorTableA(const void *rows, int count);
IMPORT HANDLE WINAPI CreateAcceleratorTableW(const void *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableA(HANDLE table, void *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableW(HANDLE table, void *rows, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HANDLE table);
IMPORT HANDLE WINAPI LoadAcceleratorsA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadAcceleratorsW(HANDLE instance, const WCHAR *name);

#define MARK 1234u
#define ID(n) ((const WCHAR *)(DWORD)(n))

typedef HANDLE(WINAPI *MAKE)(const void *, int);
typedef int(WINAPI *COPY)(HANDLE, void *, int);

static ROW rows[32768];
static ROW copied[520];

static void error(void) {
    DWORD last = GetLastError();
    put(" error=");
    put_hex(last);
    put("\r\n");
}

static void answer(const char *name, const char *form, DWORD value) {
    DWORD last = GetLastError();
    put(name);
    put(form);
    put("=");
    put_hex(value);
    SetLastError(last);
    error();
}

static void row(ROW *at, DWORD flags, DWORD pad, DWORD key, DWORD command) {
    (*at)[0] = (unsigned char)flags;
    (*at)[1] = (unsigned char)pad;
    (*at)[2] = (unsigned char)key;
    (*at)[3] = (unsigned char)(key >> 8);
    (*at)[4] = (unsigned char)command;
    (*at)[5] = (unsigned char)(command >> 8);
}

static void put_byte(unsigned char value) {
    char digits[3];
    digits[0] = "0123456789abcdef"[value >> 4];
    digits[1] = "0123456789abcdef"[value & 15];
    digits[2] = 0;
    put(digits);
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof(copied); i++) {
        ((volatile unsigned char *)copied)[i] = 0xEE;
    }
}

static void copy(const char *name, const char *form, COPY call, HANDLE table, int room, int shown) {
    int i;
    int j;
    clear();
    SetLastError(MARK);
    answer(name, form, (DWORD)call(table, copied, room));
    for (i = 0; i < shown; i++) {
        put(name);
        put(form);
        put(".row=");
        for (j = 0; j < 6; j++) {
            put_byte(copied[i][j]);
        }
        put("\r\n");
    }
}

static void both(const char *name, HANDLE table, int room, int shown) {
    copy(name, ".a", CopyAcceleratorTableA, table, room, shown);
    copy(name, ".w", CopyAcceleratorTableW, table, room, shown);
}

static HANDLE make(const char *name, const char *form, MAKE call, const void *from, int count) {
    HANDLE table;
    SetLastError(MARK);
    table = call(from, count);
    answer(name, form, table != NULL);
    return table;
}

static void made(void) {
    HANDLE one;
    HANDLE two;
    row(&rows[0], 0x01, 0x55, 0x74, 1);
    row(&rows[1], 0x80, 0x66, 'q', 2);
    row(&rows[2], 0xFF, 0x77, 0x0D, 0xFFFF);
    row(&rows[3], 0x62, 0x88, 'r', 0);
    one = make("make.four", ".a", CreateAcceleratorTableA, rows, 4);
    both("make.four.a", one, 8, 5);
    two = make("make.four", ".w", CreateAcceleratorTableW, rows, 4);
    both("make.four.w", two, 8, 5);
    line("make.distinct", one != two);
    make("make.zero", ".a", CreateAcceleratorTableA, rows, 0);
    make("make.zero", ".w", CreateAcceleratorTableW, rows, 0);
    make("make.minus", ".w", CreateAcceleratorTableW, rows, -1);
    make("make.least", ".w", CreateAcceleratorTableW, rows, (int)0x80000000u);
    make("make.null.two", ".w", CreateAcceleratorTableW, NULL, 2);
    make("make.unreadable", ".w", CreateAcceleratorTableW, (const void *)0x10, 2);
    make("make.32767", ".a", CreateAcceleratorTableA, rows, 32767);
    make("make.32767", ".w", CreateAcceleratorTableW, rows, 32767);
    make("make.32768", ".a", CreateAcceleratorTableA, rows, 32768);
    make("make.32768", ".w", CreateAcceleratorTableW, rows, 32768);
    make("make.null.zero", ".a", CreateAcceleratorTableA, NULL, 0);
    make("make.null.zero", ".w", CreateAcceleratorTableW, NULL, 0);
    both("copy.zero", one, 0, 1);
    both("copy.minus", one, -1, 1);
    both("copy.least", one, (int)0x80000000u, 1);
    SetLastError(MARK);
    answer("copy.unwritable", ".a", (DWORD)CopyAcceleratorTableA(one, (void *)0x10, 2));
    SetLastError(MARK);
    answer("copy.unwritable", ".w", (DWORD)CopyAcceleratorTableW(one, (void *)0x10, 2));
    both("copy.two", one, 2, 3);
    both("copy.null", NULL, 8, 1);
    both("copy.value", (HANDLE)0x1234, 8, 1);
    SetLastError(MARK);
    answer("copy.query", ".a", (DWORD)CopyAcceleratorTableA(one, NULL, 0));
    SetLastError(MARK);
    answer("copy.query", ".w", (DWORD)CopyAcceleratorTableW(one, NULL, 0));
    SetLastError(MARK);
    answer("copy.query.many", ".a", (DWORD)CopyAcceleratorTableA(one, NULL, 3));
    SetLastError(MARK);
    answer("copy.query.many", ".w", (DWORD)CopyAcceleratorTableW(one, NULL, 3));
    SetLastError(MARK);
    answer("copy.query.minus", ".a", (DWORD)CopyAcceleratorTableA(one, NULL, -1));
    SetLastError(MARK);
    answer("copy.query.value", ".a", (DWORD)CopyAcceleratorTableA((HANDLE)0x1234, NULL, 0));
    SetLastError(MARK);
    answer("copy.query.value", ".w", (DWORD)CopyAcceleratorTableW((HANDLE)0x1234, NULL, 0));
    SetLastError(MARK);
    answer("drop.made", ".first", (DWORD)DestroyAcceleratorTable(one));
    SetLastError(MARK);
    answer("drop.made", ".again", (DWORD)DestroyAcceleratorTable(one));
    both("copy.dropped", one, 8, 1);
    both("copy.kept", two, 1, 1);
    SetLastError(MARK);
    answer("drop.null", "", (DWORD)DestroyAcceleratorTable(NULL));
    SetLastError(MARK);
    answer("drop.value", "", (DWORD)DestroyAcceleratorTable((HANDLE)0x1234));
    SetLastError(MARK);
    answer("drop.two", "", (DWORD)DestroyAcceleratorTable(two));
}

static void put_word(DWORD value) {
    put_byte((unsigned char)(value >> 8));
    put_byte((unsigned char)value);
}

static void converted(const char *name, DWORD flags, DWORD base, MAKE from, COPY to) {
    HANDLE table;
    DWORD i;
    DWORD key;
    for (i = 0; i < 0x200; i++) {
        row(&rows[i], flags, 0, base + i, i);
    }
    table = from(rows, 0x200);
    clear();
    line(name, (DWORD)to(table, copied, 0x200));
    put(name);
    put(".keys=");
    for (i = 0; i < 0x200; i++) {
        key = copied[i][2] | (DWORD)copied[i][3] << 8;
        if (key != base + i || copied[i][0] != flags) {
            put_word(base + i);
            put(":");
            put_word(key);
            put(" ");
        }
    }
    put("\r\n");
    DestroyAcceleratorTable(table);
}

static HANDLE loaded(const char *name, const WCHAR *id, HANDLE known) {
    HANDLE table;
    SetLastError(MARK);
    table = LoadAcceleratorsW(GetModuleHandleA(NULL), id);
    answer(name, "", table != NULL);
    put(name);
    line(".same", known != NULL && table == known);
    return table;
}

static void drop(const char *name, HANDLE table, int times) {
    int i;
    for (i = 0; i < times; i++) {
        SetLastError(MARK);
        answer(name, ".drop", (DWORD)DestroyAcceleratorTable(table));
        SetLastError(MARK);
        answer(name, ".rows", (DWORD)CopyAcceleratorTableA(table, NULL, 0));
    }
}

void entry(void) {
    static const WCHAR name[] = {'M', 'A', 'K', 'E', 'A', 'C', 'C', 0};
    static const WCHAR lower[] = {'m', 'a', 'k', 'e', 'a', 'c', 'c', 0};
    static const WCHAR seven[] = {'#', '7', 0};
    static const WCHAR missing[] = {'N', 'O', 'S', 'U', 'C', 'H', 0};
    HANDLE named;
    HANDLE numbered;
    HANDLE single;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    made();
    converted("conv.char.aa", 0x00, 0, CreateAcceleratorTableA, CopyAcceleratorTableA);
    converted("conv.char.aw", 0x00, 0, CreateAcceleratorTableA, CopyAcceleratorTableW);
    converted("conv.char.wa", 0x00, 0, CreateAcceleratorTableW, CopyAcceleratorTableA);
    converted("conv.char.ww", 0x00, 0, CreateAcceleratorTableW, CopyAcceleratorTableW);
    converted("conv.high.aw", 0x00, 0x2000, CreateAcceleratorTableA, CopyAcceleratorTableW);
    converted("conv.high.wa", 0x00, 0x2000, CreateAcceleratorTableW, CopyAcceleratorTableA);
    converted("conv.key.aw", 0x01, 0, CreateAcceleratorTableA, CopyAcceleratorTableW);
    converted("conv.key.wa", 0x01, 0, CreateAcceleratorTableW, CopyAcceleratorTableA);
    named = loaded("load.name", name, NULL);
    both("load.name", named, 8, 4);
    loaded("load.again", name, named);
    loaded("load.lower", lower, named);
    SetLastError(MARK);
    line("load.ansi.same", LoadAcceleratorsA(GetModuleHandleA(NULL), "MAKEACC") == named);
    SetLastError(MARK);
    line("load.null.same", LoadAcceleratorsW(NULL, name) == named);
    numbered = loaded("load.number", ID(7), NULL);
    loaded("load.hash", seven, numbered);
    loaded("load.missing", missing, NULL);
    loaded("load.missing.number", ID(77), NULL);
    single = loaded("load.single", ID(8), NULL);
    drop("drop.single", single, 3);
    drop("drop.numbered", numbered, 4);
    drop("drop.named", named, 7);
    single = loaded("load.single.after", ID(8), single);
    both("load.single.after", single, 8, 2);
    drop("drop.single.after", single, 2);
    put("accelmake: exit\r\n");
    ExitProcess(42);
}
