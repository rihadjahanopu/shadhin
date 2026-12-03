/* SPDX-License-Identifier: LGPL-2.1-or-later */

#include "bangla_fcitx5.h"

#include <fcitx-utils/key.h>
#include <fcitx-utils/keysym.h>
#include <fcitx-utils/textformatflags.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputpanel.h>
#include <fcitx/text.h>

#include <memory>
#include <string>
#include <vector>

namespace bangla_fcitx5 {

namespace {

class BanglaCandidateWord final : public fcitx::CandidateWord {
public:
    BanglaCandidateWord(BanglaEngine* engine,
                        size_t index,
                        std::string label_text,
                        std::string word_text)
        : engine_(engine), index_(index) {
        setText(fcitx::Text(word_text));
        if (!label_text.empty()) {
            setComment(fcitx::Text(label_text));
        }
    }

    void select(fcitx::InputContext* ic) const override {
        if (!engine_ || !ic) {
            return;
        }
        const BanglaOutput out = bangla_engine_select_candidate(engine_, index_);
        if (out.status == BANGLA_OK && out.consume) {
            ic->inputPanel().reset();
            ic->updatePreedit();
            if (out.commit_utf8 && out.commit_len > 0) {
                ic->commitString(std::string(reinterpret_cast<const char*>(out.commit_utf8), out.commit_len));
            }
            ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
        }
    }

private:
    BanglaEngine* engine_;
    size_t index_;
};

uint32_t toBanglaModifiers(const fcitx::KeyStates& states) {
    uint32_t mods = 0;
    if (states.test(fcitx::KeyState::Shift)) {
        mods |= BANGLA_MOD_SHIFT;
    }
    if (states.test(fcitx::KeyState::Ctrl)) {
        mods |= BANGLA_MOD_CTRL;
    }
    if (states.test(fcitx::KeyState::Alt)) {
        mods |= BANGLA_MOD_ALT;
    }
    if (states.test(fcitx::KeyState::Super)) {
        mods |= BANGLA_MOD_SUPER;
    }
    return mods;
}

bool translateFcitxKey(const fcitx::KeyEvent& event, BanglaKeyEvent* out) {
    const auto sym = event.key().sym();
    out->modifiers = toBanglaModifiers(event.key().states());
    out->is_press = event.isRelease() ? 0 : 1;
    out->ascii = 0;

    switch (sym) {
    case FcitxKey_BackSpace:
        out->keyval = BANGLA_KEY_BACKSPACE;
        return true;
    case FcitxKey_Return:
    case FcitxKey_KP_Enter:
        out->keyval = BANGLA_KEY_ENTER;
        out->ascii = '\r';
        return true;
    case FcitxKey_Escape:
        out->keyval = BANGLA_KEY_ESCAPE;
        out->ascii = 0x1B;
        return true;
    case FcitxKey_Tab:
    case FcitxKey_ISO_Left_Tab:
        out->keyval = BANGLA_KEY_TAB;
        out->ascii = '\t';
        return true;
    case FcitxKey_space:
    case FcitxKey_KP_Space:
        out->keyval = BANGLA_KEY_SPACE;
        out->ascii = ' ';
        return true;
    case FcitxKey_Up:
        out->keyval = BANGLA_KEY_UP;
        return true;
    case FcitxKey_Down:
        out->keyval = BANGLA_KEY_DOWN;
        return true;
    case FcitxKey_Left:
        out->keyval = BANGLA_KEY_LEFT;
        return true;
    case FcitxKey_Right:
        out->keyval = BANGLA_KEY_RIGHT;
        return true;
    case FcitxKey_Page_Up:
        out->keyval = BANGLA_KEY_PAGE_UP;
        return true;
    case FcitxKey_Page_Down:
        out->keyval = BANGLA_KEY_PAGE_DOWN;
        return true;
    default:
        if (sym >= 0x21 && sym <= 0x7E) {
            out->keyval = BANGLA_KEY_CHAR;
            out->ascii = static_cast<uint8_t>(sym);
            return true;
        }
        return false;
    }
}

uint8_t layoutFromEntry(const fcitx::InputMethodEntry& entry) {
    const auto& unique = entry.uniqueName();
    if (unique.find("probhat") != std::string::npos) {
        return BANGLA_LAYOUT_PROBHAT;
    }
    if (unique.find("jatiya") != std::string::npos) {
        return BANGLA_LAYOUT_JATIYA;
    }
    return BANGLA_LAYOUT_PHONETIC;
}

} // namespace

BanglaSession::BanglaSession(uint8_t layout) : engine_(bangla_engine_new()) {
    if (engine_) {
        bangla_engine_set_layout(engine_, layout);
    }
}

BanglaSession::~BanglaSession() {
    if (engine_) {
        bangla_engine_free(engine_);
        engine_ = nullptr;
    }
}

BanglaEnginePlugin::BanglaEnginePlugin(fcitx::Instance* instance)
    : instance_(instance),
      factory_([](fcitx::InputContext&) { return new BanglaSession(BANGLA_LAYOUT_PHONETIC); }),
      voice_client_(bangla_voice_client_new()) {
    instance_->inputContextManager().registerProperty("banglaSession", &factory_);
}

BanglaEnginePlugin::~BanglaEnginePlugin() {
    if (voice_client_) {
        bangla_voice_client_free(voice_client_);
        voice_client_ = nullptr;
    }
}

void BanglaEnginePlugin::activate(const fcitx::InputMethodEntry& entry, fcitx::InputContextEvent& event) {
    auto* ic = event.inputContext();
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (session && session->handle()) {
        bangla_engine_reload_default_config(session->handle());
        bangla_engine_set_layout(session->handle(), layoutFromEntry(entry));
    }
    if (voice_client_) {
        bangla_voice_client_sync_baseline(voice_client_);
    }
}

void BanglaEnginePlugin::keyEvent(const fcitx::InputMethodEntry& entry, fcitx::KeyEvent& event) {
    if (event.isRelease()) {
        return;
    }
    auto* ic = event.inputContext();
    pollVoiceEvents(ic);
    if (voice_client_) {
        const auto sym = event.key().sym();
        const auto states = event.key().states();
        const bool isCtrlAltV = states.test(fcitx::KeyState::Ctrl) &&
                                states.test(fcitx::KeyState::Alt) &&
                                (sym == 'v' || sym == 'V');
        if (sym == FcitxKey_F7 || isCtrlAltV) {
            bangla_voice_client_request_toggle(voice_client_);
            event.filterAndAccept();
            return;
        }
    }
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (!session || !session->handle()) {
        return;
    }

    bangla_engine_set_layout(session->handle(), layoutFromEntry(entry));

    BanglaKeyEvent kev{};
    if (!translateFcitxKey(event, &kev)) {
        return;
    }

    const BanglaOutput out = bangla_engine_process_key(session->handle(), kev);
    if (out.status != BANGLA_OK || !out.consume) {
        return;
    }

    applyOutput(ic, session, out);
    event.filterAndAccept();
}

void BanglaEnginePlugin::reset(const fcitx::InputMethodEntry&, fcitx::InputContextEvent& event) {
    auto* ic = event.inputContext();
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (session && session->handle()) {
        bangla_engine_reset(session->handle());
    }
    if (ic) {
        ic->inputPanel().reset();
        ic->updatePreedit();
        ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
    }
}

void BanglaEnginePlugin::deactivate(const fcitx::InputMethodEntry& entry, fcitx::InputContextEvent& event) {
    auto* ic = event.inputContext();
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (session && session->handle()) {
        const BanglaOutput out = bangla_engine_commit_preedit(session->handle());
        if (out.status == BANGLA_OK && out.commit_utf8 && out.commit_len > 0 && ic) {
            ic->commitString(std::string(reinterpret_cast<const char*>(out.commit_utf8), out.commit_len));
        }
    }
    reset(entry, event);
}

void BanglaEnginePlugin::applyOutput(fcitx::InputContext* ic, BanglaSession* session, const BanglaOutput& out) {
    // Clear preedit atomically before commit for GTK4 / XWayland safety.
    ic->inputPanel().reset();

    if (out.commit_utf8 && out.commit_len > 0) {
        fcitx::Text emptyPreedit;
        ic->inputPanel().setClientPreedit(emptyPreedit);
        ic->updatePreedit();
        ic->commitString(std::string(reinterpret_cast<const char*>(out.commit_utf8), out.commit_len));
    }

    if (out.preedit_utf8 && out.preedit_len > 0) {
        std::string preeditStr(reinterpret_cast<const char*>(out.preedit_utf8), out.preedit_len);
        fcitx::Text preedit;
        preedit.append(preeditStr, fcitx::TextFormatFlag::Underline);
        preedit.setCursor(static_cast<int>(preeditStr.size()));
        if (ic->capabilityFlags().test(fcitx::CapabilityFlag::Preedit)) {
            ic->inputPanel().setClientPreedit(preedit);
        } else {
            ic->inputPanel().setPreedit(preedit);
        }

        if (out.candidate_count > 0) {
            auto cands = std::make_unique<fcitx::CommonCandidateList>();
            cands->setPageSize(9);
            for (size_t i = 0; i < out.candidate_count; ++i) {
                size_t len = 0;
                const uint8_t* ptr = bangla_engine_get_candidate(session->handle(), i, &len);
                if (ptr && len > 0) {
                    std::string word(reinterpret_cast<const char*>(ptr), len);
                    std::string label = std::to_string(i + 1) + ". ";
                    cands->append<BanglaCandidateWord>(session->handle(), i, label, std::move(word));
                }
            }
            if (out.selected_candidate < static_cast<size_t>(cands->size())) {
                cands->setGlobalCursorIndex(static_cast<int>(out.selected_candidate));
            }
            ic->inputPanel().setCandidateList(std::move(cands));
        }
    }

    ic->updatePreedit();
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}

void BanglaEnginePlugin::pollVoiceEvents(fcitx::InputContext* ic) {
    if (!voice_client_ || !ic) {
        return;
    }
    BanglaVoiceEvent vev{};
    while (bangla_voice_client_poll(voice_client_, &vev) == 1) {
        std::string txt;
        if (vev.text_utf8 && vev.text_len > 0) {
            txt.assign(reinterpret_cast<const char*>(vev.text_utf8), vev.text_len);
        }
        if (vev.op == BANGLA_VOICE_PREEDIT) {
            fcitx::Text preedit;
            if (!txt.empty()) {
                preedit.append(txt, fcitx::TextFormatFlag::Underline);
                preedit.setCursor(static_cast<int>(txt.size()));
            }
            if (ic->capabilityFlags().test(fcitx::CapabilityFlag::Preedit)) {
                ic->inputPanel().setClientPreedit(preedit);
            } else {
                ic->inputPanel().setPreedit(preedit);
            }
            ic->updatePreedit();
        } else if (vev.op == BANGLA_VOICE_CLEAR_PREEDIT) {
            fcitx::Text emptyPreedit;
            ic->inputPanel().setClientPreedit(emptyPreedit);
            ic->updatePreedit();
        } else if (vev.op == BANGLA_VOICE_COMMIT) {
            fcitx::Text emptyPreedit;
            ic->inputPanel().setClientPreedit(emptyPreedit);
            ic->updatePreedit();
            if (!txt.empty()) {
                ic->commitString(txt);
                last_voice_chars_ = static_cast<uint32_t>(txt.size());
            }
        } else if (vev.op == BANGLA_VOICE_UNDO_LAST) {
            if (last_voice_chars_ > 0) {
                ic->deleteSurroundingText(-static_cast<int>(last_voice_chars_), last_voice_chars_);
                last_voice_chars_ = 0;
            }
        }
    }
}

fcitx::AddonInstance* BanglaEngineFactory::create(fcitx::AddonManager* manager) {
    return new BanglaEnginePlugin(manager->instance());
}

} // namespace bangla_fcitx5

FCITX_ADDON_FACTORY(bangla_fcitx5::BanglaEngineFactory);
