/*
 * ws2_32 の住所の文字列 (inet_pton・InetPtonW・inet_ntop・InetNtopW)。
 *
 * - p<族> <文字列>: 読んだ答え、変わっていれば最後のエラー、書いたバイト。W の答えかバイトが違えば続けて書く。
 * - n<族> <バイト>: 書いた文字列と、足りる大きさの境の答え。
 */
#include "out.h"

typedef unsigned short W;
typedef __SIZE_TYPE__ N;
IMPORT void WINAPI WSASetLastError(int error);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT int WINAPI inet_pton(int family, const char *text, void *out_bytes);
IMPORT int WINAPI InetPtonW(int family, const W *text, void *out_bytes);
IMPORT const char *WINAPI inet_ntop(int family, const void *bytes, char *text, N size);
IMPORT const W *WINAPI InetNtopW(int family, const void *bytes, W *text, N size);

#define MARK 1234

static void hex2(unsigned char byte) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    text[0] = digits[byte >> 4];
    text[1] = digits[byte & 15];
    text[2] = 0;
    put(text);
}

static void erred(void) {
    int error = WSAGetLastError();
    if (error != MARK) {
        line(" error", (DWORD)error);
    } else {
        put("\r\n");
    }
}

static void read_one(int family, const char *text) {
    unsigned char narrow[17];
    unsigned char wide[17];
    W units[160];
    int i;
    int a;
    int b;
    int same = 1;
    for (i = 0; i < 17; i++) {
        narrow[i] = wide[i] = 0xEE;
    }
    for (i = 0; text[i] != 0; i++) {
        units[i] = (W)(unsigned char)text[i];
    }
    units[i] = 0;
    WSASetLastError(MARK);
    a = inet_pton(family, text, narrow);
    put(family == 2 ? "p4 <" : "p6 <");
    put(text);
    put("> ");
    put(a == 1 ? "1 " : a == 0 ? "0 " : "- ");
    for (i = 0; i < 16; i++) {
        if (narrow[i] != 0xEE || a == 1) {
            if (i < (family == 2 ? 4 : 16)) {
                hex2(narrow[i]);
            }
        }
    }
    erred();
    WSASetLastError(MARK);
    b = InetPtonW(family, units, wide);
    for (i = 0; i < 17; i++) {
        same &= narrow[i] == wide[i];
    }
    if (a != b || !same) {
        put("  W ");
        put(b == 1 ? "1 " : b == 0 ? "0 " : "- ");
        for (i = 0; i < 16; i++) {
            hex2(wide[i]);
        }
        erred();
    }
}

static void write_one(int family, const unsigned char *bytes) {
    char text[80];
    W wide[80];
    const char *answer;
    const W *wide_answer;
    N length = 0;
    N i;
    int same = 1;
    int count = family == 2 ? 4 : 16;
    put(family == 2 ? "n4 " : "n6 ");
    for (i = 0; i < (N)count; i++) {
        hex2(bytes[i]);
    }
    for (i = 0; i < 80; i++) {
        text[i] = '#';
        wide[i] = '#';
    }
    WSASetLastError(MARK);
    answer = inet_ntop(family, bytes, text, 80);
    put(answer == text ? " <" : " !<");
    if (answer != 0) {
        put(text);
        while (text[length] != 0) {
            length++;
        }
    }
    put(">");
    erred();
    wide_answer = InetNtopW(family, bytes, wide, 80);
    for (i = 0; i < 80; i++) {
        same &= wide[i] == (unsigned char)text[i];
    }
    if (!same || (wide_answer == wide) != (answer == text)) {
        put("  W differs\r\n");
    }
    WSASetLastError(MARK);
    line("  exact", inet_ntop(family, bytes, text, length + 1) == text);
    line("  short", inet_ntop(family, bytes, text, length) != 0);
    put("  short");
    erred();
    WSASetLastError(MARK);
    line("  wshort", InetNtopW(family, bytes, wide, length) != 0);
    put("  wshort");
    erred();
}

