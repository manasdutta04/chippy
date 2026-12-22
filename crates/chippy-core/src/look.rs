//! How a clip looks in one line, and what kind of thing it seems to be.
//!
//! These are guesses. A wrong one shows a clip in another font or hides it until the user asks.
//! It never changes what is copied or synced.

/// Enough to fill the widest row. The UI cuts off the rest.
const PREVIEW_CHARS: usize = 300;
/// How much of a long clip is looked at. A row shows far less.
const SAMPLE: usize = 4_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Link,
    Code,
    Colour,
    /// Looks like a password, key or token.
    Secret,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Look {
    pub kind: Kind,
    /// One line, with spaces and line breaks run together. `None` for a likely secret.
    pub preview: Option<String>,
}

impl Look {
    pub fn of(text: &str) -> Self {
        let kind = kind(text);
        Look {
            kind,
            preview: (kind != Kind::Secret).then(|| preview(text)),
        }
    }
}

fn preview(text: &str) -> String {
    text.split_whitespace()
        .enumerate()
        .flat_map(|(index, word)| {
            let space = (index > 0).then_some(' ');
            space.into_iter().chain(word.chars())
        })
        .filter(|&c| !is_invisible(c))
        .take(PREVIEW_CHARS)
        .collect()
}

/// Control characters, and marks that reorder the text around them. With those, a link could
/// look like it goes somewhere else.
pub fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn kind(text: &str) -> Kind {
    let whole = text.trim();
    let text = &whole[..whole.floor_char_boundary(SAMPLE)];
    let is_one_word = text.len() == whole.len() && !text.contains(char::is_whitespace);
    if is_one_word && is_colour(text) {
        Kind::Colour
    } else if has_secret(text) || (is_one_word && is_random(text)) {
        Kind::Secret
    } else if is_one_word && is_link(text) {
        Kind::Link
    } else if is_code(text) {
        Kind::Code
    } else {
        Kind::Text
    }
}

fn is_colour(word: &str) -> bool {
    let Some(digits) = word.strip_prefix('#') else {
        return false;
    };
    let is_hex = digits.chars().all(|c| c.is_ascii_hexdigit());
    match digits.len() {
        // `#123` is more often an issue number, but `#333` is a grey.
        3 | 4 if digits.chars().all(|c| c.is_ascii_digit()) => {
            digits.chars().all(|c| digits.starts_with(c))
        }
        3 | 4 | 6 | 8 => is_hex,
        _ => false,
    }
}

/// Splits `https://host/path` into `https` and `host/path`.
fn split_scheme(word: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = word.split_once("://")?;
    let is_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    (is_scheme && rest.starts_with(char::is_alphanumeric)).then_some((scheme, rest))
}

fn is_link(word: &str) -> bool {
    split_scheme(word).is_some()
}

// Secrets

/// How the keys and tokens of well-known services begin.
const TOKEN_STARTS: &[&str] = &[
    "AGE-SECRET-KEY-1",
    "AIza",
    "AKIA",
    "ASIA",
    "SG.",
    "dop_v1_",
    "eyJ",
    "ghp_",
    "gho_",
    "ghr_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "glpat-",
    "hf_",
    "npm_",
    "pypi-",
    "rk_live_",
    "shpat_",
    "sk-",
    "sk_live_",
    "sk_test_",
    "whsec_",
    "xapp-",
    "xoxa-",
    "xoxb-",
    "xoxp-",
    "xoxr-",
    "xoxs-",
    "ya29.",
];
const SHORTEST_TOKEN: usize = 20;

/// The last part of a name that is given a secret, as in `DB_PASSWORD=…` or `?access_token=…`.
const SECRET_NAMES: &[&str] = &[
    "accesskey",
    "apikey",
    "auth",
    "passphrase",
    "passwd",
    "password",
    "privatekey",
    "pwd",
    "secret",
    "secretkey",
    "token",
];
const SHORTEST_VALUE: usize = 6;

