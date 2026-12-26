//! Zero-regex, offline Banglish/English code-mix classifier (`MIT OR Apache-2.0`).
//!
//! Tier 1 (`Primary`): URLs, emails, `snake_case`/`camelCase` identifiers, and all-caps
//! acronyms (`API`, `PDF`, `USB`, `CPU`) take slot `#1` in Bangla mode when enabled.
//! Tier 2 (`Secondary`): curated everyday/tech English words that never collide with
//! common Bengali Banglish syllables (`am`, `is`, `in`, `no`, `go`, `do`, `to`, `ki`,
//! `na`, `ta`, `ar`, `ek`, `or`, `so`, `he`, `me`, `ma`, `pa`, `ba`, `ha`) take slot `#2`.

/// Classification priority for passing an ASCII token through unmodified in Bangla mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeMixKind {
    /// High-confidence technical token (URL, email, acronym, identifier) -> candidate `#1`.
    Primary,
    /// Common tech/everyday English token -> candidate `#2` (never hijacks Bengali `#1`).
    Secondary,
}

static TECH_AND_EVERYDAY_ENGLISH: &[&str] = &[
    "account",
    "admin",
    "android",
    "api",
    "app",
    "apple",
    "apps",
    "audio",
    "auto",
    "aws",
    "backup",
    "bank",
    "battery",
    "bios",
    "blog",
    "bluetooth",
    "branch",
    "browser",
    "buffer",
    "bug",
    "bugs",
    "build",
    "byte",
    "bytes",
    "cache",
    "camera",
    "cancel",
    "card",
    "cargo",
    "channel",
    "chat",
    "chrome",
    "clang",
    "clear",
    "click",
    "client",
    "clip",
    "clipboard",
    "clone",
    "cloud",
    "cmake",
    "code",
    "commit",
    "config",
    "console",
    "copy",
    "cpu",
    "crash",
    "css",
    "csv",
    "cursor",
    "dark",
    "data",
    "database",
    "debug",
    "default",
    "delete",
    "deploy",
    "desktop",
    "dev",
    "device",
    "diff",
    "disk",
    "docker",
    "docs",
    "domain",
    "dotnet",
    "download",
    "draft",
    "drive",
    "driver",
    "edit",
    "editor",
    "email",
    "emoji",
    "encode",
    "engine",
    "error",
    "excel",
    "export",
    "extension",
    "facebook",
    "fedora",
    "fetch",
    "ffi",
    "file",
    "files",
    "filter",
    "firefox",
    "fix",
    "flash",
    "folder",
    "font",
    "format",
    "frame",
    "fst",
    "function",
    "game",
    "gaming",
    "gcc",
    "gemini",
    "git",
    "github",
    "gitlab",
    "gmail",
    "gnome",
    "google",
    "gpu",
    "gpui",
    "graphics",
    "group",
    "groups",
    "gui",
    "hash",
    "header",
    "hello",
    "help",
    "host",
    "hotkey",
    "html",
    "http",
    "https",
    "ibus",
    "icon",
    "icons",
    "ide",
    "image",
    "ime",
    "import",
    "index",
    "info",
    "input",
    "instagram",
    "install",
    "installer",
    "intel",
    "internet",
    "ios",
    "iphone",
    "issue",
    "java",
    "javascript",
    "join",
    "json",
    "kernel",
    "key",
    "keyboard",
    "laptop",
    "launch",
    "layout",
    "lib",
    "library",
    "license",
    "link",
    "linkedin",
    "linux",
    "list",
    "load",
    "localhost",
    "lock",
    "log",
    "login",
    "logo",
    "logout",
    "macos",
    "mail",
    "main",
    "make",
    "makefile",
    "malloc",
    "markdown",
    "master",
    "media",
    "meeting",
    "memory",
    "menu",
    "merge",
    "message",
    "messenger",
    "meta",
    "mic",
    "microsoft",
    "mobile",
    "mode",
    "model",
    "module",
    "monitor",
    "mouse",
    "music",
    "name",
    "network",
    "node",
    "nodejs",
    "notepad",
    "notification",
    "npm",
    "nvidia",
    "office",
    "offline",
    "online",
    "open",
    "openai",
    "option",
    "output",
    "package",
    "page",
    "pass",
    "password",
    "paste",
    "patch",
    "path",
    "pdf",
    "phone",
    "photo",
    "ping",
    "pipe",
    "pixel",
    "plugin",
    "png",
    "port",
    "post",
    "power",
    "powershell",
    "prefix",
    "preview",
    "print",
    "privacy",
    "process",
    "profile",
    "program",
    "project",
    "prompt",
    "proxy",
    "public",
    "pull",
    "push",
    "python",
    "query",
    "queue",
    "ram",
    "react",
    "readme",
    "reboot",
    "release",
    "reload",
    "remote",
    "repo",
    "report",
    "request",
    "reset",
    "restart",
    "review",
    "router",
    "run",
    "runtime",
    "rust",
    "safari",
    "save",
    "scale",
    "scan",
    "screen",
    "screenshot",
    "script",
    "scroll",
    "sdk",
    "search",
    "secret",
    "security",
    "select",
    "send",
    "server",
    "service",
    "session",
    "settings",
    "setup",
    "share",
    "sheet",
    "shell",
    "shift",
    "shortcut",
    "signal",
    "sign",
    "signin",
    "signup",
    "site",
    "size",
    "slack",
    "slide",
    "smart",
    "snap",
    "socket",
    "software",
    "sound",
    "source",
    "space",
    "spam",
    "speed",
    "sql",
    "ssh",
    "ssl",
    "stack",
    "stage",
    "start",
    "state",
    "status",
    "store",
    "stream",
    "string",
    "struct",
    "style",
    "submit",
    "sudo",
    "support",
    "svg",
    "swift",
    "sync",
    "system",
    "tab",
    "table",
    "tag",
    "task",
    "tcp",
    "team",
    "telegram",
    "temp",
    "template",
    "terminal",
    "test",
    "text",
    "theme",
    "thread",
    "time",
    "timer",
    "title",
    "token",
    "tool",
    "toolbar",
    "topic",
    "touch",
    "trace",
    "track",
    "tray",
    "trigger",
    "type",
    "typescript",
    "ubuntu",
    "udp",
    "ui",
    "undo",
    "unicode",
    "unix",
    "unlock",
    "update",
    "upgrade",
    "upload",
    "url",
    "usb",
    "user",
    "utf",
    "utf8",
    "utils",
    "ux",
    "vad",
    "value",
    "version",
    "video",
    "view",
    "vim",
    "virtual",
    "voice",
    "vscode",
    "vulkan",
    "wayland",
    "web",
    "website",
    "whatsapp",
    "widget",
    "wifi",
    "window",
    "windows",
    "word",
    "workflow",
    "workspace",
    "write",
    "xml",
    "yaml",
    "youtube",
    "zero",
    "zip",
    "zoom",
];

