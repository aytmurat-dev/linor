//! Colours of the console: steps are quiet, names and codes to compare stand out.

use crate::fail::text;
use std::io::Write;
use std::sync::LazyLock;

const RESET: &str = "\x1b[0m";
const GREY: &str = "\x1b[38;2;169;171;184m";
const GREEN: &str = "\x1b[38;2;127;214;174m";
const YELLOW: &str = "\x1b[38;2;255;194;26m";
const RED: &str = "\x1b[38;2;255;156;134m";

/// An output that goes to a file stays plain.
static ON: LazyLock<bool> = LazyLock::new(|| {
    #[cfg(windows)]
    return linor_win::console::colors();
    #[cfg(not(windows))]
    false
});

/// Where a line has its colour.
enum Part {
    All,
    /// Up to the first colon.
    Head,
    /// After the first colon.
    Tail,
}

fn paint(line: &str, part: &Part, color: &str) -> String {
    let split = line.find(": ").map_or(line.len(), |i| i + 1);
    let (head, tail) = line.split_at(split);
    match part {
        Part::All => format!("{color}{line}{RESET}"),
        Part::Head => format!("{color}{head}{RESET}{tail}"),
        Part::Tail => format!("{head}{color}{tail}{RESET}"),
    }
}

fn line_in_color(key: &str, line: &str) -> String {
    let (part, color) = match key {
        "setup.step_room" => return line.to_owned(),
        "setup.done" | "setup.removed" | "setup.image_ready" => (Part::All, GREEN),
        "setup.room_found" => (Part::Head, GREEN),
        "setup.org" | "setup.pc_code" => (Part::Tail, YELLOW),
        _ if key.starts_with("setup.step_") || key == "setup.pair_search" => (Part::All, GREY),
        _ => return line.to_owned(),
    };
    paint(line, &part, color)
}

fn error_in_color(text: &str) -> String {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let end = if rest.is_empty() { "" } else { "\n" };
    format!("{}{end}{rest}", paint(first, &Part::Head, RED))
}

/// The text of `key` for the console.
pub fn line(key: &str, line: &str) -> String {
    if *ON {
        line_in_color(key, line)
    } else {
        line.to_owned()
    }
}

/// A failure: what has happened is red, what to do is not.
pub fn error(text: &str) -> String {
    if *ON {
        error_in_color(text)
    } else {
        text.to_owned()
    }
}

/// Prints the question and reads one line; 0 bytes mean the end of the input.
pub fn ask(key: &str, answer: &mut String) -> std::io::Result<usize> {
    let (typed, reset) = if *ON { (YELLOW, RESET) } else { ("", "") };
    print!("{}{typed}", text(key, &[]));
    let _ = std::io::stdout().flush();
    let read = std::io::stdin().read_line(answer);
    print!("{reset}");
    let _ = std::io::stdout().flush();
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_part_has_a_colour() {
        let code = line_in_color("setup.pc_code", "Kompyuter kodi: AB");
        assert_eq!(code, format!("Kompyuter kodi:{YELLOW} AB{RESET}"));
        let found = line_in_color("setup.room_found", "Xona topildi: A, B");
        assert_eq!(found, format!("{GREEN}Xona topildi:{RESET} A, B"));
        assert_eq!(line_in_color("setup.version", "Versiya: 1"), "Versiya: 1");
        let failed = error_in_color("Xona topilmadi.\n\n  1. Kod: a");
        let red = format!("{RED}Xona topilmadi.{RESET}\n\n  1. Kod: a");
        assert_eq!(failed, red);
    }
}
