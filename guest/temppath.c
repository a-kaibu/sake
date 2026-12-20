/*
 * 一時のディレクトリの名前の縦断シナリオ (kernel32 の GetTempPathA)。体験版は起動の初めに一時のファイルの置き場所を問う。
 *
 * 環境変数 TMP・TEMP・USERPROFILE を消したり置いたりして、どの変数が勝つか、末尾の区切りを足すか、存在しない
 * ディレクトリでもそのまま返すかを書く。続けて緩衝の大きさ (0、名前の長さ、名前の長さ + 1) ごとの戻り値・最後の
 * エラー・緩衝の中身を書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT DWORD WINAPI GetTempPathA(DWORD size, char *buffer);

#define MARK 1234u

static void fill(char *buffer, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        buffer[i] = '#';
    }
}

static void ask(const char *label) {
    char buffer[300];
    DWORD got, error;
    fill(buffer, sizeof(buffer));
    SetLastError(MARK);
    got = GetTempPathA(sizeof(buffer), buffer);
    error = GetLastError();
    put("path.");
    put(label);
    put(" returned=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" text=");
    if (got < sizeof(buffer)) {
        put(buffer);
    }
    put("\r\n");
}

static void sized(DWORD size) {
    char buffer[64];
    DWORD got, error, i;
    fill(buffer, sizeof(buffer));
    SetLastError(MARK);
    got = GetTempPathA(size, buffer);
    error = GetLastError();
    put("size.");
    put_hex(size);
    put(" returned=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" bytes=");
    for (i = 0; i < 16; i++) {
        char one[2];
        one[0] = buffer[i] == 0 ? '0' : buffer[i];
        one[1] = 0;
        put(one);
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("temppath: start\r\n");
    SetEnvironmentVariableA("TMP", NULL);
    SetEnvironmentVariableA("TEMP", NULL);
    SetEnvironmentVariableA("USERPROFILE", NULL);
    ask("none");
    SetEnvironmentVariableA("USERPROFILE", "C:\\SakeProfile");
    ask("userprofile");
    SetEnvironmentVariableA("TEMP", "C:\\SakeTemp");
    ask("temp");
    SetEnvironmentVariableA("TEMP", "C:\\SakeTemp\\");
    ask("temp_slash");
    SetEnvironmentVariableA("TMP", "C:\\SakeTmp");
    ask("tmp");
    SetEnvironmentVariableA("TMP", "c:/SakeTmp/Inner");
    ask("tmp_forward");
    SetEnvironmentVariableA("TMP", "");
    ask("tmp_empty");
    SetEnvironmentVariableA("TMP", NULL);
    SetEnvironmentVariableA("TEMP", NULL);
    SetEnvironmentVariableA("USERPROFILE", NULL);
    SetEnvironmentVariableA("TMP", "C:\\Sake");
    sized(0);
    sized(8);
    sized(9);
    sized(10);
    put("temppath: end\r\n");
    ExitProcess(42);
}