/// Classifies `raw_ascii` if it looks like an intentional English/technical token.
pub fn classify_codemix(raw_ascii: &str) -> Option<CodeMixKind> {
    let trimmed = raw_ascii.trim();
    if trimmed.len() < 2 || !trimmed.is_ascii() {
        return None;
    }
    // Preserve explicit Avro markers/locks untouched.
    if trimmed.contains('`') || trimmed.contains(",,") || trimmed.contains('^') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    // 1. URLs, domains, emails, and file extensions.
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("www.")
        || lower.contains("://")
        || (lower.contains('@') && lower.len() >= 5)
    {
        return Some(CodeMixKind::Primary);
    }
    if let Some((_, ext)) = lower.rsplit_once('.') {
        if matches!(
            ext,
            "com"
                | "org"
                | "net"
                | "dev"
                | "io"
                | "bd"
                | "edu"
                | "gov"
                | "rs"
                | "py"
                | "js"
                | "ts"
                | "md"
                | "json"
                | "toml"
                | "yaml"
                | "yml"
                | "txt"
                | "pdf"
                | "png"
                | "jpg"
                | "svg"
                | "zip"
                | "exe"
                | "msi"
                | "dmg"
                | "deb"
                | "rpm"
        ) && trimmed.len() >= 4
        {
            return Some(CodeMixKind::Primary);
        }
    }

    // 2. Identifiers (`snake_case` or `camelCase` like `getElementById`).
    if trimmed.contains('_')
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Some(CodeMixKind::Primary);
    }
    if has_camel_case_humped_shape(trimmed) {
        return Some(CodeMixKind::Primary);
    }

    // 3. All-caps tech acronyms (`API`, `PDF`, `USB`, `CPU`, `GPU`, `JSON`, `HTML`, `CI`, `PR`).
    if trimmed.len() >= 2
        && trimmed.len() <= 6
        && trimmed.bytes().all(|b| b.is_ascii_uppercase())
        && TECH_AND_EVERYDAY_ENGLISH
            .binary_search(&lower.as_str())
            .is_ok()
    {
        return Some(CodeMixKind::Primary);
    }

    // 4. Lowercase/Titlecase curated tech & everyday English terms -> secondary slot (`#2`).
    if trimmed.bytes().all(|b| b.is_ascii_alphabetic())
        && TECH_AND_EVERYDAY_ENGLISH
            .binary_search(&lower.as_str())
            .is_ok()
    {
        return Some(CodeMixKind::Secondary);
    }

    None
}

