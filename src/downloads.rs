use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_DOWNLOAD_BYTES: u64 = 50 * 1024 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct DownloadRecord {
    pub filename: String,
    pub path: String,
    pub size: u64,
}

pub fn download_directory() -> Result<PathBuf, String> {
    let base = dirs::download_dir()
        .or_else(dirs::data_local_dir)
        .ok_or_else(|| "Windows не сообщил папку загрузок.".to_owned())?;
    let directory = base.join("ObscuraBrowser");
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Не удалось создать папку загрузок: {error}"))?;
    Ok(directory)
}

pub fn filename_from_content_disposition(value: &str) -> Option<String> {
    let mut fallback = None;
    let mut extended = None;

    for parameter in split_header_parameters(value).into_iter().skip(1) {
        let Some((name, raw_value)) = parameter.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let raw_value = unquote_header_value(raw_value.trim());

        if name.eq_ignore_ascii_case("filename*") {
            extended = decode_extended_filename(&raw_value);
        } else if name.eq_ignore_ascii_case("filename") {
            fallback = Some(sanitize_filename(&raw_value));
        }
    }

    extended.or(fallback)
}

fn split_header_parameters(value: &str) -> Vec<String> {
    let mut parameters = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;

    for character in value.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        match character {
            '\\\\' if quoted => {
                current.push(character);
                escaped = true;
            }
            '"' => {
                quoted = !quoted;
                current.push(character);
            }
            ';' if !quoted => {
                parameters.push(std::mem::take(&mut current));
            }
            _ => current.push(character),
        }
    }
    parameters.push(current);
    parameters
}

fn unquote_header_value(value: &str) -> String {
    let value = value.trim();
    let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
        return value.to_owned();
    };

    let mut unquoted = String::with_capacity(inner.len());
    let mut escaped = false;
    for character in inner.chars() {
        if escaped {
            unquoted.push(character);
            escaped = false;
        } else if character == '\\\\' {
            escaped = true;
        } else {
            unquoted.push(character);
        }
    }
    if escaped {
        unquoted.push('\\\\');
    }
    unquoted
}

fn decode_extended_filename(value: &str) -> Option<String> {
    let mut parts = value.splitn(3, '\\'');
    let charset = parts.next()?;
    let _language = parts.next()?;
    let encoded = parts.next()?;
    if !charset.eq_ignore_ascii_case("utf-8") {
        return None;
    }
    Some(sanitize_filename(&percent_decode(encoded)))
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push(((high << 4) | low) as u8);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub fn sanitize_filename(input: &str) -> String {
    let component = input.rsplit(['/', '\\']).next().unwrap_or("download");
    let mut filename = component
        .chars()
        .filter(|character| {
            !character.is_control()
                && !matches!(
                    *character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                )
        })
        .collect::<String>();
    filename = filename.trim().trim_end_matches('.').to_owned();
    if filename.is_empty() {
        filename = "download.bin".to_owned();
    }
    let stem = filename
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        filename.insert(0, '_');
    }
    if filename.chars().count() > 140 {
        filename = filename.chars().take(140).collect();
    }
    filename
}

pub fn save_download(filename: &str, bytes: &[u8]) -> Result<DownloadRecord, String> {
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(format!(
            "Файл превышает лимит загрузки {} МБ.",
            MAX_DOWNLOAD_BYTES / (1024 * 1024)
        ));
    }
    let directory = download_directory()?;
    let safe_name = sanitize_filename(filename);
    let destination = unique_destination(&directory, &safe_name);
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = directory.join(format!(".obscura-{}-{sequence}.part", std::process::id()));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("Не удалось создать временный файл загрузки: {error}"))?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temporary);
        return Err(format!("Не удалось записать файл загрузки: {error}"));
    }
    drop(file);
    if let Err(error) = fs::rename(&temporary, &destination) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("Не удалось завершить сохранение файла: {error}"));
    }

    Ok(DownloadRecord {
        filename: destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&safe_name)
            .to_owned(),
        path: destination.to_string_lossy().into_owned(),
        size: bytes.len() as u64,
    })
}

fn unique_destination(directory: &Path, filename: &str) -> PathBuf {
    let original = Path::new(filename);
    let stem = original
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let extension = original.extension().and_then(|value| value.to_str());
    for index in 0..10_000 {
        let candidate_name = if index == 0 {
            filename.to_owned()
        } else if let Some(extension) = extension {
            format!("{stem} ({index}).{extension}")
        } else {
            format!("{stem} ({index})")
        };
        let candidate = directory.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    directory.join(format!(
        "download-{}.bin",
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ))
}

#[cfg(test)]
mod tests {
    use super::{filename_from_content_disposition, sanitize_filename};

    #[test]
    fn parses_regular_attachment_filename() {
        assert_eq!(
            filename_from_content_disposition("attachment; filename=\"report.pdf\""),
            Some("report.pdf".to_owned())
        );
    }

    #[test]
    fn decodes_utf8_attachment_filename() {
        assert_eq!(
            filename_from_content_disposition(
                "attachment; filename*=UTF-8''%D1%82%D0%B5%D1%81%D1%82.txt"
            ),
            Some("тест.txt".to_owned())
        );
    }

    #[test]
    fn parses_quoted_filename_with_semicolon_and_escaped_quote() {
        assert_eq!(
            filename_from_content_disposition(
                r#"attachment; filename="quarter; \\"final\\".pdf""#
            ),
            Some("quarter; \\"final\\".pdf".to_owned())
        );
    }

    #[test]
    fn prefers_valid_utf8_extended_filename_over_fallback() {
        assert_eq!(
            filename_from_content_disposition(
                "attachment; filename=plain.txt; filename*=UTF-8''%D1%82%D0%B5%D1%81%D1%82.txt"
            ),
            Some("тест.txt".to_owned())
        );
    }

    #[test]
    fn uses_fallback_for_unsupported_extended_charset() {
        assert_eq!(
            filename_from_content_disposition(
                "attachment; filename=plain.txt; filename*=ISO-8859-1''caf%E9.txt"
            ),
            Some("plain.txt".to_owned())
        );
    }

    #[test]
    fn sanitizes_path_traversal_and_windows_reserved_names() {
        assert_eq!(sanitize_filename("../../CON.txt"), "_CON.txt");
        assert_eq!(
            sanitize_filename("folder\\..\\bad:name?.zip"),
            "badname.zip"
        );
    }

    #[test]
    fn rejects_empty_or_control_only_names_with_safe_fallback() {
        assert_eq!(sanitize_filename(".."), "download.bin");
        assert_eq!(sanitize_filename("\n\t"), "download.bin");
    }
}
