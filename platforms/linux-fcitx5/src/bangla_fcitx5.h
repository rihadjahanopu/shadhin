/* SPDX-License-Identifier: LGPL-2.1-or-later */
/* Isolated Fcitx5 C++20 InputMethodEngineV2 plugin linking MIT/Apache-2.0 libbangla_ffi.a. */

#pragma once

#if __has_include(<fcitx-utils/eventloopinterface.h>)
#include <fcitx-utils/eventloopinterface.h>
#elif __has_include(<eventloopinterface.h>)
#include <eventloopinterface.h>
#else
#error "Fcitx5 Utils eventloopinterface.h is required"
#endif
#include <fcitx/addonfactory.h>
#include <fcitx/addoninstance.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/instance.h>

#include <memory>

extern "C" {
#include "bangla_core.h"
}

namespace bangla_fcitx5 {

class BanglaSession final : public fcitx::InputContextProperty {
public:
    explicit BanglaSession(uint8_t layout);
    ~BanglaSession() override;

    BanglaSession(const BanglaSession&) = delete;
    BanglaSession& operator=(const BanglaSession&) = delete;

    BanglaEngine* handle() const noexcept { return engine_; }
    bool updateEntryLayout(uint8_t entryLayout) noexcept {
        if (!has_entry_layout_) {
            has_entry_layout_ = true;
            last_entry_layout_ = entryLayout;
            return entryLayout != BANGLA_LAYOUT_PHONETIC;
        }
        if (last_entry_layout_ != entryLayout) {
            last_entry_layout_ = entryLayout;
            return true;
        }
        return false;
    }

    bool candidatesVisible() const noexcept { return candidates_visible_; }
    void setCandidatesVisible(bool visible) noexcept { candidates_visible_ = visible; }

    uint32_t lastVoiceChars() const noexcept { return last_voice_chars_; }
    void setLastVoiceChars(uint32_t count) noexcept { last_voice_chars_ = count; }

private:
    BanglaEngine* engine_ = nullptr;
    bool has_entry_layout_ = false;
    uint8_t last_entry_layout_ = BANGLA_LAYOUT_PHONETIC;
    bool candidates_visible_ = false;
    uint32_t last_voice_chars_ = 0;
};

class BanglaEnginePlugin final : public fcitx::InputMethodEngineV2 {
public:
    explicit BanglaEnginePlugin(fcitx::Instance* instance);
    ~BanglaEnginePlugin() override;

    void activate(const fcitx::InputMethodEntry& entry, fcitx::InputContextEvent& event) override;
    void keyEvent(const fcitx::InputMethodEntry& entry, fcitx::KeyEvent& event) override;
    void reset(const fcitx::InputMethodEntry& entry, fcitx::InputContextEvent& event) override;
    void deactivate(const fcitx::InputMethodEntry& entry, fcitx::InputContextEvent& event) override;
    std::string subMode(const fcitx::InputMethodEntry& entry, fcitx::InputContext& inputContext) override;
    std::string subModeLabelImpl(const fcitx::InputMethodEntry& entry, fcitx::InputContext& inputContext) override;

private:
    fcitx::Instance* instance_;
    fcitx::FactoryFor<BanglaSession> factory_;

    void applyOutput(fcitx::InputContext* ic, BanglaSession* session, const BanglaOutput& out);
    void pollVoiceEvents(fcitx::InputContext* ic);
    void ensureVoiceTimer();

    BanglaVoiceClient* voice_client_ = nullptr;
    std::unique_ptr<fcitx::EventSourceTime> voice_timer_;
};

class BanglaEngineFactory final : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance* create(fcitx::AddonManager* manager) override;
};

} // namespace bangla_fcitx5
