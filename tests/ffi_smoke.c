#include "bangla_core.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    BanglaEngine *engine = bangla_engine_new();
    assert(engine != NULL);
    assert(bangla_engine_set_cache_dir(engine, "/tmp/bangla_ffi_smoke_cache") == BANGLA_OK);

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

    const char *lit_suru = "\xe0\xa6\xb8\xe0\xa7\x81\xe0\xa6\xb0\xe0\xa7\x81";  /* সুরু */
    const char *dict_suru = "\xe0\xa6\xb6\xe0\xa7\x81\xe0\xa6\xb0\xe0\xa7\x81"; /* শুরু */
    assert(out.candidate_count >= 2);
    size_t cand_len = 0;
    const uint8_t *cand0 = bangla_engine_get_candidate(engine, 0, &cand_len);
    assert(cand0 != NULL);
    assert(cand_len == strlen(lit_suru));
    assert(memcmp(cand0, lit_suru, cand_len) == 0);

    int found_dict_suru = 0;
    for (size_t i = 1; i < out.candidate_count; ++i) {
        size_t ci_len = 0;
        const uint8_t *ci = bangla_engine_get_candidate(engine, i, &ci_len);
        if (ci != NULL && ci_len == strlen(dict_suru) && memcmp(ci, dict_suru, ci_len) == 0) {
            found_dict_suru = 1;
            break;
        }
    }
    assert(found_dict_suru == 1);

    BanglaOutput committed = bangla_engine_commit_preedit(engine);
    assert(committed.status == BANGLA_OK);
    assert(committed.commit_len == cand_len);
    assert(memcmp(committed.commit_utf8, lit_suru, cand_len) == 0);

    /* Opting into Smart Non-Forcing Dictionary Mode promotes শুরু to #1. */
    const char *smart_ini =
        "layout=phonetic\nphonetic.character_mode_default=false\nphonetic.auto_correct=true\n";
    assert(bangla_engine_apply_config_ini_utf8(engine, (const uint8_t *)smart_ini, strlen(smart_ini)) == BANGLA_OK);
    for (size_t i = 0; word[i] != '\0'; ++i) {
        BanglaKeyEvent ev = {
            .keyval = BANGLA_KEY_CHAR,
            .ascii = (uint8_t)word[i],
            .modifiers = 0,
            .is_press = 1,
        };
        out = bangla_engine_process_key(engine, ev);
        assert(out.status == BANGLA_OK);
    }
    size_t sc_len = 0;
    const uint8_t *sc0 = bangla_engine_get_candidate(engine, 0, &sc_len);
    assert(sc0 != NULL && sc_len == strlen(dict_suru) && memcmp(sc0, dict_suru, sc_len) == 0);
    assert(bangla_engine_reset(engine).status == BANGLA_OK);

    const char *ini = "layout=phonetic\nphonetic.auto_correct=true\n";
    assert(bangla_engine_apply_config_ini_utf8(engine, (const uint8_t *)ini, strlen(ini)) == BANGLA_OK);
    assert(bangla_engine_add_autocorrect_rule(engine, "tyvm", "\xe0\xa6\xa7\xe0\xa6\xa8\xe0\xa7\x8d\xe0\xa6\xaf\xe0\xa6\xac\xe0\xa6\xbe\xe0\xa6\xa6") == BANGLA_OK);
    assert(bangla_engine_reload_default_config(engine) == BANGLA_OK);
    assert(bangla_engine_clear_user_data(engine) == BANGLA_OK);

    const char *phrase = "amar ";
    for (size_t i = 0; phrase[i] != '\0'; ++i) {
        BanglaKeyEvent kev = {
            .keyval = (phrase[i] == ' ') ? BANGLA_KEY_SPACE : BANGLA_KEY_CHAR,
            .ascii = (uint8_t)phrase[i],
            .modifiers = 0,
            .is_press = 1,
        };
        assert(bangla_engine_process_key(engine, kev).status == BANGLA_OK);
    }
    assert(bangla_engine_flush_cache(engine) == BANGLA_OK);
    uint64_t u_cnt = 0, b_cnt = 0, t_cnt = 0, bytes = 0;
    assert(bangla_engine_cache_stats(engine, &u_cnt, &b_cnt, &t_cnt, &bytes) == BANGLA_OK);
    assert(u_cnt >= 1);
    assert(bytes > 20);
    assert(bangla_engine_clear_learned_cache(engine) == BANGLA_OK);
    assert(bangla_engine_cache_stats(engine, &u_cnt, &b_cnt, &t_cnt, &bytes) == BANGLA_OK);
    assert(u_cnt == 0);

    assert(bangla_engine_get_bangla_mode(engine) == 1);
    assert(bangla_engine_set_bangla_mode(engine, 0) == BANGLA_OK);
    assert(bangla_engine_get_bangla_mode(engine) == 0);
    BanglaKeyEvent en_ev = {
        .keyval = BANGLA_KEY_CHAR,
        .ascii = (uint8_t)'a',
        .modifiers = 0,
        .is_press = 1,
    };
    assert(bangla_engine_process_key(engine, en_ev).consume == 0);
    BanglaKeyEvent f12_ev = {
        .keyval = BANGLA_KEY_FUNCTION,
        .ascii = 12,
        .modifiers = 0,
        .is_press = 1,
    };
    assert(bangla_engine_process_key(engine, f12_ev).consume == 1);
    assert(bangla_engine_get_bangla_mode(engine) == 1);
    assert(bangla_engine_get_layout(engine) >= 0);

    // Verify Numpad Decimal (`BANGLA_MOD_KEYPAD`) emits ASCII '.' even while composing.
    BanglaKeyEvent kp_dot = {
        .keyval = BANGLA_KEY_CHAR,
        .ascii = (uint8_t)'.',
        .modifiers = BANGLA_MOD_KEYPAD,
        .is_press = 1,
    };
    BanglaOutput kp_out = bangla_engine_process_key(engine, kp_dot);
    assert(kp_out.status == BANGLA_OK);
    assert(kp_out.consume == 1);
    assert(kp_out.commit_len == 1 && kp_out.commit_utf8[0] == '.');

    // Verify F7 voice hotkey detection & host command matching over FFI.
    BanglaKeyEvent f7_ev = {
        .keyval = BANGLA_KEY_FUNCTION,
        .ascii = 7,
        .modifiers = 0,
        .is_press = 1,
    };
    assert(bangla_engine_matches_voice_hotkey(engine, f7_ev) == 1);
    assert(bangla_engine_match_host_command(engine, f7_ev) == BANGLA_CMD_TOGGLE_VOICE);
    BanglaKeyEvent shift_f7_ev = f7_ev;
    shift_f7_ev.modifiers = BANGLA_MOD_SHIFT;
    assert(bangla_engine_matches_voice_hotkey(engine, shift_f7_ev) == 0);
    BanglaKeyEvent ctrl_alt_e_ev = {
        .keyval = BANGLA_KEY_CHAR,
        .ascii = (uint8_t)'e',
        .modifiers = BANGLA_MOD_CTRL | BANGLA_MOD_ALT,
        .is_press = 1,
    };
    assert(bangla_engine_match_host_command(engine, ctrl_alt_e_ev) == BANGLA_CMD_OPEN_EMOJI_PICKER);

    // Verify bangla_engine_set_bangla_mode_with_output flushes active preedit when turning off.
    for (size_t i = 0; word[i] != '\0'; ++i) {
        BanglaKeyEvent ev = {
            .keyval = BANGLA_KEY_CHAR,
            .ascii = (uint8_t)word[i],
            .modifiers = 0,
            .is_press = 1,
        };
        assert(bangla_engine_process_key(engine, ev).status == BANGLA_OK);
    }
    BanglaOutput mode_off = bangla_engine_set_bangla_mode_with_output(engine, 0);
    assert(mode_off.status == BANGLA_OK);
    assert(mode_off.consume == 1);
    assert(mode_off.commit_len > 0);
    assert(bangla_engine_get_bangla_mode(engine) == 0);

    bangla_engine_free(engine);

    BanglaVoiceClient *vc = bangla_voice_client_new();
    assert(vc != NULL);
    assert(bangla_voice_client_sync_baseline(vc) == BANGLA_OK);
    BanglaVoiceEvent vev = {0};
    assert(bangla_voice_client_poll(vc, &vev) >= 0);
    bangla_voice_client_free(vc);

    printf("C ABI smoke test passed.\n");
    return 0;
}
