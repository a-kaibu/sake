/*
 * GetTickCount の縦断シナリオ (kernel32 の GetTickCount)。NScripter は起動の後で GetTickCount で時を計る。
 *
 * Windows 実機の値は起動からのミリ秒で、時計の割り込み (15.625 ミリ秒) ごとに進むと考えられる。実行ごとに変わる値は
 * 書かず、次の性質だけを書く:
 * - 最後のエラーを変えるか。
 * - 変わり目を 64 回見て (変わるまで Sleep(1) で待つ)、増え方が 15 か 16 か、それ以外 (割り込まれて飛んだ) か。15 と 16 以外の増え方が 15.625 の
 *   倍数 (切り捨て) で説明できるか。
 * - どの値も「15.625 の倍数の切り捨て」(起動からの割り込みの数 × 15.625 の切り捨て) か。
 * - timeBeginPeriod(1) の後も同じか。
 * - 同じ時の timeGetTime との差: GetTickCount が timeGetTime より 17 以上小さいままか (far)。二つの時計のずれは一つの割り込み
 *   (15.625 ミリ秒) までで、どちらも切り捨てなので、差は位相によって 16 になりうる。仮想機械では GetTickCount を進める割り込みが
 *   一度遅れることがあるので、17 以上小さい答えの無い 2000 回の組が無ければ 1 と書く。GetTickCount が timeGetTime より大きい回数は二つの時計の
 *   位相 (起動ごとに違う) で決まり実行ごとに変わるので書かない。
 */
#include "again.h"
#include "out.h"

typedef unsigned int UINT;

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD millis);
IMPORT DWORD WINAPI timeGetTime(void);
IMPORT UINT WINAPI timeBeginPeriod(UINT period);
IMPORT UINT WINAPI timeEndPeriod(UINT period);

#define MARK 1234u
#define TRANSITIONS 64

/* 値が 15.625 の倍数の切り捨て (floor(125k/8)) か。 */
static int on_grid(DWORD value) {
    DWORD rest = (8u * value) % 125u;
    return rest == 0 || 125u - rest < 8u;
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 変わり目を数えて、増え方と格子を書く。 */
static void transitions(const char *name) {
    DWORD last = GetTickCount();
    DWORD seen = 0;
    DWORD steps = 0;
    DWORD skips = 0;
    DWORD others = 0;
    DWORD off_grid = on_grid(last) ? 0 : 1;
    DWORD spins = 0;
    while (seen < TRANSITIONS && spins < 400000000u) {
        DWORD now = GetTickCount();
        spins++;
        if (now == last) {
            Sleep(1);
            continue;
        }
        if (now - last == 15 || now - last == 16) {
            steps++;
        } else if (on_grid(now) && on_grid(last)) {
            skips++;
        } else {
            others++;
        }
        if (!on_grid(now)) {
            off_grid++;
        }
        last = now;
        seen++;
    }
    put(name);
    put_value(" seen", seen);
    put_value(" steps_seen", steps > 0);
    put_value(" others", others);
    put_value(" off_grid", off_grid);
    put("\r\n");
    (void)skips;
}

/* 2000 回のどの答えも、timeGetTime より 17 以上小さくないか。 */
static int near(void) {
    int i;
    for (i = 0; i < 2000; i++) {
        DWORD before = timeGetTime();
        DWORD tick = GetTickCount();
        DWORD after = timeGetTime();
        if ((int)(tick - after) <= 0 && before - tick > 16 && (int)(before - tick) > 0) {
            return 0;
        }
        if ((i & 15) == 0) {
            Sleep(1);
        }
    }
    return 1;
}

/* timeGetTime との差。 */
static void relation(const char *name) {
    put(name);
    put_value(" far", !again(near));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tickcount: start\r\n");
    SetLastError(MARK);
    (void)GetTickCount();
    put_value("error", GetLastError());
    put("\r\n");
    transitions("plain");
    relation("plain.rel");
    timeBeginPeriod(1);
    transitions("period1");
    relation("period1.rel");
    timeEndPeriod(1);
    put("tickcount: end\r\n");
    ExitProcess(42);
}
