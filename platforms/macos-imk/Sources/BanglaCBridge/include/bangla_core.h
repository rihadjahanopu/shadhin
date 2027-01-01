#ifndef BANGLA_CORE_H
#define BANGLA_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct BanglaEngine BanglaEngine;
typedef struct BanglaVoiceClient BanglaVoiceClient;

enum BanglaVoiceOp {
    BANGLA_VOICE_PREEDIT = 0,
    BANGLA_VOICE_COMMIT = 1,
    BANGLA_VOICE_CLEAR_PREEDIT = 2,
    BANGLA_VOICE_UNDO_LAST = 3,
    BANGLA_VOICE_DELETE_PREV_WORD = 4,
    BANGLA_VOICE_DELETE_LINE = 5
};

typedef struct BanglaVoiceEvent {
    int32_t status;
    uint8_t op;
    uint64_t utterance_id;
    uint16_t confidence_bps;
    const uint8_t *text_utf8;
    size_t text_len;
} BanglaVoiceEvent;

enum BanglaStatus {
    BANGLA_OK = 0,
    BANGLA_ERR_NULL = -1,
    BANGLA_ERR_INVALID_ARG = -2,
    BANGLA_ERR_IO = -3,
    BANGLA_ERR_PANIC = -99
};

enum BanglaHostCommand {
    BANGLA_CMD_NONE = 0,
    BANGLA_CMD_TOGGLE_VOICE = 1,
    BANGLA_CMD_TOGGLE_TOPBAR = 2,
    BANGLA_CMD_OPEN_LAYOUT_VIEWER = 3,
    BANGLA_CMD_OPEN_EMOJI_PICKER = 4
};

enum BanglaLayout {
    BANGLA_LAYOUT_PHONETIC = 0,
    BANGLA_LAYOUT_PROBHAT = 1,
    BANGLA_LAYOUT_JATIYA = 2,
    BANGLA_LAYOUT_SYLHETI_PHONETIC = 7
};

enum BanglaKeyCode {
    BANGLA_KEY_CHAR = 0,
    BANGLA_KEY_BACKSPACE = 1,
    BANGLA_KEY_ENTER = 2,
    BANGLA_KEY_SPACE = 3,
    BANGLA_KEY_ESCAPE = 4,
    BANGLA_KEY_TAB = 5,
    BANGLA_KEY_UP = 6,
    BANGLA_KEY_DOWN = 7,
    BANGLA_KEY_LEFT = 8,
    BANGLA_KEY_RIGHT = 9,
    BANGLA_KEY_PAGE_UP = 10,
    BANGLA_KEY_PAGE_DOWN = 11,
    BANGLA_KEY_FUNCTION = 12,
    BANGLA_KEY_UNKNOWN = 255
};

enum BanglaModifiers {
    BANGLA_MOD_SHIFT  = 1u << 0,
    BANGLA_MOD_CTRL   = 1u << 1,
    BANGLA_MOD_ALT    = 1u << 2,
    BANGLA_MOD_SUPER  = 1u << 3,
    BANGLA_MOD_KEYPAD = 1u << 4
};

typedef struct BanglaKeyEvent {
    uint32_t keyval;
    uint8_t ascii;
    uint32_t modifiers;
    uint8_t is_press;
} BanglaKeyEvent;

typedef struct BanglaOutput {
    int32_t status;
    uint8_t consume;
    const uint8_t *preedit_utf8;
    size_t preedit_len;
    const uint8_t *commit_utf8;
    size_t commit_len;
    size_t candidate_count;
    size_t selected_candidate;
    size_t cursor_chars;
} BanglaOutput;

BanglaEngine *bangla_engine_new(void);
BanglaEngine *bangla_engine_new_with_dict_path(const char *dict_path_utf8);
void bangla_engine_free(BanglaEngine *engine);

int32_t bangla_engine_set_layout(BanglaEngine *engine, uint8_t layout);
int32_t bangla_engine_get_layout(const BanglaEngine *engine);
int32_t bangla_engine_sync_startup_mode(BanglaEngine *engine);
int32_t bangla_engine_set_bangla_mode(BanglaEngine *engine, uint8_t active);
BanglaOutput bangla_engine_set_bangla_mode_with_output(
    BanglaEngine *engine,
    uint8_t active
);
int32_t bangla_engine_match_host_command(
    const BanglaEngine *engine,
    BanglaKeyEvent event
);
int32_t bangla_engine_matches_voice_hotkey(
    const BanglaEngine *engine,
    BanglaKeyEvent event
);
int32_t bangla_engine_get_bangla_mode(const BanglaEngine *engine);
int32_t bangla_engine_add_user_word(
    BanglaEngine *engine,
    const char *word_utf8,
    uint64_t freq
);
int32_t bangla_engine_apply_config_ini_utf8(
    BanglaEngine *engine,
    const uint8_t *ini_utf8,
    size_t len
);
int32_t bangla_engine_add_autocorrect_rule(
    BanglaEngine *engine,
    const char *roman_utf8,
    const char *bangla_utf8
);
int32_t bangla_engine_clear_user_data(BanglaEngine *engine);
int32_t bangla_engine_load_overlay_fst_utf8(
    BanglaEngine *engine,
    const char *path_utf8
);
int32_t bangla_engine_clear_overlay_fst(BanglaEngine *engine);
int32_t bangla_engine_set_cache_dir(
    BanglaEngine *engine,
    const char *dir_utf8
);
int32_t bangla_engine_flush_cache(BanglaEngine *engine);
int32_t bangla_engine_clear_learned_cache(BanglaEngine *engine);
int32_t bangla_engine_cache_stats(
    const BanglaEngine *engine,
    uint64_t *out_unigrams,
    uint64_t *out_bigrams,
    uint64_t *out_trigrams,
    uint64_t *out_bytes
);
int32_t bangla_engine_reload_default_config(BanglaEngine *engine);
BanglaOutput bangla_engine_process_key(BanglaEngine *engine, BanglaKeyEvent event);
BanglaOutput bangla_engine_reset(BanglaEngine *engine);
BanglaOutput bangla_engine_commit_preedit(BanglaEngine *engine);
BanglaOutput bangla_engine_select_candidate(BanglaEngine *engine, size_t index);
const uint8_t *bangla_engine_get_candidate(
    const BanglaEngine *engine,
    size_t index,
    size_t *out_len
);

BanglaVoiceClient *bangla_voice_client_new(void);
void bangla_voice_client_free(BanglaVoiceClient *client);
int32_t bangla_voice_client_sync_baseline(BanglaVoiceClient *client);
int32_t bangla_voice_client_poll(
    BanglaVoiceClient *client,
    BanglaVoiceEvent *out_event
);
int32_t bangla_voice_client_request_toggle(BanglaVoiceClient *client);
int32_t bangla_voice_client_send_command(BanglaVoiceClient *client, uint8_t cmd);

#ifdef __cplusplus
}
#endif

#endif /* BANGLA_CORE_H */
