/*
 * ジョイスティックの縦断シナリオ: SDL 1.2 の SDL_SYS_JoystickInit (winmm) がジョイスティックを数える順と
 * 同じに winmm を呼ぶ。
 *
 * - joyGetNumDevs。
 * - 番号ごとの joyGetPosEx (JOYINFOEX、JOY_RETURNALL) と joyGetDevCapsA の結果と、書かれた欄。
 * - 範囲の外の番号と、大きさの違う JOYINFOEX。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT UINT WINAPI joyGetNumDevs(void);
IMPORT UINT WINAPI joyGetPosEx(UINT id, void *info);
IMPORT UINT WINAPI joyGetDevCapsA(UINT id, void *caps, UINT size);

/* JOYINFOEX は 13 個の DWORD、JOYCAPSA は 404 バイト。 */
#define JOYINFOEX_WORDS 13u
#define JOYCAPS_SIZE 404u
#define JOY_RETURNALL 0xFFu
#define FILL 0xA5A5A5A5u

static DWORD info[JOYINFOEX_WORDS];
static DWORD caps[JOYCAPS_SIZE / 4];

static void fill(void) {
    DWORD i;
    for (i = 0; i < JOYINFOEX_WORDS; i++) {
        info[i] = FILL;
    }
    for (i = 0; i < JOYCAPS_SIZE / 4; i++) {
        caps[i] = FILL;
    }
    info[0] = JOYINFOEX_WORDS * 4;
    info[1] = JOY_RETURNALL;
}

/* 書き換わった欄の数。 */
static DWORD changed(const DWORD *words, DWORD count, DWORD from) {
    DWORD n = 0;
    DWORD i;
    for (i = from; i < count; i++) {
        if (words[i] != FILL) {
            n++;
        }
    }
    return n;
}

static void probe(const char *name, UINT id) {
    UINT pos;
    UINT dev;
    fill();
    pos = joyGetPosEx(id, info);
    dev = joyGetDevCapsA(id, caps, JOYCAPS_SIZE);
    put(name);
    put(" pos=");
    put_hex(pos);
    put(" info.size=");
    put_hex(info[0]);
    put(" info.flags=");
    put_hex(info[1]);
    put(" info.changed=");
    put_hex(changed(info, JOYINFOEX_WORDS, 2));
    put(" caps=");
    put_hex(dev);
    put(" caps.changed=");
    put_hex(changed(caps, JOYCAPS_SIZE / 4, 0));
    put("\r\n");
}

void entry(void) {
    UINT count;
    UINT i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("joystick: start\r\n");
    count = joyGetNumDevs();
    line("count", count);
    for (i = 0; i < count && i < 32; i++) {
        char name[8];
        name[0] = 'j';
        name[1] = 'o';
        name[2] = 'y';
        name[3] = (char)('0' + i / 10);
        name[4] = (char)('0' + i % 10);
        name[5] = 0;
        probe(name, i);
    }
    probe("outside", 99);
    fill();
    info[0] = 20;
    line("small.pos", joyGetPosEx(0, info));
    line("small.caps", joyGetDevCapsA(0, caps, 20));
    line("small.caps.changed", changed(caps, JOYCAPS_SIZE / 4, 0));
    put("joystick: exit\r\n");
    ExitProcess(42);
}
