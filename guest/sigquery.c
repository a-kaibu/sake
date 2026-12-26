/*
 * CryptQueryObject で Authenticode の署名の付いたファイルを開き、CryptMsgClose と CertCloseStore で閉じる。署名の無いファイル・
 * PE でないファイル・無いファイル・求める種類の違うときの答えも出す。出力: 一行ずつ「名前=値」。
 */
#include "signed.h"

static void attempt(const char *name, DWORD kind, const void *object, DWORD content, DWORD format) {
    QUERIED found = {0x55u, 0x55u, 0x55u, (HANDLE)0x55, (HANDLE)0x55};
    SetLastError(0x55u);
    BOOL ok = CryptQueryObject(kind, object, content, format, 0, &found.encoding, &found.content, &found.format, &found.store,
                               &found.msg, NULL);
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" ok", (DWORD)ok);
    line(" error", error);
    line(" encoding", found.encoding);
    line(" content", found.content);
    line(" format", found.format);
    line(" store", found.store == NULL ? 0u : found.store == (HANDLE)0x55 ? 0x55u : 1u);
    line(" msg", found.msg == NULL ? 0u : found.msg == (HANDLE)0x55 ? 0x55u : 1u);
    if (ok) {
        line(" msg_close", (DWORD)CryptMsgClose(found.msg));
        line(" store_close", (DWORD)CertCloseStore(found.store, 0));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    write_file("signed.exe", SIGNED, sizeof SIGNED);
    write_file("plain.exe", PLAIN, sizeof PLAIN);
    write_file("text.exe", (const unsigned char *)"not an image", 12);
    attempt("signed", QUERY_FILE, L"signed.exe", QUERY_EMBEDDED, QUERY_BINARY);
    attempt("signed_all", QUERY_FILE, L"signed.exe", 0x3ffeu, 0xeu);
    attempt("plain", QUERY_FILE, L"plain.exe", QUERY_EMBEDDED, QUERY_BINARY);
    attempt("text", QUERY_FILE, L"text.exe", QUERY_EMBEDDED, QUERY_BINARY);
    attempt("missing", QUERY_FILE, L"missing.exe", QUERY_EMBEDDED, QUERY_BINARY);
    write_file("empty.exe", PLAIN, 0);
    attempt("empty", QUERY_FILE, L"empty.exe", QUERY_EMBEDDED, QUERY_BINARY);
    attempt("other_content", QUERY_FILE, L"signed.exe", 0x2u, QUERY_BINARY);
    attempt("base64_only", QUERY_FILE, L"signed.exe", QUERY_EMBEDDED, 4u);
    const void *context = (const void *)0x55;
    BOOL ok = CryptQueryObject(QUERY_FILE, L"signed.exe", QUERY_EMBEDDED, QUERY_BINARY, 0, NULL, NULL, NULL, NULL, NULL, &context);
    line("context_only", (DWORD)ok);
    line("context", context == NULL ? 0u : context == (const void *)0x55 ? 0x55u : 1u);
    line("msg_close_null", (DWORD)CryptMsgClose(NULL));
    line("store_close_null", (DWORD)CertCloseStore(NULL, 0));
    DeleteFileA("signed.exe");
    DeleteFileA("plain.exe");
    DeleteFileA("text.exe");
    DeleteFileA("empty.exe");
    ExitProcess(42);
}