fn has_secret(text: &str) -> bool {
    (text.contains("-----BEGIN ") && text.contains("PRIVATE KEY"))
        || text.split_whitespace().any(|word| {
            word.split([
                '"', '\'', '`', ',', ';', '=', ':', '&', '?', '(', ')', '<', '>',
            ])
            .any(is_token)
                || has_login(word)
        })
        || text.split(['\n', '&', '?']).any(names_a_secret)
}

fn is_token(part: &str) -> bool {
    part.len() >= SHORTEST_TOKEN
        && TOKEN_STARTS.iter().any(|start| part.starts_with(start))
        && part.contains(|c: char| c.is_ascii_digit())
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '+'))
}

/// `postgres://user:password@host`
fn has_login(word: &str) -> bool {
    let Some((_, rest)) = split_scheme(word) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    authority
        .rsplit_once('@')
        .and_then(|(login, _)| login.split_once(':'))
        .is_some_and(|(_, password)| !password.is_empty())
}

/// `password: …` or `API_KEY=…`, where what follows is a value and not code or prose.
fn names_a_secret(line: &str) -> bool {
    let Some((name, value)) = line.split_once(['=', ':']) else {
        return false;
    };
    let name: String = name
        .rsplit(|c: char| c.is_whitespace() || c == '.')
        .find(|part| !part.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let value = value
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '=' | '"' | '\'' | ',' | ';'));
    SECRET_NAMES.iter().any(|end| name.ends_with(end))
        && value.len() >= SHORTEST_VALUE
        && value.contains(|c: char| c.is_ascii_digit())
        && !value.contains(|c: char| {
            c.is_whitespace() || matches!(c, '(' | ')' | '{' | '}' | '<' | '>' | '[' | ']')
        })
}

/// Whether the word jumps between capitals, small letters, digits and symbols the way a
/// generated password or key does. Names, file names and hashes do not.
fn is_random(word: &str) -> bool {
    #[derive(PartialEq)]
    enum Class {
        Capital,
        Small,
        Digit,
        Symbol,
    }
    if !(8..=512).contains(&word.len()) || !word.chars().all(|c| c.is_ascii_graphic()) {
        return false;
    }
    let classes: Vec<Class> = word
        .chars()
        .map(|c| match c {
            'A'..='Z' => Class::Capital,
            'a'..='z' => Class::Small,
            '0'..='9' => Class::Digit,
            _ => Class::Symbol,
        })
        .collect();
    let has = |class: Class| classes.contains(&class);
    let jumps = classes.windows(2).filter(|pair| pair[0] != pair[1]).count();
    if !(has(Class::Capital) && has(Class::Small) && has(Class::Digit)) || is_address(word) {
        return false;
    }
    if word.contains(['!', '#', '$', '%', '^', '*', '?', '@', '~']) {
        return jumps * 2 >= word.len() - 1;
    }
    let is_key = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-');
    word.len() >= 16 && word.chars().all(is_key) && jumps * 5 >= (word.len() - 1) * 2
}

/// A link or an email address.
fn is_address(word: &str) -> bool {
    let is_name = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
    };
    is_link(word)
        || word
            .split_once('@')
            .is_some_and(|(name, host)| is_name(name) && is_name(host) && host.contains('.'))
}

// Code

/// Commands whose names are not ordinary words.
const COMMANDS: &[&str] = &[
    "apt", "brew", "cargo", "cd", "curl", "docker", "git", "kubectl", "npm", "npx", "pip", "pnpm",
    "rustup", "ssh", "sudo", "wget", "winget", "yarn",
];
/// What follows the name of a tool in a sentence about it.
const PROSE: &[&str] = &[
    "a", "and", "are", "can", "for", "has", "in", "is", "or", "the", "to", "was", "will", "with",
];

fn is_code(text: &str) -> bool {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let signs: usize = lines.iter().map(|line| code_signs(line)).sum();
    // One clear sign is enough for a line. Longer text needs them throughout.
    signs >= 2 && signs * 3 >= lines.len()
}

