/*
 * A stand-in for MinGW's windres that turns backslashes in file arguments
 * into forward slashes, then runs the real windres (REAL, set when this is
 * compiled).
 *
 * windres hands its input to the C preprocessor through a command line that
 * it splits itself, and that splitting treats a backslash as an escape: a path
 * like D:\a\sdroxide\target\...\x.rc reaches cc1 as D:asdroxidetarget...x.rc.
 * Build scripts that call windres with OUT_DIR paths (turso_sdk_kit, pulled in
 * by Burn's autotune cache through cubecl) fail on that. Windows accepts
 * forward slashes in paths, so rewriting them is enough. Options (anything
 * starting with '-') are passed on untouched.
 */
#include <process.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv)
{
    const char **args = calloc((size_t)argc + 1, sizeof *args);
    if (!args)
        return 1;
    args[0] = "\"" REAL "\"";
    for (int i = 1; i < argc; i++) {
        const char *in = argv[i];
        size_t n = strlen(in);
        /* _spawnv joins the arguments with spaces, so each is quoted. */
        char *out = malloc(n + 3);
        if (!out)
            return 1;
        out[0] = '"';
        for (size_t j = 0; j < n; j++)
            out[j + 1] = (in[0] != '-' && in[j] == '\\') ? '/' : in[j];
        out[n + 1] = '"';
        out[n + 2] = '\0';
        args[i] = out;
    }
    intptr_t rc = _spawnv(_P_WAIT, REAL, args);
    if (rc < 0) {
        perror("windres-slashes: " REAL);
        return 1;
    }
    return (int)rc;
}
