/*
 * GetSystemMetrics の全ての番号の値の縦断シナリオ (user32):
 *
 * - 新しいスレッドごとに一つの番号 (`fresh.番号=e0 e1 e2`): 番号 0 (スレッドの最初の呼び出し)、その番号、
 *   もう一度その番号を呼んだ後の最後のエラー。番号の昇順に、主のスレッドが他の番号を呼ぶ前に。続けて
 *   SM_CXSIZE (0x1E) をもう二つの新しいスレッドで (最初の一度だけ最後のエラーを変える番号が、スレッドごとか
 *   プロセスごとかを見る)。
 * - スレッドの最初の呼び出し (`first.`、番号 0)。
 * - 番号 0x00-0x5F、0x1000-0x1004、0x2000-0x2004 の値と最後のエラー。
 * - もう一度全ての番号を読み、一度目と違う値だけを書く (同じ実行の中で変わる番号を見つける)。
 * - 最後のエラーを変える番号 (SM_CXSIZE 0x1E と 0x57) をもう一度。
 * - 上の番号の他の -0x100 から 0x2710 までを、値と最後のエラーが同じ番号の続きにまとめて書く
 *   (`range.始め..終わり=値 error=エラー`、どちらの端も含む)。
 *
 * 番号 0x5D は実行ごとに値が変わるので呼ばない (`metric.0x0000005d=varies`)。
 * 各行の前に最後のエラーを 1234 にする。CI の Windows (96 DPI、1024x768) の値が sake の表の元になる。
 */
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
/* 0x5D は実行ごとに値が変わる (Windows 実機の CI で 0x15E4・0x1834・0x19C4) ので呼ばず、`varies` と書く。 */
#define VARIES 0x5D
#define LOW 0x60
#define HIGH 5

static int first[LOW + 2 * HIGH];

static DWORD WINAPI fresh(LPVOID parameter) {
    int index = (int)(SIZE_T)parameter;
    DWORD errors[3];
    SetLastError(MARK);
    GetSystemMetrics(0);
    errors[0] = GetLastError();
    SetLastError(MARK);
    GetSystemMetrics(index);
    errors[1] = GetLastError();
    SetLastError(MARK);
    GetSystemMetrics(index);
    errors[2] = GetLastError();
    put("fresh.");
    put_hex((DWORD)index);
    put("=");
    put_hex(errors[0]);
    put(" ");
    put_hex(errors[1]);
    put(" ");
    put_hex(errors[2]);
    put("\r\n");
    return 0;
}

static void in_thread(int index) {
    HANDLE thread = CreateThread(NULL, 0, fresh, (LPVOID)(SIZE_T)index, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

static int dumped(int index) {
    return (index >= 0 && index < LOW) || (index >= 0x1000 && index < 0x1000 + HIGH) || (index >= 0x2000 && index < 0x2000 + HIGH);
}

static void again(int index) {
    SetLastError(MARK);
    put("again.");
    put_hex((DWORD)index);
    put("=");
    put_hex((DWORD)GetSystemMetrics(index));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void run(int start, int end, int value, DWORD error) {
    put("range.");
    put_hex((DWORD)start);
    put("..");
    put_hex((DWORD)end);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void scan(void) {
    int index;
    int start = 0;
    int last = 0;
    int value = 0;
    DWORD error = 0;
    int open = 0;
    for (index = -0x100; index <= 0x2710; index++) {
        int got;
        DWORD got_error;
        if (dumped(index)) {
            continue;
        }
        SetLastError(MARK);
        got = GetSystemMetrics(index);
        got_error = GetLastError();
        if (open && got == value && got_error == error) {
            last = index;
            continue;
        }
        if (open) {
            run(start, last, value, error);
        }
        open = 1;
        start = index;
        last = index;
        value = got;
        error = got_error;
    }
    run(start, last, value, error);
}

static int index_at(int slot) {
    if (slot < LOW) {
        return slot;
    }
    if (slot < LOW + HIGH) {
        return 0x1000 + (slot - LOW);
    }
    return 0x2000 + (slot - LOW - HIGH);
}

void entry(void) {
    int slot;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (slot = 0; slot < LOW + 2 * HIGH; slot++) {
        if (index_at(slot) != VARIES) {
            in_thread(index_at(slot));
        }
    }
    in_thread(0x1E);
    in_thread(0x1E);
    SetLastError(MARK);
    put("first.");
    put_hex((DWORD)GetSystemMetrics(0));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    for (slot = 0; slot < LOW + 2 * HIGH; slot++) {
        int index = index_at(slot);
        if (index == VARIES) {
            put("metric.");
            put_hex((DWORD)index);
            put("=varies\r\n");
            continue;
        }
        SetLastError(MARK);
        first[slot] = GetSystemMetrics(index);
        put("metric.");
        put_hex((DWORD)index);
        put("=");
        put_hex((DWORD)first[slot]);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
    for (slot = 0; slot < LOW + 2 * HIGH; slot++) {
        int index = index_at(slot);
        int again = index == VARIES ? first[slot] : GetSystemMetrics(index);
        if (again != first[slot]) {
            put("changed.");
            put_hex((DWORD)index);
            put("=");
            put_hex((DWORD)again);
            put("\r\n");
        }
    }
    again(0x1E);
    again(0x1E);
    again(0x57);
    scan();
    put("metrics: exit\r\n");
    ExitProcess(42);
}
