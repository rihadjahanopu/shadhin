use bangla_core::fold_bengali_key;

/// Control actions parsed cleanly from spoken Bengali voice commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceCommand {
    UndoLastUtterance,
    StopListening,
}

/// Output produced after matching punctuation/newline/control phrases in a transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandParseResult {
    pub text: String,
    pub has_explicit_punctuation: bool,
    pub commands: Vec<VoiceCommand>,
}

/// Reference table surfaced inside Settings -> Voice tab & documentation.
pub static SPOKEN_COMMANDS_HELP: &[(&str, &str)] = &[
    ("দাঁড়ি / পূর্ণচ্ছেদ", "। (বাক্যের শেষে)"),
    ("কমা", ", (অল্প বিরতি)"),
    ("প্রশ্নবোধক / প্রশ্ন চিহ্ন", "?"),
    ("আশ্চর্যবোধক / বিস্ময় চিহ্ন", "!"),
    ("কোলন / সেমিকোলন", ": / ;"),
    ("নতুন লাইন / নতুন প্যারাগ্রাফ", "Newline / Paragraph"),
    ("মুছে ফেলো / পূর্বের অংশ মুছো", "সর্বশেষ ডিক্টেশন Undo"),
    ("মাইক বন্ধ করো / ভয়েস বন্ধ", "ভয়েস ডিক্টেশন বন্ধ করে"),
];

enum PhraseRule {
    Punct(&'static str),
    Literal(&'static str),
    Cmd(VoiceCommand),
}

static COMMAND_PHRASES: &[(&str, PhraseRule)] = &[
    ("নতুন প্যারাগ্রাফ", PhraseRule::Literal("\n\n")),
    ("আশ্চর্যবোধক চিহ্ন", PhraseRule::Punct("!")),
    ("বিস্ময় চিহ্ন", PhraseRule::Punct("!")),
    ("মাইক বন্ধ করো", PhraseRule::Cmd(VoiceCommand::StopListening)),
    ("ভয়েস বন্ধ করো", PhraseRule::Cmd(VoiceCommand::StopListening)),
    (
        "পূর্বের অংশ মুছো",
        PhraseRule::Cmd(VoiceCommand::UndoLastUtterance),
    ),
    ("প্রশ্নবোধক চিহ্ন", PhraseRule::Punct("?")),
    ("নতুন লাইন", PhraseRule::Literal("\n")),
    ("নিউ লাইন", PhraseRule::Literal("\n")),
    ("মুছে ফেলো", PhraseRule::Cmd(VoiceCommand::UndoLastUtterance)),
    ("ভয়েস বন্ধ", PhraseRule::Cmd(VoiceCommand::StopListening)),
    ("আশ্চর্যবোধক", PhraseRule::Punct("!")),
    ("প্রশ্নবোধক", PhraseRule::Punct("?")),
    ("প্রশ্ন চিহ্ন", PhraseRule::Punct("?")),
    ("সেমিকোলন", PhraseRule::Punct(";")),
    ("পূর্ণচ্ছেদ", PhraseRule::Punct("।")),
    ("দাঁড়ি", PhraseRule::Punct("।")),
    ("দাড়ি", PhraseRule::Punct("।")),
    ("কোলন", PhraseRule::Punct(":")),
    ("কমা", PhraseRule::Punct(",")),
];

/// Parses spoken Bengali punctuation/newline/control phrases from verified transcript text
/// and attaches punctuation cleanly without stray spaces (`"যাব দাঁড়ি"` -> `"যাব।"`).
pub fn apply_spoken_commands(input: &str, enabled: bool) -> CommandParseResult {
    let canonical = fold_bengali_key(input.trim()).into_owned();
    if !enabled {
        let has_punc = canonical.ends_with(['।', '?', '!', '.', ',', ':', ';']);
        return CommandParseResult {
            text: canonical,
            has_explicit_punctuation: has_punc,
            commands: Vec::new(),
        };
    }

    let words: Vec<&str> = canonical.split_whitespace().collect();
    let mut out = String::new();
    let mut commands = Vec::new();
    let mut idx = 0usize;
    let mut explicit_punct = false;

    while idx < words.len() {
        let mut matched = false;
        for &(phrase, ref rule) in COMMAND_PHRASES {
            let p_words: Vec<&str> = phrase.split_whitespace().collect();
            let count = p_words.len();
            if idx + count <= words.len() {
                let slice_match = words[idx..idx + count]
                    .iter()
                    .zip(p_words.iter())
                    .all(|(a, b)| fold_bengali_key(a).as_ref() == fold_bengali_key(b).as_ref());
                if slice_match {
                    match rule {
                        PhraseRule::Punct(p) => {
                            trim_trailing_space(&mut out);
                            out.push_str(p);
                            explicit_punct = true;
                        }
                        PhraseRule::Literal(lit) => {
                            trim_trailing_space(&mut out);
                            out.push_str(lit);
                            explicit_punct = true;
                        }
                        PhraseRule::Cmd(cmd) => {
                            commands.push(cmd.clone());
                        }
                    }
                    idx += count;
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(words[idx]);
            idx += 1;
        }
    }

    let final_text = out.trim_matches(' ').to_owned();
    if final_text.ends_with(['।', '?', '!', '.', ',', ':', ';']) {
        explicit_punct = true;
    }

    CommandParseResult {
        text: final_text,
        has_explicit_punctuation: explicit_punct,
        commands,
    }
}

fn trim_trailing_space(s: &mut String) {
    while s.ends_with(' ') {
        s.pop();
    }
}