fn has_camel_case_humped_shape(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 6 || !bytes.iter().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }
    // Only treat mixed-case ASCII words as code identifiers when they contain a strictly
    // non-Avro uppercase letter (never hijack `cOUdhuri`, `ekTa`, `baRi`, `boRo`, `jNG`, etc.).
    let mut saw_lower = false;
    let mut non_avro_upper = false;
    let mut lower_after_upper_after_lower = false;
    let mut in_late_upper = false;
    for &b in bytes {
        if b.is_ascii_lowercase() {
            if in_late_upper {
                lower_after_upper_after_lower = true;
            }
            saw_lower = true;
        } else if b.is_ascii_uppercase() && saw_lower {
            in_late_upper = true;
            if matches!(
                b,
                b'A' | b'B'
                    | b'C'
                    | b'E'
                    | b'F'
                    | b'H'
                    | b'K'
                    | b'L'
                    | b'M'
                    | b'P'
                    | b'Q'
                    | b'V'
                    | b'W'
                    | b'X'
                    | b'Y'
            ) {
                non_avro_upper = true;
            }
        }
    }
    lower_after_upper_after_lower && non_avro_upper
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_urls_acronyms_camel_and_tech_without_hijacking_banglish() {
        assert_eq!(
            classify_codemix("https://shadhin.dev"),
            Some(CodeMixKind::Primary)
        );
        assert_eq!(classify_codemix("PDF"), Some(CodeMixKind::Primary));
        assert_eq!(classify_codemix("API"), Some(CodeMixKind::Primary));
        assert_eq!(classify_codemix("myFunction"), Some(CodeMixKind::Primary));
        assert_eq!(classify_codemix("git"), Some(CodeMixKind::Secondary));
        assert_eq!(classify_codemix("wifi"), Some(CodeMixKind::Secondary));
        assert_eq!(classify_codemix("cOUdhuri"), None);
        assert_eq!(classify_codemix("ekTa"), None);
        assert_eq!(classify_codemix("baRi"), None);
        assert_eq!(classify_codemix("ki"), None);
        assert_eq!(classify_codemix("ami"), None);
        assert_eq!(classify_codemix("kI"), None);
        assert_eq!(classify_codemix("deb,,jani"), None);
        assert_eq!(classify_codemix("bangla"), None);
    }
}
