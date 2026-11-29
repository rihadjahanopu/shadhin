#include "bangla_core.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    BanglaEngine *engine = bangla_engine_new();
    assert(engine != NULL);

    const char *word = "suru";
    BanglaOutput out = {0};
    for (size_t i = 0; word[i] != '\0'; ++i) {
        BanglaKeyEvent ev = {
            .keyval = BANGLA_KEY_CHAR,
            .ascii = (uint8_t)word[i],
            .modifiers = 0,
            .is_press = 1,
        };
        out = bangla_engine_process_key(engine, ev);
        assert(out.status == BANGLA_OK);
        assert(out.consume == 1);
    }

    assert(out.candidate_count >= 1);
    size_t cand_len = 0;
    const uint8_t *cand0 = bangla_engine_get_candidate(engine, 0, &cand_len);
    assert(cand0 != NULL);
    assert(cand_len == strlen("\xe0\xa6\xb6\xe0\xa7\x81\xe0\xa6\xb0\xe0\xa7\x81"));
    assert(memcmp(cand0, "\xe0\xa6\xb6\xe0\xa7\x81\xe0\xa6\xb0\xe0\xa7\x81", cand_len) == 0);

    BanglaOutput committed = bangla_engine_commit_preedit(engine);
    assert(committed.status == BANGLA_OK);
    assert(committed.commit_len == cand_len);
    assert(memcmp(committed.commit_utf8, "\xe0\xa6\xb6\xe0\xa7\x81\xe0\xa6\xb0\xe0\xa7\x81", cand_len) == 0);

    bangla_engine_free(engine);
    printf("C ABI smoke test passed.\n");
    return 0;
}
