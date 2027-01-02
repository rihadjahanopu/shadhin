/* SPDX-License-Identifier: LGPL-2.1-or-later */

#include "bangla_fcitx5.h"
#include "bangla_fcitx5_util.h"

#include <fcitx-utils/key.h>
#include <fcitx-utils/keysym.h>
#include <fcitx-utils/textformatflags.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputpanel.h>
#include <fcitx/text.h>

#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <fstream>
#include <memory>
#include <string>
#include <sys/stat.h>
#include <vector>

namespace bangla_fcitx5 {

namespace {

// Opt-in escape hatch for Qt/DTK editors (e.g. older deepin-editor DPlainTextEdit)
// where underlined client preedit interrupts OpenType Indic conjunct shaping until commit.
bool envForceExternalPreedit() noexcept {
    static const bool enabled = []() noexcept {
        const char* val = std::getenv("SHADHIN_FCITX5_EXTERNAL_PREEDIT");
        return val != nullptr &&
               (std::strcmp(val, "1") == 0 || std::strcmp(val, "true") == 0 ||
                std::strcmp(val, "yes") == 0);
    }();
    return enabled;
}

std::string settingsIniPath() {
    if (const char* xdg = std::getenv("XDG_CONFIG_HOME"); xdg != nullptr && xdg[0] != '\0') {
        return std::string(xdg) + "/shadhin/settings.ini";
    }
    if (const char* home = std::getenv("HOME"); home != nullptr && home[0] != '\0') {
        return std::string(home) + "/.config/shadhin/settings.ini";
    }
    return {};
}

// Reads optional `linux_preedit_mode=auto|inline|plain|panel` from settings.ini with
// mtime/size caching so there is zero disk overhead per keystroke and zero FFI ABI churn.
PreeditMode configuredPreeditMode() {
    static std::string cachedPath;
    static long long cachedMtimeSec = -1;
    static long long cachedMtimeNsec = -1;
    static off_t cachedSize = -1;
    static PreeditMode cachedMode = PreeditMode::Auto;

    const std::string path = settingsIniPath();
    if (path.empty()) {
        return PreeditMode::Auto;
    }
    struct stat st{};
    if (::stat(path.c_str(), &st) != 0) {
        cachedPath = path;
        cachedMtimeSec = -1;
        cachedMtimeNsec = -1;
        cachedSize = -1;
        cachedMode = PreeditMode::Auto;
        return PreeditMode::Auto;
    }
#if defined(__linux__)
    const long long mtimeSec = static_cast<long long>(st.st_mtim.tv_sec);
    const long long mtimeNsec = static_cast<long long>(st.st_mtim.tv_nsec);
#else
    const long long mtimeSec = static_cast<long long>(st.st_mtime);
    const long long mtimeNsec = 0;
#endif
    if (path == cachedPath && mtimeSec == cachedMtimeSec && mtimeNsec == cachedMtimeNsec &&
        st.st_size == cachedSize) {
        return cachedMode;
    }
    PreeditMode parsed = PreeditMode::Auto;
    std::ifstream file(path);
    std::string line;
    while (std::getline(file, line)) {
        const std::string_view trimmed = trimAscii(line);
        if (trimmed.empty() || trimmed.front() == '#' || trimmed.front() == ';') {
            continue;
        }
        const size_t eq = trimmed.find('=');
        if (eq == std::string_view::npos) {
            continue;
        }
        if (toLowerAscii(trimAscii(trimmed.substr(0, eq))) == "linux_preedit_mode") {
            parsed = parsePreeditMode(trimmed.substr(eq + 1));
            break;
        }
    }
    cachedPath = path;
    cachedMtimeSec = mtimeSec;
    cachedMtimeNsec = mtimeNsec;
    cachedSize = st.st_size;
    cachedMode = parsed;
    return cachedMode;
}

void applyPreeditText(
    fcitx::InputContext* ic,
    const std::string& preeditStr,
    int cursorBytes) {
    if (!ic) {
        return;
    }
    if (preeditStr.empty()) {
        fcitx::Text emptyPreedit;
        ic->inputPanel().setClientPreedit(emptyPreedit);
        ic->inputPanel().setPreedit(emptyPreedit);
        return;
    }
    const PreeditMode eff = resolveEffectivePreeditMode(
        configuredPreeditMode(),
        envForceExternalPreedit(),
        ic->program());
    fcitx::Text preedit;
    const bool useClient =
        ic->capabilityFlags().test(fcitx::CapabilityFlag::Preedit) && eff != PreeditMode::Panel;
    const auto fmt = (useClient && eff == PreeditMode::Plain)
                         ? fcitx::TextFormatFlag::NoFlag
                         : fcitx::TextFormatFlag::Underline;
    preedit.append(preeditStr, fmt);
    preedit.setCursor(cursorBytes);
    if (useClient) {
        ic->inputPanel().setClientPreedit(preedit);
    } else {
        ic->inputPanel().setPreedit(preedit);
    }
}

class BanglaCandidateWord final : public fcitx::CandidateWord {
public:
    BanglaCandidateWord(fcitx::FactoryFor<BanglaSession>* factory, size_t index, std::string word_text)
        : factory_(factory), index_(index) {
        setText(fcitx::Text(word_text));
    }

