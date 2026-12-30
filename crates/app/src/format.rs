use chrono::{DateTime, Local, Utc};
use rustyclam_protocol::types::Language;
use std::path::Path;

pub fn format_bytes(bytes: u64, language: Language) -> String {
    let units = match language {
        Language::Ru => ["Б", "КБ", "МБ", "ГБ", "ТБ"],
        Language::En => ["B", "KB", "MB", "GB", "TB"],
    };
    if bytes < 1024 {
        return format!("{bytes} {}", units[0]);
    }
    let mut value = bytes as f64;
    let mut index = 0usize;
    while value >= 1024.0 && index < units.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    if value >= 1023.95 && index < units.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    let number = if value >= 100.0 {
        format!("{value:.0}")
    } else {
        let raw = format!("{value:.1}");
        match language {
            Language::Ru => raw.replace('.', ","),
            Language::En => raw,
        }
    };
    format!("{number} {}", units[index])
}

pub fn format_count(count: u64, language: Language) -> String {
    let separator = match language {
        Language::Ru => ' ',
        Language::En => ',',
    };
    let raw = count.to_string();
    let mut grouped = String::with_capacity(raw.len() + raw.len() / 3);
    for (index, ch) in raw.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push(separator);
        }
        grouped.push(ch);
    }
    grouped.chars().rev().collect()
}

pub fn format_duration(milliseconds: u64, language: Language) -> String {
    let (ms, sec, min) = match language {
        Language::Ru => ("мс", "с", "мин"),
        Language::En => ("ms", "s", "min"),
    };
    if milliseconds < 1000 {
        return format!("{milliseconds} {ms}");
    }
    if milliseconds < 60_000 {
        let seconds = milliseconds as f64 / 1000.0;
        let raw = format!("{seconds:.1}");
        let number = match language {
            Language::Ru => raw.replace('.', ","),
            Language::En => raw,
        };
        return format!("{number} {sec}");
    }
    let minutes = milliseconds / 60_000;
    let seconds = (milliseconds % 60_000) / 1000;
    format!("{minutes} {min} {seconds:02} {sec}")
}

pub fn format_datetime(utc: &DateTime<Utc>) -> String {
    utc.with_timezone(&Local)
        .format("%d.%m.%Y, %H:%M")
        .to_string()
}

pub fn format_short_datetime(utc: &DateTime<Utc>) -> String {
    utc.with_timezone(&Local).format("%d.%m, %H:%M").to_string()
}

pub fn shorten_home(path: &Path) -> String {
    let display = path.display().to_string();
    if let Some(home) = std::env::var_os("HOME") {
        let home_path = Path::new(&home);
        if let Ok(rest) = path.strip_prefix(home_path) {
            if rest.as_os_str().is_empty() {
                return String::from("~");
            }
            return format!("~/{}", rest.display());
        }
    }
    display
}

pub fn ellipsis_middle(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 1 {
        return String::from("…");
    }
    let keep = max_chars - 1;
    let front = keep.div_ceil(2);
    let back = keep - front;
    let prefix: String = chars[..front].iter().collect();
    let suffix: String = chars[chars.len() - back..].iter().collect();
    format!("{prefix}…{suffix}")
}

pub fn compact_path(path: &Path, max_chars: usize) -> String {
    ellipsis_middle(&shorten_home(path), max_chars)
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_formatted_by_locale() {
        assert_eq!(format_bytes(512, Language::Ru), "512 Б");
        assert_eq!(format_bytes(512, Language::En), "512 B");
        assert_eq!(format_bytes(1536, Language::Ru), "1,5 КБ");
        assert_eq!(format_bytes(1536, Language::En), "1.5 KB");
        assert_eq!(format_bytes(10 * 1024 * 1024, Language::Ru), "10,0 МБ");
        assert_eq!(format_bytes(1024 * 1024 - 1, Language::Ru), "1,0 МБ");
        assert_eq!(format_bytes(150 * 1024 * 1024, Language::En), "150 MB");
    }

    #[test]
    fn counts_are_grouped_by_locale() {
        assert_eq!(format_count(999, Language::Ru), "999");
        assert_eq!(format_count(1000, Language::Ru), "1 000");
        assert_eq!(format_count(3_628_218, Language::Ru), "3 628 218");
        assert_eq!(format_count(3_628_218, Language::En), "3,628,218");
        assert_eq!(format_count(0, Language::En), "0");
    }

    #[test]
    fn durations_are_formatted_by_locale() {
        assert_eq!(format_duration(850, Language::Ru), "850 мс");
        assert_eq!(format_duration(850, Language::En), "850 ms");
        assert_eq!(format_duration(12_400, Language::Ru), "12,4 с");
        assert_eq!(format_duration(12_400, Language::En), "12.4 s");
        assert_eq!(format_duration(125_000, Language::Ru), "2 мин 05 с");
        assert_eq!(format_duration(125_000, Language::En), "2 min 05 s");
    }

    #[test]
    fn long_text_is_truncated_in_the_middle() {
        assert_eq!(ellipsis_middle("short", 10), "short");
        assert_eq!(ellipsis_middle("abcdefghijklmnop", 9), "abcd…mnop");
        assert_eq!(ellipsis_middle("abcdef", 1), "…");
        assert_eq!(ellipsis_middle("abcdef", 2), "a…");
    }

    #[test]
    fn home_directory_is_shortened() {
        let home = std::env::var_os("HOME").unwrap_or_else(|| "/home/user".into());
        let path = Path::new(&home).join("Downloads/file.zip");
        assert!(shorten_home(&path).starts_with("~/Downloads/file.zip"));
        assert_eq!(shorten_home(Path::new(&home)), "~");
        assert_eq!(
            shorten_home(Path::new("/var/lib/clamav")),
            "/var/lib/clamav"
        );
    }

    #[test]
    fn file_name_falls_back_to_path() {
        assert_eq!(file_name(Path::new("/tmp/report.pdf")), "report.pdf");
        assert_eq!(file_name(Path::new("/")), "/");
    }

    #[test]
    fn compact_path_combines_home_and_ellipsis() {
        let path = Path::new("/var/lib/clamav/some/deeply/nested/database/file.cvd");
        let compact = compact_path(path, 24);
        assert!(compact.contains('…'));
        assert!(compact.chars().count() <= 24);
    }
}
