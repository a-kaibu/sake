/*
 * x64 のアプリが使う bcrypt のハッシュ: MD5・SHA-1・SHA-2 と、その HMAC の提供者を開き、性質を読み、ハッシュを作って
 * データを足し、値を取り出して壊す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef void *BCRYPT_HANDLE;

IMPORT LONG WINAPI BCryptOpenAlgorithmProvider(BCRYPT_HANDLE *algorithm, const unsigned short *name, const unsigned short *provider, DWORD flags);
IMPORT LONG WINAPI BCryptCloseAlgorithmProvider(BCRYPT_HANDLE algorithm, DWORD flags);
IMPORT LONG WINAPI BCryptGetProperty(BCRYPT_HANDLE object, const unsigned short *name, void *out, DWORD room, DWORD *result, DWORD flags);
IMPORT LONG WINAPI BCryptCreateHash(BCRYPT_HANDLE algorithm, BCRYPT_HANDLE *hash, void *object, DWORD object_len, void *secret, DWORD secret_len, DWORD flags);
IMPORT LONG WINAPI BCryptHashData(BCRYPT_HANDLE hash, const void *data, DWORD length, DWORD flags);
IMPORT LONG WINAPI BCryptFinishHash(BCRYPT_HANDLE hash, void *out, DWORD length, DWORD flags);
IMPORT LONG WINAPI BCryptDestroyHash(BCRYPT_HANDLE hash);

static unsigned char object[2048];
static unsigned char data[200000];
static unsigned char value[64];
static unsigned char key[200];

static void text_line(const char *name, const char *text) {
    put(name);
    put("=");
    put(text);
    put("\r\n");
}

static void digest(const char *label, DWORD length) {
    DWORD i;
    static char text[129];
    for (i = 0; i < length; i++) {
        text[2 * i] = "0123456789abcdef"[value[i] >> 4];
        text[2 * i + 1] = "0123456789abcdef"[value[i] & 15];
    }
    text[2 * length] = 0;
    text_line(label, text);
}

static void one(const unsigned short *name, DWORD flags) {
    BCRYPT_HANDLE algorithm = NULL;
    BCRYPT_HANDLE hash = NULL;
    DWORD object_len = 0;
    DWORD length = 0;
    DWORD result = 0;
    line("open", (DWORD)BCryptOpenAlgorithmProvider(&algorithm, name, NULL, flags));
    line("object_size_only", (DWORD)BCryptGetProperty(algorithm, L"ObjectLength", NULL, 0, &result, 0));
    line("result", result);
    line("object_small", (DWORD)BCryptGetProperty(algorithm, L"ObjectLength", &object_len, 2, &result, 0));
    line("object", (DWORD)BCryptGetProperty(algorithm, L"ObjectLength", &object_len, sizeof(object_len), &result, 0));
    line("object_len", object_len);
    line("length", (DWORD)BCryptGetProperty(algorithm, L"HashDigestLength", &length, sizeof(length), &result, 0));
    line("digest_len", length);
    line("create", (DWORD)BCryptCreateHash(algorithm, &hash, object, object_len, flags ? key : NULL, flags ? sizeof(key) : 0, 0));
    line("data", (DWORD)BCryptHashData(hash, data, 0, 0));
    line("data", (DWORD)BCryptHashData(hash, data, 3, 0));
    line("data", (DWORD)BCryptHashData(hash, data + 3, sizeof(data) - 3, 0));
    line("finish_short", (DWORD)BCryptFinishHash(hash, value, length - 1, 0));
    line("finish", (DWORD)BCryptFinishHash(hash, value, length, 0));
    digest("value", length);
    line("data_after", (DWORD)BCryptHashData(hash, data, 3, 0));
    line("finish_after", (DWORD)BCryptFinishHash(hash, value, length, 0));
    line("destroy", (DWORD)BCryptDestroyHash(hash));
    line("create_without_object", (DWORD)BCryptCreateHash(algorithm, &hash, NULL, 0, flags ? key : NULL, flags ? 3 : 0, 0));
    line("finish", (DWORD)BCryptFinishHash(hash, value, length, 0));
    digest("empty", length);
    line("destroy", (DWORD)BCryptDestroyHash(hash));
    line("close", (DWORD)BCryptCloseAlgorithmProvider(algorithm, 0));
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(data); i++) {
        data[i] = (unsigned char)(i * 7);
    }
    for (i = 0; i < sizeof(key); i++) {
        key[i] = (unsigned char)(i + 1);
    }
    one(L"MD5", 0);
    one(L"SHA1", 0);
    one(L"SHA256", 0);
    one(L"SHA384", 0);
    one(L"SHA512", 0);
    one(L"SHA256", 8);
    one(L"SHA512", 8);
    one(L"MD5", 8);
    one(L"SHA1", 8);
    one(L"SHA384", 8);
    ExitProcess(42);
}
