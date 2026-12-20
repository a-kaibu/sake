/*
 * Windows ソケットの始まりと終わりの縦断シナリオ (ws2_32 の WSAStartup・WSACleanup・WSAGetLastError)。ネットワークの
 * 機能を持つ古いゲームは、起動で WSAStartup(2.2) を呼び、終わりで WSACleanup を呼ぶ。
 *
 * - start.<版>: WSAStartup の答え・最後のエラー・WSAGetLastError と、WSADATA の版・最高の版・説明・状態の文・
 *   ソケットの最大数・UDP の最大の大きさ (説明と状態は文字列で書く)。
 * - cleanup.<i>: WSACleanup の答えと WSAGetLastError (始めた数より多く呼んだとき)。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    unsigned short version;
    unsigned short high_version;
    char description[257];
    char system_status[129];
    unsigned short max_sockets;
    unsigned short max_udp;
    char *vendor_info;
} WSADATA;

IMPORT int WINAPI WSAStartup(unsigned short version, WSADATA *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT int WINAPI WSAGetLastError(void);

#define MARK 1234u

static void start(const char *label, unsigned short version) {
    WSADATA data;
    unsigned char *bytes = (unsigned char *)&data;
    DWORD i;
    int result;
    for (i = 0; i < sizeof data; i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    result = WSAStartup(version, &data);
    put("start.");
    put(label);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put(" wsa=");
    put_hex((DWORD)WSAGetLastError());
    put("\r\n");
    put("start.");
    put(label);
    put(".data version=");
    put_hex(data.version);
    put(" high=");
    put_hex(data.high_version);
    put(" max_sockets=");
    put_hex(data.max_sockets);
    put(" max_udp=");
    put_hex(data.max_udp);
    put(" vendor_null=");
    put_hex(data.vendor_info == NULL);
    put("\r\n");
    if (data.description[0] != (char)0xCC) {
        put("start.");
        put(label);
        put(".description=");
        data.description[256] = 0;
        put(data.description);
        put("\r\n");
        put("start.");
        put(label);
        put(".status=");
        data.system_status[128] = 0;
        put(data.system_status);
        put("\r\n");
    }
}

static void cleanup(const char *label) {
    int result;
    SetLastError(MARK);
    result = WSACleanup();
    put("cleanup.");
    put(label);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put(" wsa=");
    put_hex((DWORD)WSAGetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wsastart: start\r\n");
    cleanup("before");
    start("v2_2", 0x0202);
    start("v1_1", 0x0101);
    start("v2_0", 0x0002);
    start("v0_0", 0x0000);
    start("v3_3", 0x0303);
    cleanup("first");
    cleanup("second");
    cleanup("third");
    cleanup("fourth");
    cleanup("fifth");
    put("wsastart: exit\r\n");
    ExitProcess(42);
}
