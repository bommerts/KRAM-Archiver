/* KRAM: show the literals and matches chosen for the block in progress. */
#include "deflate.h"

unsigned kram_deflate_symbols(z_streamp strm, const unsigned char **symbols) {
    deflate_state *s = strm->state;
    *symbols = s->sym_buf;
    return s->sym_next;
}
