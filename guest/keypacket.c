/*
 * 仮想キーと走査コードの、下位の 8 ビットの他のビットの縦断シナリオ (user32 の ToUnicodeEx・ToAscii)。
 *
 * - scans.<仮想キー>.<状態>: 走査コードを 0 から 0xFFFF まで変えたときの ToUnicodeEx の答えと最初の文字を、同じ答えの
 *   続く範囲で書く (始め>終わり:答え,最初の文字)。文字が走査コードと同じなら文字の代わりに same。
 * - bits.<仮想キー>: 8 ビット目から上を一つずつ立てて、文字になるビットの集まり (仮想キー、走査コード)。
 * - high.<仮想キー>.*: 仮想キーの上位の語と 9 ビット目からのビット、走査コードの上位の語があるときの答えと中身。
 *   場所は 0xCCCC で埋めてから渡す。
 */
#include "out.h"

typedef unsigned int UINT;
typedef unsigned short WCHAR;
typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT int WINAPI ToAscii(UINT vk, UINT scan, const BYTE *state, WORD *text, UINT flags);
IMPORT int WINAPI ToUnicodeEx(UINT vk, UINT scan, const BYTE *state, WCHAR *text, int len, UINT flags, HANDLE layout);
IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);

#define MARK 1234u
#define SAME 0x10000u

static HANDLE layout;
static BYTE keys[256];

static void put_unit(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[5];
    int i;
    for (i = 0; i < 4; i++) {
        text[i] = digits[(value >> (12 - 4 * i)) & 0xFu];
    }
    text[4] = 0;
    put(text);
}

static void flush(DWORD start, DWORD end, int got, DWORD first) {
    put_unit(start);
    put(">");
    put_unit(end);
    put(":");
    put_unit((DWORD)got & 0xFFFFu);
    put(",");
    if (first == SAME) {
        put("same");
    } else {
        put_unit(first);
    }
    put(" ");
}

static void scans(const char *name, UINT vk) {
    DWORD scan;
    DWORD start = 0;
    DWORD last = 0;
    int last_got = 0;
    put("scans.");
    put(name);
    put("=");
    SetLastError(MARK);
    for (scan = 0; scan < 0x10000u; scan++) {
        WCHAR wide[2] = {0xCCCC, 0xCCCC};
        int got = ToUnicodeEx(vk, scan, keys, wide, 2, 0, layout);
        DWORD first = got != 0 && wide[0] == scan ? SAME : wide[0];
        if (scan != 0 && (got != last_got || first != last)) {
            flush(start, scan - 1, last_got, last);
            start = scan;
        }
        last = first;
        last_got = got;
    }
    flush(start, 0xFFFFu, last_got, last);
    put("\r\n");
    line("scans.error", GetLastError());
}

/* 上位のビットを一つずつ立てた仮想キーと走査コードの答え (0 でないビットの集まり)。 */
static void bits(const char *name, UINT vk) {
    DWORD keys_mask = 0;
    DWORD scans_mask = 0;
    UINT bit;
    for (bit = 8; bit < 32; bit++) {
        WCHAR wide[2] = {0xCCCC, 0xCCCC};
        keys_mask |= ToUnicodeEx(vk | 1u << bit, 0, keys, wide, 2, 0, layout) == 1 ? 1u << bit : 0;
        scans_mask |= ToUnicodeEx(vk, 1u << bit, keys, wide, 2, 0, layout) == 1 ? 1u << bit : 0;
    }
    put("bits.");
    put(name);
    put("=");
    put_hex(keys_mask);
    put(" ");
    put_hex(scans_mask);
    put("\r\n");
}

static void one(const char *name, UINT vk, UINT scan, int len) {
    WCHAR wide[4] = {0xCCCC, 0xCCCC, 0xCCCC, 0xCCCC};
    WORD ascii = 0xCCCC;
    int got;
    int narrow;
    int i;
    SetLastError(MARK);
    got = ToUnicodeEx(vk, scan, keys, wide, len, 0, layout);
    put("high.");
    put(name);
    put("=");
    put_hex((DWORD)got);
    put(" ");
    for (i = 0; i < 4; i++) {
        put_unit(wide[i]);
        put(" ");
    }
    put_hex(GetLastError());
    SetLastError(MARK);
    narrow = ToAscii(vk, scan, keys, &ascii, 0);
    put(" ascii=");
    put_hex((DWORD)narrow);
    put(" ");
    put_unit(ascii);
    put(" ");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    layout = GetKeyboardLayout(0);
    scans("packet", 0xE7u);
    scans("a", 'A');
    bits("packet", 0xE7u);
    bits("a", 'A');
    one("packet.zero", 0xE7u, 0, 4);
    one("packet.a", 0x006100E7u, 0, 4);
    one("packet.a.scan", 0x006100E7u, 0x61, 4);
    one("packet.a.up", 0x006100E7u, 0x8000u, 4);
    one("packet.a.one", 0x006100E7u, 0, 1);
    one("packet.kana", 0x304200E7u, 0, 4);
    one("packet.accent", 0x00E900E7u, 0, 4);
    one("packet.scan.high", 0xE7u, 0x610000u, 4);
    one("packet.bit8", 0x1E7u, 0, 4);
    one("a.high", 0x00610041u, 0, 4);
    one("a.bit8", 0x141u, 0, 4);
    one("a.scan.high", 0x41u, 0x610000u, 4);
    one("a.scan.up.high", 0x41u, 0x618000u, 4);
    keys[0x11] = 0x80;
    one("ctrl.packet.a", 0x006100E7u, 0, 4);
    keys[0x12] = 0x80;
    one("ctrl.alt.packet.a", 0x006100E7u, 0, 4);
    one("ctrl.alt.a", 0x41u, 0, 4);
    ExitProcess(42);
}
