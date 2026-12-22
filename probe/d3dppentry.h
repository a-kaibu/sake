void entry(void) {
    static const char *const DEFINES[] = {"EXT", "3", "EXT2", "", "EXT3", NULL, "EXT4", "a  b", NULL, NULL};
    const char *line = GetCommandLineA();
    DWORD i, k, from = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; line[i] != 0; i++) { if (line[i] >= '0' && line[i] <= '9') from = from * 10 + line[i] - '0'; else from = 0; }
    for (i = from; i < sizeof SOURCES / sizeof SOURCES[0]; i++) {
        void *code = (void *)0, *errors = (void *)0; DWORD result;
        for (k = 0; SOURCES[i][k] != 0; k++) {}
        hex(i); flush(); opens = closes = 0;
        result = D3DPreprocess(SOURCES[i], k, i % 2 ? "n.hlsl" : NULL, DEFINES, &handler, &code, &errors);
        say(" ->"); hex(result); if (opens) { say(" files"); hex(opens); hex(closes); }
        show_text("\r\n  code", code); show_text("\r\n  errors", errors); say("\r\n"); flush();
    }
    ExitProcess(42);
}
