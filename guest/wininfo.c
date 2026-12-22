/*
 * ウィンドウとスレッドの欄 (user32 の GetWindowInfo・GetGUIThreadInfo・RealGetWindowClassA・RealGetWindowClassW・GetWindowWord・
 * SetWindowWord) の答え・最後のエラー・書いた欄。木は guest/wintree.h。
 *
 * - info: 全てのウィンドウの 60 バイトの欄 (クラスのアトムは RegisterClassA の答えと等しいかだけ)、cbSize の違い、無いウィンドウ。
 * - thread: 自分・0・無いスレッドの 48 バイトの欄、cbSize の違い。
 * - real: クラスの名前を読む入れ物の大きさ、無いウィンドウ。
 * - word: ウィンドウの余分のバイトの 2 バイトの読み書き。境目と、決まった番号。
 */
#include "wintree.h"

IMPORT BOOL WINAPI GetWindowInfo(HWND hwnd, DWORD *info);
IMPORT BOOL WINAPI GetGUIThreadInfo(DWORD thread, DWORD *info);
IMPORT UINT WINAPI RealGetWindowClassA(HWND hwnd, char *text, UINT size);
IMPORT UINT WINAPI RealGetWindowClassW(HWND hwnd, unsigned short *text, UINT size);
IMPORT unsigned short WINAPI GetWindowWord(HWND hwnd, int index);
IMPORT unsigned short WINAPI SetWindowWord(HWND hwnd, int index, unsigned short value);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);

static void answer(const char *name, const char *of, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put(of);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void info(const char *name, HWND hwnd, const char *of, DWORD size) {
    DWORD fields[16];
    BOOL got;
    int i;
    for (i = 0; i < 16; i++) {
        fields[i] = 0xCCCCCCCCu;
    }
    fields[0] = size;
    SetLastError(MARK);
    got = GetWindowInfo(hwnd, fields);
    answer(name, of, (DWORD)got);
    put("  fields");
    for (i = 0; i < 16; i++) {
        put(" ");
        if (i == 14 && hwnd != NULL && (fields[14] & 0xFFFFu) == GetClassLongA(hwnd, -32)) {
            put("atom:");
            put_hex(fields[14] >> 16);
        } else {
            put_hex(fields[i]);
        }
    }
    put("\r\n");
}

static void thread(const char *name, DWORD id, DWORD size) {
    DWORD fields[13];
    BOOL got;
    int i;
    for (i = 0; i < 13; i++) {
        fields[i] = 0xCCCCCCCCu;
    }
    fields[0] = size;
    SetLastError(MARK);
    got = GetGUIThreadInfo(id, fields);
    answer(name, "info", (DWORD)got);
    put("  fields");
    for (i = 0; i < 13; i++) {
        put(" ");
        put_hex(fields[i]);
    }
    put("\r\n");
}

static void real(HWND hwnd, const char *of, UINT size) {
    char text[20];
    unsigned short wide[20];
    UINT got;
    int i;
    for (i = 0; i < 20; i++) {
        text[i] = '#';
        wide[i] = '#';
    }
    SetLastError(MARK);
    got = RealGetWindowClassA(hwnd, text, size);
    answer("real.ansi", of, got);
    put("  size=");
    put_hex(size);
    put(" text");
    for (i = 0; i < 20; i++) {
        put(" ");
        put_hex((DWORD)(unsigned char)text[i]);
    }
    put("\r\n");
    SetLastError(MARK);
    got = RealGetWindowClassW(hwnd, wide, size);
    answer("real.wide", of, got);
    put("  text");
    for (i = 0; i < 20; i++) {
        put(" ");
        put_hex(wide[i]);
    }
    put("\r\n");
}

static void words(int index) {
    DWORD got;
    put("index ");
    put_hex((DWORD)index);
    put("\r\n");
    SetLastError(MARK);
    got = SetWindowWord(tree[LEFT], index, (unsigned short)(0x1100 + index));
    answer("  window", "set", got);
    SetLastError(MARK);
    got = GetWindowWord(tree[LEFT], index);
    answer("  window", "get", got);
}

/* 決まった番号の語は、その番号の GetWindowLongA の下の語と等しいかだけを書く (番地とハンドルは実行ごとに違う)。 */
static void fixed_word(int index) {
    unsigned short before = (unsigned short)GetWindowLongA(tree[LEFT], index);
    unsigned short got;
    unsigned short after;
    DWORD error;
    put_hex((DWORD)index);
    SetLastError(MARK);
    got = GetWindowWord(tree[LEFT], index);
    error = GetLastError();
    put(got == 0 ? "  get=zero" : got == before ? "  get=same" : "  get=other");
    put(" error=");
    put_hex(error);
    SetLastError(MARK);
    got = SetWindowWord(tree[LEFT], index, 0x4321);
    error = GetLastError();
    after = (unsigned short)GetWindowLongA(tree[LEFT], index);
    put(got == 0 ? "  set=zero" : got == before ? "  set=same" : "  set=other");
    put(after == before ? " kept" : after == 0x4321u ? " replaced" : " changed");
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    static const DWORD sizes[] = {0, 59, 61, 60, 0xFFFFFFFFu};
    static const DWORD thread_sizes[] = {0, 47, 49, 48};
    static const UINT rooms[] = {0, 1, 2, 5, 13, 14, 20};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("wininfo: start\r\n");
    for (i = 0; i < COUNT; i++) {
        info("info", tree[i], names[i], 60);
    }
    info("info", NULL, "null", 60);
    for (i = 0; i < 5; i++) {
        info("info.size", tree[LEFT], "left", sizes[i]);
    }
    for (i = 0; i < 4; i++) {
        thread("thread.self", GetCurrentThreadId(), thread_sizes[i]);
    }
    thread("thread.none", 3, 48);
    for (i = 0; i < 7; i++) {
        real(tree[LEFT], "left", rooms[i]);
    }
    real(tree[GONE], "gone", 20);
    real(NULL, "null", 20);
    for (i = 0; i < 9; i++) {
        words(i);
    }
    words(-1);
    words(-2);
    words(-32);
    SetWindowLongA(tree[LEFT], -21, 0x12345678);
    SetWindowLongA(tree[LEFT], -12, 0x0BAD1234);
    for (i = 0; i < 7; i++) {
        static const int fixed[] = {-4, -6, -8, -12, -16, -20, -21};
        fixed_word(fixed[i]);
    }
    answer("userdata", "long", (DWORD)GetWindowLongA(tree[LEFT], -21));
    SetLastError(MARK);
    answer("window.gone", "get", GetWindowWord(tree[GONE], 0));
    SetLastError(MARK);
    answer("window.gone", "set", SetWindowWord(tree[GONE], 0, 1));
    SetLastError(MARK);
    answer("class.gone", "atom", GetClassLongA(tree[GONE], -32));
    put("wininfo: end\r\n");
    ExitProcess(42);
}