    void select(fcitx::InputContext* ic) const override {
        if (!factory_ || !ic) {
            return;
        }
        auto* session = ic->propertyFor(factory_);
        if (!session || !session->handle()) {
            return;
        }
        const BanglaOutput out = bangla_engine_select_candidate(session->handle(), index_);
        if (out.status == BANGLA_OK && out.consume) {
            ic->inputPanel().reset();
            ic->updatePreedit();
            if (out.commit_utf8 && out.commit_len > 0) {
                ic->commitString(std::string(reinterpret_cast<const char*>(out.commit_utf8), out.commit_len));
            }
            session->setCandidatesVisible(false);
            ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
        }
    }

private:
    fcitx::FactoryFor<BanglaSession>* factory_;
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
    case FcitxKey_KP_Multiply:
    case FcitxKey_KP_Add:
    case FcitxKey_KP_Separator:
    case FcitxKey_KP_Subtract:
    case FcitxKey_KP_Decimal:
    case FcitxKey_KP_Divide: {
        static_assert(FcitxKey_KP_Divide - FcitxKey_KP_Multiply == 5,
                      "contiguous X11 keypad operator keysyms");
        static constexpr uint8_t kKeypadOps[] = {'*', '+', ',', '-', '.', '/'};
        out->keyval = BANGLA_KEY_CHAR;
        out->ascii = kKeypadOps[sym - FcitxKey_KP_Multiply];
        out->modifiers |= BANGLA_MOD_KEYPAD;
        return true;
    }
    default:
        if (sym >= FcitxKey_KP_0 && sym <= FcitxKey_KP_9) {
            out->keyval = BANGLA_KEY_CHAR;
            out->ascii = static_cast<uint8_t>('0' + (sym - FcitxKey_KP_0));
            out->modifiers |= BANGLA_MOD_KEYPAD;
            return true;
        }
        if (sym >= FcitxKey_F1 && sym <= FcitxKey_F12) {
            out->keyval = BANGLA_KEY_FUNCTION;
            out->ascii = static_cast<uint8_t>(sym - FcitxKey_F1 + 1);
            return true;
        }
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
    if (unique.find("sylheti") != std::string::npos) {
        return BANGLA_LAYOUT_SYLHETI_PHONETIC;
    }
    if (unique.find("probhat") != std::string::npos) {
        return BANGLA_LAYOUT_PROBHAT;
    }
    if (unique.find("jatiya") != std::string::npos) {
        return BANGLA_LAYOUT_JATIYA;
    }
    return BANGLA_LAYOUT_PHONETIC;
}

void applyCandidateList(
    fcitx::InputContext* ic,
    fcitx::FactoryFor<BanglaSession>* factory,
    BanglaSession* session,
    const BanglaOutput& out) {
    if (!ic || !session) {
        return;
    }
    if (out.candidate_count == 0) {
        if (session->candidatesVisible()) {
            ic->inputPanel().setCandidateList(nullptr);
            session->setCandidatesVisible(false);
        }
        return;
    }
    auto cands = std::make_unique<fcitx::CommonCandidateList>();
    cands->setPageSize(9);
    cands->setLayoutHint(fcitx::CandidateLayoutHint::Vertical);
    std::vector<std::string> labels;
    labels.reserve(out.candidate_count);
    for (size_t i = 0; i < out.candidate_count; ++i) {
        size_t len = 0;
        const uint8_t* ptr = bangla_engine_get_candidate(session->handle(), i, &len);
        if (ptr && len > 0) {
            std::string word(reinterpret_cast<const char*>(ptr), len);
            labels.push_back(std::to_string(i + 1) + ". ");
            cands->append<BanglaCandidateWord>(factory, i, std::move(word));
        }
    }
    if (cands->empty()) {
        ic->inputPanel().setCandidateList(nullptr);
        session->setCandidatesVisible(false);
        return;
    }
    cands->setLabels(labels);
    if (out.selected_candidate < static_cast<size_t>(cands->size())) {
        cands->setGlobalCursorIndex(static_cast<int>(out.selected_candidate));
    }
    ic->inputPanel().setCandidateList(std::move(cands));
    session->setCandidatesVisible(true);
}

} // namespace

BanglaSession::BanglaSession(uint8_t layout) : engine_(bangla_engine_new()) {
    if (engine_) {
        bangla_engine_sync_startup_mode(engine_);
        if (layout != BANGLA_LAYOUT_PHONETIC) {
            bangla_engine_set_layout(engine_, layout);
        }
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
    instance_->inputContextManager().registerProperty("shadhinSession", &factory_);
}

BanglaEnginePlugin::~BanglaEnginePlugin() {
    voice_timer_.reset();
    if (voice_client_) {
        bangla_voice_client_free(voice_client_);
        voice_client_ = nullptr;
    }
}

void BanglaEnginePlugin::ensureVoiceTimer() {
    if (!instance_) {
        return;
    }
    if (!voice_timer_) {
        voice_timer_ = instance_->eventLoop().addTimeEvent(
            CLOCK_MONOTONIC,
            fcitx::now(CLOCK_MONOTONIC) + 40000ULL,
            1000ULL,
            [this](fcitx::EventSourceTime* src, uint64_t) {
                if (auto* ic = instance_->lastFocusedInputContext(); ic && ic->hasFocus()) {
                    pollVoiceEvents(ic);
                }
                if (src) {
                    src->setNextInterval(40000ULL);
                }
                return true;
            });
    } else {
        voice_timer_->setEnabled(true);
    }
}

void BanglaEnginePlugin::activate(const fcitx::InputMethodEntry& entry, fcitx::InputContextEvent& event) {
    auto* ic = event.inputContext();
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (session && session->handle()) {
        bangla_engine_reload_default_config(session->handle());
        const uint8_t entryLayout = layoutFromEntry(entry);
        if (session->updateEntryLayout(entryLayout)) {
            bangla_engine_set_layout(session->handle(), entryLayout);
        }
    }
    if (voice_client_) {
        bangla_voice_client_sync_baseline(voice_client_);
    }
    ensureVoiceTimer();
}

void BanglaEnginePlugin::keyEvent(const fcitx::InputMethodEntry& entry, fcitx::KeyEvent& event) {
    if (event.isRelease()) {
        return;
    }
    auto* ic = event.inputContext();
    if (!ic) {
        return;
    }
    // Never intercept keystrokes inside password / sensitive input fields.
    if (ic->capabilityFlags().test(fcitx::CapabilityFlag::Password)) {
        return;
    }
    pollVoiceEvents(ic);
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (!session || !session->handle()) {
        return;
    }
    session->setLastVoiceChars(0);
    bangla_engine_reload_default_config(session->handle());

    const uint8_t entryLayout = layoutFromEntry(entry);
    if (session->updateEntryLayout(entryLayout)) {
        bangla_engine_set_layout(session->handle(), entryLayout);
    }

    BanglaKeyEvent kev{};
    if (!translateFcitxKey(event, &kev)) {
        return;
    }

    if (voice_client_) {
        const int32_t hostCmd = bangla_engine_match_host_command(session->handle(), kev);
        if (hostCmd != BANGLA_CMD_NONE) {
            bangla_voice_client_send_command(voice_client_, static_cast<uint8_t>(hostCmd));
            event.filterAndAccept();
            return;
        }
    }

    const BanglaOutput out = bangla_engine_process_key(session->handle(), kev);
    if (out.status != BANGLA_OK) {
        return;
    }
    if (!out.consume) {
        if (ic && (out.candidate_count > 0 || session->candidatesVisible())) {
            applyCandidateList(ic, &factory_, session, out);
            ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
        }
        if (ic && (kev.keyval == BANGLA_KEY_FUNCTION ||
                   (kev.modifiers & (BANGLA_MOD_CTRL | BANGLA_MOD_ALT | BANGLA_MOD_SUPER | BANGLA_MOD_SHIFT)) != 0)) {
            ic->updateUserInterface(fcitx::UserInterfaceComponent::StatusArea);
        }
        return;
    }

    applyOutput(ic, session, out);
    if (ic && (kev.keyval == BANGLA_KEY_FUNCTION ||
               (kev.modifiers & (BANGLA_MOD_CTRL | BANGLA_MOD_ALT | BANGLA_MOD_SUPER | BANGLA_MOD_SHIFT)) != 0)) {
        ic->updateUserInterface(fcitx::UserInterfaceComponent::StatusArea);
    }
    event.filterAndAccept();
}

void BanglaEnginePlugin::reset(const fcitx::InputMethodEntry&, fcitx::InputContextEvent& event) {
    auto* ic = event.inputContext();
    auto* session = ic ? ic->propertyFor(&factory_) : nullptr;
    if (session && session->handle()) {
        bangla_engine_reset(session->handle());
        session->setCandidatesVisible(false);
        session->setLastVoiceChars(0);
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
        session->setLastVoiceChars(0);
    }
    if (voice_timer_) {
        voice_timer_->setEnabled(false);
    }
    reset(entry, event);
}

void BanglaEnginePlugin::applyOutput(fcitx::InputContext* ic, BanglaSession* session, const BanglaOutput& out) {
    // Clear preedit atomically before commit for GTK4 / XWayland / Qt safety.
    ic->inputPanel().reset();

    bool clearedPreedit = false;
    if (out.commit_utf8 && out.commit_len > 0) {
        fcitx::Text emptyPreedit;
        ic->inputPanel().setClientPreedit(emptyPreedit);
        ic->inputPanel().setPreedit(emptyPreedit);
        ic->updatePreedit();
        clearedPreedit = true;
        ic->commitString(std::string(reinterpret_cast<const char*>(out.commit_utf8), out.commit_len));
    }

    const bool hasPreedit = (out.preedit_utf8 && out.preedit_len > 0);
    if (hasPreedit) {
        std::string preeditStr(reinterpret_cast<const char*>(out.preedit_utf8), out.preedit_len);
        applyPreeditText(ic, preeditStr, utf8ByteOffsetForChars(preeditStr, out.cursor_chars));
    }

    applyCandidateList(ic, &factory_, session, out);

    // Avoid sending a redundant empty QInputMethodEvent immediately after Space commit.
    if (hasPreedit || !clearedPreedit) {
        ic->updatePreedit();
    }
    ic->updateUserInterface(fcitx::UserInterfaceComponent::InputPanel);
}

std::string BanglaEnginePlugin::subMode(const fcitx::InputMethodEntry&, fcitx::InputContext& ic) {
    auto* session = ic.propertyFor(&factory_);
    if (!session || !session->handle() || bangla_engine_get_bangla_mode(session->handle()) != 1) {
        return "English (F12 -> বাংলা)";
    }
    switch (bangla_engine_get_layout(session->handle())) {
    case BANGLA_LAYOUT_SYLHETI_PHONETIC:
        return "Sylheti Phonetic";
    case BANGLA_LAYOUT_PROBHAT:
        return "বাংলা Probhat";
    case BANGLA_LAYOUT_JATIYA:
        return "বাংলা Jatiya";
    default:
        return "বাংলা Phonetic";
    }
}

std::string BanglaEnginePlugin::subModeLabelImpl(const fcitx::InputMethodEntry&, fcitx::InputContext& ic) {
    auto* session = ic.propertyFor(&factory_);
    if (session && session->handle() && bangla_engine_get_bangla_mode(session->handle()) == 1) {
        if (bangla_engine_get_layout(session->handle()) == BANGLA_LAYOUT_SYLHETI_PHONETIC) {
            return "\xea\xa0\x8d\xea\xa0\xa4"; // "ꠍꠤ"
        }
        return "বা";
    }
    return "EN";
}

void BanglaEnginePlugin::pollVoiceEvents(fcitx::InputContext* ic) {
    if (!voice_client_ || !ic) {
        return;
    }
    auto* session = ic->propertyFor(&factory_);
    BanglaVoiceEvent vev{};
    while (bangla_voice_client_poll(voice_client_, &vev) == 1) {
        std::string txt;
        if (vev.text_utf8 && vev.text_len > 0) {
            txt.assign(reinterpret_cast<const char*>(vev.text_utf8), vev.text_len);
        }
        if (vev.op == BANGLA_VOICE_PREEDIT) {
            applyPreeditText(ic, txt, static_cast<int>(txt.size()));
            ic->updatePreedit();
        } else if (vev.op == BANGLA_VOICE_CLEAR_PREEDIT) {
            applyPreeditText(ic, "", 0);
            ic->updatePreedit();
        } else if (vev.op == BANGLA_VOICE_COMMIT) {
            applyPreeditText(ic, "", 0);
            ic->updatePreedit();
            if (!txt.empty()) {
                ic->commitString(txt);
                if (session) {
                    session->setLastVoiceChars(static_cast<uint32_t>(countUtf8Chars(txt)));
                }
            }
        } else if (vev.op == BANGLA_VOICE_UNDO_LAST) {
            if (session && session->lastVoiceChars() > 0) {
                const uint32_t nchars = session->lastVoiceChars();
                ic->deleteSurroundingText(-static_cast<int>(nchars), nchars);
                session->setLastVoiceChars(0);
            }
        } else if (vev.op == BANGLA_VOICE_DELETE_PREV_WORD) {
            if (session && session->lastVoiceChars() > 0) {
                const uint32_t nchars = std::min<uint32_t>(session->lastVoiceChars(), 32);
                ic->deleteSurroundingText(-static_cast<int>(nchars), nchars);
                session->setLastVoiceChars(session->lastVoiceChars() - nchars);
            }
        } else if (vev.op == BANGLA_VOICE_DELETE_LINE) {
            if (session && session->lastVoiceChars() > 0) {
                const uint32_t nchars = session->lastVoiceChars();
                ic->deleteSurroundingText(-static_cast<int>(nchars), nchars);
                session->setLastVoiceChars(0);
            }
        }
    }
}

fcitx::AddonInstance* BanglaEngineFactory::create(fcitx::AddonManager* manager) {
    return new BanglaEnginePlugin(manager->instance());
}

} // namespace bangla_fcitx5

FCITX_ADDON_FACTORY(bangla_fcitx5::BanglaEngineFactory);
