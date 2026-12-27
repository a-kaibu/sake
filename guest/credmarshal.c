/*
 * 資格情報の名前への直し方 (advapi32 の CredMarshalCredentialA/W・CredUnmarshalCredentialA/W・
 * CredIsMarshaledCredentialA/W) と CredGetSessionTypes・CredFree の縦断シナリオ。各呼び出しの前に最後のエラーを
 * 1234 にする。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef unsigned short WCHAR;

IMPORT BOOL WINAPI CredMarshalCredentialA(DWORD kind, const void *credential, char **marshaled);
IMPORT BOOL WINAPI CredMarshalCredentialW(DWORD kind, const void *credential, WCHAR **marshaled);
IMPORT BOOL WINAPI CredUnmarshalCredentialA(const char *marshaled, DWORD *kind, void **credential);
IMPORT BOOL WINAPI CredUnmarshalCredentialW(const WCHAR *marshaled, DWORD *kind, void **credential);
IMPORT BOOL WINAPI CredIsMarshaledCredentialA(const char *marshaled);
IMPORT BOOL WINAPI CredIsMarshaledCredentialW(const WCHAR *marshaled);
IMPORT BOOL WINAPI CredGetSessionTypes(DWORD count, DWORD *persists);
IMPORT void WINAPI CredFree(void *buffer);

#define MARK 1234u

typedef struct {
    DWORD size;
    BYTE hash[20];
} CERT;

typedef struct {
    const void *name;
} USER;

typedef struct {
    DWORD size;
    BYTE *data;
} BLOB;

/* 最後のエラーと答え。 */
static void answer(const char *name, BOOL returned) {
    DWORD error = GetLastError();
    put(name);
    line(".returned", (DWORD)returned);
    put(name);
    line(".error", error);
}

/* バイトの並びを 16 進で書く。 */
static void bytes(const char *name, const BYTE *data, DWORD count) {
    static const char digits[] = "0123456789abcdef";
    DWORD i;
    put(name);
    put("=");
    for (i = 0; i < count; i++) {
        char pair[3];
        pair[0] = digits[data[i] >> 4];
        pair[1] = digits[data[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

/* 単位の並びを、印字できる ASCII はそのまま、他は <16 進 4 桁> で書く。 */
static void unit(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[7];
    if (value >= 0x20 && value < 0x7f) {
        text[0] = (char)value;
        text[1] = 0;
    } else {
        text[0] = '<';
        text[1] = digits[(value >> 12) & 15];
        text[2] = digits[(value >> 8) & 15];
        text[3] = digits[(value >> 4) & 15];
        text[4] = digits[value & 15];
        text[5] = '>';
        text[6] = 0;
    }
    put(text);
}

static void narrow(const char *name, const WCHAR *text) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; text[i] != 0 && i < 128; i++) {
        unit(text[i]);
    }
    put("\r\n");
}

static void ansi_text(const char *name, const char *text) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; text[i] != 0 && i < 128; i++) {
        unit((BYTE)text[i]);
    }
    put("\r\n");
}

static void marshal(const char *name, DWORD kind, const void *credential) {
    WCHAR *wide = (WCHAR *)(SIZE_T)1;
    char *ansi = (char *)(SIZE_T)1;
    BOOL returned;
    SetLastError(MARK);
    returned = CredMarshalCredentialW(kind, credential, &wide);
    answer(name, returned);
    if (returned) {
        narrow(name, wide);
        CredFree(wide);
    } else {
        put(name);
        line(".out", (DWORD)(SIZE_T)wide);
    }
    SetLastError(MARK);
    returned = CredMarshalCredentialA(kind, credential, &ansi);
    answer(name, returned);
    if (returned) {
        ansi_text(name, ansi);
        CredFree(ansi);
    }
}