void entry(void) {
    static const char *const fours[] = {
        "0.0.0.0", "255.255.255.255", "127.0.0.1", "1.2.3.4", "256.1.1.1", "1.2.3.256", "01.2.3.4", "1.02.3.4", "001.002.003.004",
        "0001.2.3.4", "00.0.0.0", "1.2.3", "1.2", "1", "1.2.3.4.5", "1.2.3.", ".1.2.3", "1..2.3", "0x1.2.3.4", "1.2.3.4 ", " 1.2.3.4",
        "1.2.3.4\t", "-1.2.3.4", "+1.2.3.4", "1.2.3.4x", "", "a.b.c.d", "010.1.1.1", "09.1.1.1", "1.2.3.4:80", "1.2.3.4/24", "4294967295", "1.2.3.4.", "1.2.3.04", "1.2.3.40000", "1.2.3.4 5",
    };
    static const char *const sixes[] = {
        "::", "::1", "1::", "1:2:3:4:5:6:7:8", "1:2:3:4:5:6:7", "1:2:3:4:5:6:7:8:9", "1:2:3:4:5:6:7::", "::2:3:4:5:6:7:8", "1::8",
        "1:2::7:8", "1::2::3", ":::", ":1:2:3:4:5:6:7", "1:2:3:4:5:6:7:", "ABCD:abcd:0:0:0:0:0:FfFf", "12345::", "00001::", "0000::0001",
        "g::", "1.2.3.4", "::1.2.3.4", "::ffff:1.2.3.4", "1:2:3:4:5:6:1.2.3.4", "1:2:3:4:5:1.2.3.4", "1:2:3:4:5:6:7:1.2.3.4", "::1.2.3",
        "::1.2.3.256", "::01.2.3.4", "1.2.3.4::", "::1.2.3.4:5", "::1%1", "::1%", "[::1]", "[::1]:80", " ::1", "::1 ", "::1/64", "",
        "::ffff:0:1.2.3.4", "fe80::200:5efe:1.2.3.4", "fe80::5efe:1.2.3.4", "1:0:0:2:0:0:0:3", "1:0:0:0:2:0:0:3",
        "1::2:", "1:2:3:", "::1.2.3.4.5", "1::g", "::g", "1:::2", "::12345", "1::2:12345", "::ffff:1.2.3", "1::2:3:4:5:6:7:8",
        "::0001.2.3.4", "::256.1.1.1", "1:2:3:4:5:6:1.2.3.4.5", "1:2:3:4:5:6:7:8::", "1:2:3:4:5:6:7.", "1.", "1:2::3:4:5:6:7:8",
    };
    static const unsigned char four_bytes[][4] = {{0, 0, 0, 0}, {127, 0, 0, 1}, {255, 255, 255, 255}, {10, 200, 3, 45}};
    static const W six_words[][8] = {
        {0, 0, 0, 0, 0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0, 1}, {1, 0, 0, 0, 0, 0, 0, 0}, {1, 2, 3, 4, 5, 6, 7, 8},
        {0x2001, 0xdb8, 0, 0, 0, 0, 0, 1}, {0x2001, 0xdb8, 0, 1, 1, 1, 1, 1}, {0x2001, 0, 0, 1, 0, 0, 0, 1}, {1, 0, 0, 2, 0, 0, 3, 4},
        {0, 0, 1, 0, 0, 1, 0, 0}, {0xABCD, 0xEF01, 0x10, 0x100, 0x1000, 1, 0xf, 0xff},
        {0, 0, 0, 0, 0, 0xffff, 0x0102, 0x0304}, {0, 0, 0, 0, 0, 0, 0x0102, 0x0304}, {0, 0, 0, 0, 0, 0, 0, 0x0304},
        {0, 0, 0, 0, 0, 0, 0x0102, 0}, {0, 0, 0, 0, 0xffff, 0, 0x0102, 0x0304}, {0, 0, 0, 0, 0, 1, 0x0102, 0x0304},
        {0, 0, 0, 0, 1, 0, 0x0102, 0x0304}, {0xfe80, 0, 0, 0, 0, 0x5efe, 0x0102, 0x0304}, {0xfe80, 0, 0, 0, 0x200, 0x5efe, 0x0102, 0x0304},
        {0xfe80, 0, 0, 0, 0x100, 0x5efe, 0x0102, 0x0304}, {1, 2, 3, 4, 0, 0x5efe, 0, 0}, {0, 0, 0, 0, 0, 0x5efe, 0x0102, 0x0304},
        {0, 0, 0, 0, 0, 0xffff, 0, 0}, {0x64, 0xff9b, 0, 0, 0, 0, 0x0102, 0x0304},
        {0, 0, 0, 0, 0, 0xffff, 0, 0x0304}, {0, 0, 0, 0, 0xffff, 0, 0, 0}, {0, 0, 0, 0, 0xffff, 0, 0, 0x0304},
        {0, 0, 0, 0, 0xffff, 0, 0x0102, 0}, {0xfe80, 0, 0, 0, 0, 0x5efe, 0, 0}, {0xfe80, 0, 0, 0, 0x200, 0x5efe, 0, 0x0304},
        {1, 0, 0, 0, 0, 0, 0x0102, 0x0304}, {0, 0, 0, 0, 0, 0xfffe, 0x0102, 0x0304}, {0, 0, 0, 0, 0xffff, 0xffff, 0x0102, 0x0304},
    };
    unsigned char bytes[16];
    char text[8];
    int i;
    int j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < (int)(sizeof fours / sizeof *fours); i++) {
        read_one(2, fours[i]);
    }
    for (i = 0; i < (int)(sizeof sixes / sizeof *sixes); i++) {
        read_one(23, sixes[i]);
    }
    for (i = 0; i < (int)(sizeof four_bytes / sizeof *four_bytes); i++) {
        write_one(2, four_bytes[i]);
    }
    for (i = 0; i < (int)(sizeof six_words / sizeof *six_words); i++) {
        for (j = 0; j < 8; j++) {
            bytes[j * 2] = (unsigned char)(six_words[i][j] >> 8);
            bytes[j * 2 + 1] = (unsigned char)six_words[i][j];
        }
        write_one(23, bytes);
    }
    WSASetLastError(MARK);
    line("family", (DWORD)inet_pton(0, "1.2.3.4", bytes));
    erred();
    WSASetLastError(MARK);
    line("wfamily", (DWORD)InetPtonW(99, (const W *)L"::1", bytes));
    erred();
    WSASetLastError(MARK);
    line("null text", (DWORD)inet_pton(2, 0, bytes));
    erred();
    WSASetLastError(MARK);
    line("null out", (DWORD)inet_pton(2, "1.2.3.4", 0));
    erred();
    WSASetLastError(MARK);
    line("nfamily", inet_ntop(0, bytes, text, 8) != 0);
    erred();
    WSASetLastError(MARK);
    line("nnull bytes", inet_ntop(2, 0, text, 8) != 0);
    erred();
    WSASetLastError(MARK);
    line("nnull text", inet_ntop(2, bytes, 0, 8) != 0);
    erred();
    WSASetLastError(MARK);
    line("nzero", inet_ntop(2, bytes, text, 0) != 0);
    erred();
    ExitProcess(42);
}