/// 2 for a clear sign of code, 1 for something that also ends lines of code.
fn code_signs(line: &str) -> usize {
    let words = |starts: &[&str]| starts.iter().any(|start| line.starts_with(start));
    let has = |parts: &[&str]| parts.iter().any(|part| line.contains(part));
    // `let name = …`, `let name: Type = …` or `const { a, b } = …`
    let declares = line
        .split(' ')
        .nth(1)
        .is_some_and(|name| name.starts_with(['{', '[']) || name.ends_with(':'))
        || line.split(' ').nth(2) == Some("=");
    let is_statement = (words(&["const ", "let ", "var "]) && declares)
        || (words(&["def ", "fn ", "func ", "function ", "pub ", "async "]) && line.contains('('))
        || (words(&["class ", "struct ", "enum ", "interface "]) && line.ends_with(['{', ':']))
        || (words(&["import ", "from "]) && (has(&[" import ", "'", "\""]) || line.ends_with(';')))
        || (words(&["use ", "return "]) && line.ends_with(';'))
        || (words(&["SELECT ", "select "]) && has(&[" FROM ", " from "]))
        || words(&["#include", "#!/", "$ ", "@media", "<?"]);
    let has_operator = has(&[
        "=>", "::", "!=", "&&", "||", "+=", "();", ") {", "</", "/>", "${", "\": ",
    ]) || (line.contains("==") && !line.contains("==="))
        || line.contains(" === ");
    if is_statement || has_operator || is_command(line) || is_call(line) {
        2
    } else {
        usize::from(line.ends_with(['{', '}', ';']) || line == "]" || line == ")")
    }
}

/// `git push --force`, but not "Git is a version control system."
fn is_command(line: &str) -> bool {
    let mut words = line.split(' ');
    let (first, second) = (words.next().unwrap_or_default(), words.next());
    COMMANDS.contains(&first)
        && !line.ends_with(['.', '?', '!', ','])
        && second.is_some_and(|word| {
            !PROSE.contains(&word)
                && !word.is_empty()
                && word.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || "-_./:@~\"'".contains(c)
                })
        })
}

