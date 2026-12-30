/*
 * NCryptEncrypt と NCryptDecrypt (RSA)。鍵は決まった並びを取り込む。暗号文は詰め物の乱数で毎回違うので、
 * 復号して戻った中身だけを書く。詰め物の無い暗号文は決まるので、そのまま比べる。
 *
 * 行の `=状態` は SECURITY_STATUS、`!値` は変わった最後のエラー。続きは要る大きさと、出力先の様子。
 */
#include "row.h"
#include "bcryptsign_data.h"

typedef long SECURITY_STATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef SECURITY_STATUS(WINAPI *Open)(void **provider, const WORD *name, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Create)(void *provider, void **key, const WORD *algorithm, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Import)(void *provider, void *wrap, const WORD *type, void *parameters, void **key, const unsigned char *blob, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Crypt)(void *key, const unsigned char *in, DWORD in_length, void *padding, unsigned char *out, DWORD length, DWORD *result, DWORD flags);

static Open open_provider;
static Create create_key;
static Import import_key;
static Crypt encrypt;
static Crypt decrypt;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(PROVIDER, 'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', ' ', 'K', 'e', 'y', ' ', 'S', 't', 'o', 'r', 'a', 'g', 'e', ' ', 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r');
W(RSA_NAME, 'R', 'S', 'A');
W(P256_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(RSAPUBLIC, 'R', 'S', 'A', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(RSAPRIVATE, 'R', 'S', 'A', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(SHA1_NAME, 'S', 'H', 'A', '1');
W(SHA256_NAME, 'S', 'H', 'A', '2', '5', '6');
W(SHA384_NAME, 'S', 'H', 'A', '3', '8', '4');
W(SHA512_NAME, 'S', 'H', 'A', '5', '1', '2');
W(MD5_NAME, 'M', 'D', '5');
W(SHA1_LOWER, 's', 'h', 'a', '1');
W(NONSENSE, 'N', 'O', 'P', 'E');

typedef struct {
    const WORD *algorithm;
    const unsigned char *label;
    DWORD label_length;
} OAEP;

#define NONE 1u
#define PKCS1 2u
#define OAEP_PADDING 4u
#define SILENT 0x40u

static unsigned char input[512];
static unsigned char output[600];
static unsigned char sealed[600];
static unsigned char opened[600];

/* 呼び出し一つ。`room` が 0x10000 なら出力先は NULL。戻りは書いた長さ。 */
static DWORD tried(const char *label, Crypt call, void *key, const unsigned char *in, DWORD in_length, void *padding, unsigned char *out, DWORD room, DWORD flags) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(output); at++) {
        out[at] = 0x5A;
    }
    add_text(label);
    SetLastError(MARK);
    SECURITY_STATUS status = call(key, in, in_length, padding, room == 0x10000 ? NULL : out, room == 0x10000 ? 0 : room, &result, flags);
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
    add(' ');
    add_number(result);
    DWORD written = 0;
    for (DWORD at = 0; at < sizeof(output); at++) {
        if (out[at] != 0x5A) {
            written = at + 1;
        }
    }
    add(' ');
    add_text(written == 0 ? "untouched" : "written");
    finish();
    return status == 0 && room != 0x10000 ? result : 0;
}

static void shown(const char *label, const unsigned char *bytes, DWORD length) {
    add_text(label);
    add(' ');
    add_number(length);
    add(' ');
    for (DWORD at = 0; at < length && at < 32; at++) {
        add_hex(bytes[at], 2);
    }
    finish();
}

/* 暗号化して、同じ詰め物で復号する。 */
static void round(const char *label, void *key, DWORD in_length, void *padding, DWORD flags) {
    DWORD length = tried(label, encrypt, key, input, in_length, padding, sealed, 512, flags);
    if (length == 0) {
        return;
    }
    DWORD back = tried(label, decrypt, key, sealed, length, padding, opened, 512, flags);
    shown(label, opened, back);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ncrypt = LoadLibraryA("ncrypt.dll");
#define LOAD(name, type, symbol) name = (type)GetProcAddress(ncrypt, symbol)
    LOAD(open_provider, Open, "NCryptOpenStorageProvider");
    LOAD(create_key, Create, "NCryptCreatePersistedKey");
    LOAD(import_key, Import, "NCryptImportKey");
    LOAD(encrypt, Crypt, "NCryptEncrypt");
    LOAD(decrypt, Crypt, "NCryptDecrypt");
    void *provider = NULL, *key = NULL, *public_key = NULL, *curve = NULL, *unfinished = NULL;
    open_provider(&provider, PROVIDER, 0);
    import_key(provider, NULL, RSAPRIVATE, NULL, &key, RSA_PRIVATE, sizeof(RSA_PRIVATE), 0);
    import_key(provider, NULL, RSAPUBLIC, NULL, &public_key, RSA_PUBLIC, sizeof(RSA_PUBLIC), 0);
    create_key(provider, &curve, P256_NAME, NULL, 0, 0);
    create_key(provider, &unfinished, RSA_NAME, NULL, 0, 0);
    for (DWORD at = 0; at < sizeof(input); at++) {
        input[at] = (unsigned char)(at * 7 + 1);
    }
    input[0] = 0;

    OAEP sha1 = {SHA1_NAME, NULL, 0};
    OAEP sha256 = {SHA256_NAME, NULL, 0};
    OAEP sha384 = {SHA384_NAME, NULL, 0};
    OAEP sha512 = {SHA512_NAME, NULL, 0};
    OAEP md5 = {MD5_NAME, NULL, 0};
    OAEP labelled = {SHA256_NAME, (const unsigned char *)"label", 5};
    OAEP other = {SHA256_NAME, (const unsigned char *)"other", 5};
    OAEP lower = {SHA1_LOWER, NULL, 0};
    OAEP unknown = {NONSENSE, NULL, 0};
    OAEP unnamed = {NULL, NULL, 0};
    OAEP dangling = {SHA256_NAME, NULL, 5};

    /* 詰め物ごとの往復と、入る中身の長さの境 (鍵は 1024 ビット)。 */
    round("none128", key, 128, NULL, NONE);
    round("none127", key, 127, NULL, NONE);
    round("none129", key, 129, NULL, NONE);
    round("none0", key, 0, NULL, NONE);
    round("pkcs10", key, 0, NULL, PKCS1);
    round("pkcs1", key, 16, NULL, PKCS1);
    round("pkcs1max", key, 117, NULL, PKCS1);
    round("pkcs1over", key, 118, NULL, PKCS1);
    round("oaep0", key, 0, &sha1, OAEP_PADDING);
    round("oaepsha1", key, 16, &sha1, OAEP_PADDING);
    round("oaepsha1max", key, 86, &sha1, OAEP_PADDING);
    round("oaepsha1over", key, 87, &sha1, OAEP_PADDING);
    round("oaepsha256max", key, 62, &sha256, OAEP_PADDING);
    round("oaepsha256over", key, 63, &sha256, OAEP_PADDING);
    round("oaepsha384", key, 30, &sha384, OAEP_PADDING);
    round("oaepsha384over", key, 31, &sha384, OAEP_PADDING);
    round("oaepsha512", key, 0, &sha512, OAEP_PADDING);
    round("oaepmd5", key, 16, &md5, OAEP_PADDING);
    round("oaeplabel", key, 16, &labelled, OAEP_PADDING);
    round("oaeplower", key, 16, &lower, OAEP_PADDING);
    round("oaepunknown", key, 16, &unknown, OAEP_PADDING);
    round("oaepunnamed", key, 16, &unnamed, OAEP_PADDING);
    round("oaepdangling", key, 16, &dangling, OAEP_PADDING);
    round("oaepnoinfo", key, 16, NULL, OAEP_PADDING);
    round("pkcs1info", key, 16, &sha1, PKCS1);
    round("silent", key, 16, NULL, PKCS1 | SILENT);
    round("flags0", key, 16, NULL, 0);
    round("flags3", key, 16, NULL, NONE | PKCS1);
    round("flags6", key, 16, &sha1, PKCS1 | OAEP_PADDING);
    round("flags8", key, 16, NULL, 8);
    round("flags10", key, 16, NULL, 0x10);
    round("silentonly", key, 16, NULL, SILENT);

    /* 決まった暗号文。 */
    DWORD length = tried("fixed", encrypt, key, input, 128, NULL, sealed, 512, NONE);
    shown("fixed", sealed, length);
    length = tried("publicfixed", encrypt, public_key, input, 128, NULL, sealed, 512, NONE);
    shown("publicfixed", sealed, length);
    for (DWORD at = 0; at < 128; at++) {
        opened[at] = 0xFF;
    }
    tried("over", encrypt, key, opened, 128, NULL, sealed, 512, NONE);
    tried("overd", decrypt, key, opened, 128, NULL, sealed, 512, NONE);

    /* 壊れた暗号文と、違う詰め物や札。 */
    for (DWORD at = 0; at < 128; at++) {
        opened[at] = 1;
    }
    tried("junkpkcs1", decrypt, key, opened, 128, NULL, output, 512, PKCS1);
    tried("junkoaep", decrypt, key, opened, 128, &sha1, output, 512, OAEP_PADDING);
    tried("junknone", decrypt, key, opened, 128, NULL, output, 512, NONE);
    tried("short", decrypt, key, opened, 127, NULL, output, 512, PKCS1);
    tried("long", decrypt, key, opened, 129, NULL, output, 512, PKCS1);
    tried("empty", decrypt, key, opened, 0, NULL, output, 512, PKCS1);
    length = tried("labelled", encrypt, key, input, 16, &labelled, sealed, 512, OAEP_PADDING);
    tried("otherlabel", decrypt, key, sealed, length, &other, output, 512, OAEP_PADDING);
    tried("otherhash", decrypt, key, sealed, length, &sha1, output, 512, OAEP_PADDING);

    /* 出力先の大きさ。 */
    static const DWORD rooms[] = {0x10000, 0, 1, 15, 16, 17, 127, 128, 129};
    for (DWORD at = 0; at < 9; at++) {
        add_text("room ");
        add_number(rooms[at]);
        finish();
        tried("enc", encrypt, key, input, 16, NULL, sealed, rooms[at], PKCS1);
        tried("encnone", encrypt, key, input, 128, NULL, sealed, rooms[at], NONE);
        tried("encover", encrypt, key, input, 118, NULL, sealed, rooms[at], PKCS1);
    }
    length = tried("seal", encrypt, key, input, 16, NULL, sealed, 512, PKCS1);
    DWORD sealed_oaep = length;
    for (DWORD at = 0; at < 9; at++) {
        add_text("room ");
        add_number(rooms[at]);
        finish();
        tried("dec", decrypt, key, sealed, sealed_oaep, NULL, output, rooms[at], PKCS1);
        tried("decnone", decrypt, key, input, 128, NULL, output, rooms[at], NONE);
        tried("decjunk", decrypt, key, input, 128, NULL, output, rooms[at], PKCS1);
    }

    /* 鍵の種類と状態。 */
    tried("publicdec", decrypt, public_key, input, 128, NULL, output, 512, NONE);
    tried("publicsize", decrypt, public_key, input, 128, NULL, output, 0x10000, PKCS1);
    tried("publicenc", encrypt, public_key, input, 16, NULL, output, 512, PKCS1);
    tried("curveenc", encrypt, curve, input, 16, NULL, output, 512, PKCS1);
    tried("curvedec", decrypt, curve, input, 16, NULL, output, 512, PKCS1);
    tried("unfinished", encrypt, unfinished, input, 16, NULL, output, 512, PKCS1);
    tried("unfinisheddec", decrypt, unfinished, input, 16, NULL, output, 512, PKCS1);
    tried("nullin", encrypt, key, NULL, 16, NULL, output, 512, PKCS1);
    tried("nullin0", encrypt, key, NULL, 0, NULL, output, 512, PKCS1);
    tried("nulldec", decrypt, key, NULL, 128, NULL, output, 512, PKCS1);
    tried("badflagsroom", encrypt, key, input, 16, NULL, output, 1, 0x10);
    add_text("noresult=");
    SetLastError(MARK);
    add_number((DWORD)encrypt(key, input, 16, NULL, output, 512, NULL, PKCS1));
    add_error(GetLastError());
    finish();
    /* 途中まで書く出力先と、法以上の数。 */
    length = tried("partial", encrypt, key, input, 16, NULL, sealed, 512, PKCS1);
    tried("part", decrypt, key, sealed, length, NULL, output, 5, PKCS1);
    shown("part", output, 16);
    tried("partoaep", encrypt, key, input, 16, &sha1, sealed, 512, OAEP_PADDING);
    tried("partoaepd", decrypt, key, sealed, 128, &sha1, output, 5, OAEP_PADDING);
    shown("partoaepd", output, 16);
    for (DWORD at = 0; at < 128; at++) {
        opened[at] = 0xFF;
    }
    length = tried("over", encrypt, key, opened, 128, NULL, sealed, 512, NONE);
    shown("over", sealed, length);
    length = tried("overd", decrypt, key, opened, 128, NULL, output, 512, NONE);
    shown("overd", output, length);
    length = tried("junknone", decrypt, key, input, 128, NULL, output, 512, NONE);
    shown("junknone", output, length);
    for (DWORD at = 0; at < 128; at++) {
        opened[at] = 0;
    }
    opened[127] = 1;
    length = tried("one", encrypt, key, opened, 128, NULL, sealed, 512, NONE);
    shown("one", sealed + 96, 32);
    /* 旗の組と、padding info の有無、鍵の状態。0x20 と padding info の組は測っただけで扱わないので入れない。 */
    static const DWORD flags[] = {0, 1, 2, 4, 5, 6, 8, 9, 10, 12, 0x10, 0x20, 0x22, 0x40, 0x41, 0x48, 0x100, 0x102};
    void *keys[4] = {key, public_key, curve, unfinished};
    static const char *const names[4] = {"private", "public", "curve", "unfinished"};
    for (DWORD which = 0; which < 4; which++) {
        for (DWORD at = 0; at < sizeof(flags) / sizeof(flags[0]); at++) {
            add_text(names[which]);
            add(' ');
            add_number(flags[at]);
            finish();
            tried("e", encrypt, keys[which], input, 16, NULL, output, 512, flags[at]);
            tried("d", decrypt, keys[which], input, 128, NULL, output, 0x10000, flags[at]);
            tried("dshort", decrypt, keys[which], input, 16, NULL, output, 512, flags[at]);
            /* 0x10 (NCRYPT_PAD_CIPHER_FLAG) の padding info は別の構造体なので、x64 の Windows は OAEP の情報を渡すと
             * access violation で落ちる。x64 では呼ばない。 */
            if ((flags[at] & 0x20) == 0 && (sizeof(void *) == 4 || flags[at] != 0x10)) {
                tried("ei", encrypt, keys[which], input, 16, &sha1, output, 512, flags[at]);
                tried("di", decrypt, keys[which], input, 128, &sha1, output, 512, flags[at]);
            }
        }
    }
    tried("nokey", encrypt, NULL, input, 16, NULL, output, 512, PKCS1);
    tried("nokeynoresult", decrypt, NULL, input, 16, NULL, output, 512, 0x10);
    tried("provider", encrypt, provider, input, 16, NULL, output, 512, PKCS1);
    ExitProcess(42);
}