static void unmarshal(const char *name, const char *text) {
    WCHAR wide[128];
    void *credential = (void *)(SIZE_T)1;
    DWORD kind = 0x55, i = 0;
    BOOL returned;
    while (text[i] != 0) {
        wide[i] = (BYTE)text[i];
        i++;
    }
    wide[i] = 0;
    put(name);
    ansi_text(".text", text);
    SetLastError(MARK);
    returned = CredIsMarshaledCredentialW(wide);
    answer(name, returned);
    SetLastError(MARK);
    returned = CredIsMarshaledCredentialA(text);
    answer(name, returned);
    SetLastError(MARK);
    returned = CredUnmarshalCredentialW(wide, &kind, &credential);
    answer(name, returned);
    put(name);
    line(".kind", kind);
    if (!returned) {
        put(name);
        line(".out", (DWORD)(SIZE_T)credential);
        return;
    }
    if (kind == 1) {
        const CERT *cert = credential;
        put(name);
        line(".size", cert->size);
        bytes(name, cert->hash, 20);
    } else if (kind == 2 || kind == 4) {
        const USER *user = credential;
        const WCHAR *units = user->name;
        DWORD count = 0;
        while (units[count] != 0) {
            count++;
        }
        put(name);
        line(".offset", (DWORD)((const BYTE *)units - (const BYTE *)credential));
        bytes(name, (const BYTE *)units, count * 2);
    } else if (kind == 3 || kind == 5) {
        const BLOB *blob = credential;
        put(name);
        line(".size", blob->size);
        put(name);
        line(".offset", (DWORD)(blob->data - (const BYTE *)credential));
        bytes(name, blob->data, blob->size);
    }
    CredFree(credential);
    kind = 0x55;
    SetLastError(MARK);
    returned = CredUnmarshalCredentialA(text, &kind, &credential);
    answer(name, returned);
    if (returned) {
        if (kind == 2 || kind == 4) {
            const USER *user = credential;
            put(name);
            ansi_text(".ansi", user->name);
        }
        CredFree(credential);
    }
}

static void session_types(const char *name, DWORD count) {
    DWORD persists[10];
    DWORD i;
    BOOL returned;
    for (i = 0; i < 10; i++) {
        persists[i] = 0x55;
    }
    SetLastError(MARK);
    returned = CredGetSessionTypes(count, persists);
    answer(name, returned);
    bytes(name, (const BYTE *)persists, sizeof(persists));
}