/// `name(…)` or `name(…);` and nothing else.
fn is_call(line: &str) -> bool {
    let line = line.strip_suffix(';').unwrap_or(line);
    let Some((name, _)) = line.strip_suffix(')').and_then(|line| line.split_once('(')) else {
        return false;
    };
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(expected: Kind, texts: &[&str]) {
        for text in texts {
            assert_eq!(kind(text), expected, "{text}");
        }
    }

    // Every key, token and password here is made up.

    #[test]
    fn links_and_colours() {
        all(
            Kind::Link,
            &[
                "https://github.com/tauri-apps/tauri",
                " http://localhost:5173/a?b=c#d \n",
                "https://example.net/watch?v=dQw4w9WgXcQ&t=12",
                "https://user@example.net/repo.git",
                "vscode://file/C:/notes.txt",
            ],
        );
        all(
            Kind::Text,
            &["https://", "://nothing", "see https://a.example for more"],
        );
        all(
            Kind::Colour,
            &[
                "#C8432B",
                "#fff",
                "#333",
                "#0000",
                " #4F7D1F80\n",
                "#123456",
            ],
        );
        all(
            Kind::Text,
            &["#123", "#1042", "#12345", "#hello", "#ggg", "#fff and #000"],
        );
    }

    #[test]
    fn likely_secrets() {
        all(
            Kind::Secret,
            &[
                "ghp_0123456789abcdefghijABCDEFGHIJ012345",
                "AKIA0000000000EXAMPL",
                "export OPENAI_KEY=sk-made-up-0000000000000000",
                "curl -H \"Authorization: Bearer eyJhbGciOiJub25lIn0.e30.x\" https://a.example",
                "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----",
                "password: hunter2",
                "DB_HOST=localhost\nDB_PASSWORD='correct-horse-1'",
                "client_secret = \"0a1b2c3d4e\"",
                "postgres://app:s3cret@db.example/app",
                "https://a.example/reset?id=4&token=0a1b2c3d4e",
                "x7#Kp!2mQz",
                "Tr0ub4dor&3?",
                "q8Zr2LkP0vXy7TnB4sWd",
                "8J+YgCBub3QgYSBzZWNyZXQ9PQ1x",
            ],
        );
    }

    #[test]
    fn ordinary_things_are_not_hidden() {
        let ordinary = [
            "Password1!",
            "John.Smith99@Mail.example",
            "Q3-Report-Final2.pdf",
            "IMG_20240518_113045.jpg",
            "ResizeObserver2EntryList",
            "MacBookPro14,1",
            "3fa85f64-5717-4562-b3fc-2c963f66afa6",
            "9fceb02d0ae598e95dc970b74767f19372d61af8",
            "+49 30 123456",
            "#Hashtag2024",
            "C:\\Users\\Me2\\Desktop",
            "Forgot your password: click the link in the 2nd mail",
            "Order 2 boxes of A5 card, 300 gsm",
        ];
        for text in ordinary {
            assert_ne!(kind(text), Kind::Secret, "{text}");
        }
        assert_ne!(kind("password: string;"), Kind::Secret);
        assert_ne!(kind("const token = getToken(1);"), Kind::Secret);
    }

    #[test]
    fn code() {
        all(
            Kind::Code,
            &[
                "const relay = await connect({\n\thost,\n\ttimeout: 5_000,\n});",
                "git rebase --onto main feature~3 feature",
                "cargo clippy --all-targets -- -D warnings",
                "npm install",
                "useState(0);",
                "def area(r):\n    return 3 * r ** 2",
                "{\n  \"name\": \"chippy\",\n  \"private\": true\n}",
                "SELECT id FROM laptops WHERE paired",
                "#include <stdio.h>",
                "<p class=\"meta\">Works</p>",
                "if (a !== b) {\n  stop();\n}",
            ],
        );
        all(
            Kind::Text,
            &[
                "",
                "Meet at the north gate, 6:30",
                "git is a version control system",
                "docker and cargo are both installed",
                "let me know if 6 = too early",
                "class of 2024",
                "from the shop: milk, eggs",
                "Heading\n=======\nSome text",
                "Bring:\n  - the blue tent (poles are in the other bag)\n  - two head torches",
                "Milk (2 l)",
                "Dear all;\nthe meeting is moved to Friday.\nBest wishes\nAda",
                "কাল সন্ধ্যায় স্টেশনে দেখা হবে",
            ],
        );
    }

    #[test]
    fn a_preview_is_one_clean_line() {
        let look = Look::of("  one\r\n\ttwo\u{a0}three  \n");
        assert_eq!(look.preview.as_deref(), Some("one two three"));
        assert_eq!(Look::of(" \n\t ").preview.as_deref(), Some(""));
        // A direction mark would show this as ending in "exe.txt".
        let spoof = Look::of("invoice\u{202e}txt.exe\u{7}");
        assert_eq!(spoof.preview.as_deref(), Some("invoicetxt.exe"));
        // Joined emoji and Indic letters stay whole.
        for text in ["👩‍👩‍👧 है", "ক্ষ"] {
            assert_eq!(Look::of(text).preview.as_deref(), Some(text));
        }
        let long = Look::of(&"é ".repeat(1_000_000)).preview.unwrap();
        assert_eq!(long.chars().count(), PREVIEW_CHARS);
        assert_eq!(Look::of("ghp_0123456789abcdefghij").preview, None);
    }

    proptest::proptest! {
        #[test]
        fn any_text_can_be_described(text in ".{0,200}") {
            let look = Look::of(&text);
            if let Some(preview) = look.preview {
                assert!(!preview.contains(char::is_control));
                assert!(preview.chars().count() <= PREVIEW_CHARS);
            }
        }
    }
}