void entry(void) {
    CERT cert;
    USER user;
    BLOB blob;
    BYTE data[8];
    WCHAR wide[8];
    DWORD i, kind;
    void *credential;
    BOOL returned;

    out = GetStdHandle(STD_OUTPUT_HANDLE);

    cert.size = sizeof(cert);
    for (i = 0; i < 20; i++) {
        cert.hash[i] = 0;
    }
    marshal("cert.zero", 1, &cert);
    cert.hash[0] = 255;
    marshal("cert.first", 1, &cert);
    for (i = 0; i < 20; i++) {
        cert.hash[i] = (BYTE)(i * 13 + 1);
    }
    marshal("cert.ramp", 1, &cert);
    cert.size = 0;
    marshal("cert.size0", 1, &cert);
    cert.size = 23;
    marshal("cert.size23", 1, &cert);
    cert.size = 100;
    marshal("cert.size100", 1, &cert);

    user.name = L"t";
    marshal("user.t", 2, &user);
    user.name = L"test1";
    marshal("user.test1", 2, &user);
    wide[0] = 0x3042;
    wide[1] = 'a';
    wide[2] = 0;
    user.name = wide;
    marshal("user.kana", 2, &user);
    user.name = L"";
    marshal("user.empty", 2, &user);
    user.name = 0;
    marshal("user.null", 2, &user);

    for (i = 0; i < 8; i++) {
        data[i] = (BYTE)(0xf8 + i);
    }
    blob.data = data;
    blob.size = 1;
    marshal("blob.1", 3, &blob);
    blob.size = 2;
    marshal("blob.2", 3, &blob);
    blob.size = 3;
    marshal("blob.3", 3, &blob);
    blob.size = 8;
    marshal("blob.8", 3, &blob);
    blob.size = 0;
    marshal("blob.0", 3, &blob);
    marshal("kind.0", 0, &cert);
    blob.data = data;
    blob.size = 2;
    user.name = L"test1";
    marshal("kind.4", 4, &user);
    marshal("kind.5", 5, &blob);
    marshal("kind.6", 6, &cert);
    marshal("kind.99", 99, &cert);
    marshal("credential.null", 1, 0);

    unmarshal("u.empty", "");
    unmarshal("u.at", "@");
    unmarshal("u.atat", "@@");
    unmarshal("u.atatat", "@@@");
    unmarshal("u.plain", "plain");
    unmarshal("u.kindA", "@@A");
    unmarshal("u.kindE", "@@E");
    unmarshal("u.kindminus", "@@-");
    unmarshal("u.cert", "@@BXlmblBAAAAAAAAAAAAAAAAAAAAA");
    unmarshal("u.certlong", "@@BAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    unmarshal("u.certshort", "@@BAAAAAAAAAAAAAAAAAAAAAAAAAA");
    unmarshal("u.certlast", "@@BAAAAAAAAAAAAAAAAAAAAAAAAAA-");
    unmarshal("u.certbad", "@@BAAAAAAAAAAAAAAAAAAAAAAAAAA+");
    unmarshal("u.user", "@@CEAAAAA0BQZAw");
    unmarshal("u.userbits", "@@CEAAAAA0BQZA-");
    unmarshal("u.userlong", "@@CEAAAAA0BQZAAA");
    unmarshal("u.userzero", "@@CAAAAAA");
    unmarshal("u.userzerolong", "@@CAAAAAA0BA");
    unmarshal("u.userodd", "@@CBAAAAA0B");
    unmarshal("u.userthree", "@@CDAAAAA0BQZ");
    unmarshal("u.usernul", "@@CEAAAAAAAAAAA");
    unmarshal("u.userhuge", "@@CA-----0BQZAMHA0BA");
    unmarshal("u.usershortsize", "@@CCAA");
    unmarshal("u.blob", "@@DBAAAAA4P");
    unmarshal("u.blobzero", "@@DAAAAAA");
    unmarshal("u.blobhighbits", "@@DBAAAAA4-");
    unmarshal("u.lower", "@@ccAAAAA0BA");

    unmarshal("u.blobmark", "@@D\007\010\014\n\rBAAAAA4D");
    unmarshal("u.blobmarkzero", "@@D\007\010\014\n\rAAAAAA");
    unmarshal("u.blobmarkonly", "@@D\007\010\014\n\r");
    unmarshal("u.blobmarkswapped", "@@D\010\007\014\n\rBAAAAA4D");
    unmarshal("u.blobmarklong", "@@D\007\010\014\n\rBAAAAA4DA");
    unmarshal("u.packed", "@@EKAAAAA0BQZAMHA0BQMAA");
    unmarshal("u.system", "@@F\010\007\014\n\rCAAAAA4nP");
    unmarshal("u.systemswapped", "@@F\007\010\014\n\rCAAAAA4nP");
    unmarshal("u.systemplain", "@@FCAAAAA4nP");

    SetLastError(MARK);
    answer("is.nullw", CredIsMarshaledCredentialW(0));
    SetLastError(MARK);
    answer("is.nulla", CredIsMarshaledCredentialA(0));
    kind = 0x55;
    credential = (void *)(SIZE_T)1;
    SetLastError(MARK);
    returned = CredUnmarshalCredentialW(0, &kind, &credential);
    answer("unmarshal.nulltext", returned);
    line("unmarshal.nulltext.kind", kind);
    line("unmarshal.nulltext.out", (DWORD)(SIZE_T)credential);
    session_types("types.0", 0);
    session_types("types.1", 1);
    session_types("types.7", 7);
    session_types("types.8", 8);
    session_types("types.10", 10);
    SetLastError(MARK);
    answer("types.null", CredGetSessionTypes(7, 0));
    SetLastError(MARK);
    answer("types.null0", CredGetSessionTypes(0, 0));

    SetLastError(MARK);
    CredFree(0);
    line("free.null.error", GetLastError());

    ExitProcess(42);
}
