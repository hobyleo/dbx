use serde::Serialize;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

#[cfg(target_os = "windows")]
const SYBASE_SQL_INI_PATHS: [&str; 2] = [r"C:\sybase\ini\sql.ini", r"C:\sybase\client\ini\sql.ini"];
const SYBASE_SECTION_LINE: &[u8] = b"[pos_server]";
const MASTER_PREFIX: &[u8] = b"master=";
const QUERY_PREFIX: &[u8] = b"query=";
const DEFAULT_PORT: &str = "5000";
const DEFAULT_NEWLINE: &[u8] = b"\r\n";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SybaseDseditConfig {
    pub host: String,
    pub port: String,
}

impl Default for SybaseDseditConfig {
    fn default() -> Self {
        Self { host: String::new(), port: DEFAULT_PORT.to_string() }
    }
}

struct RawLine<'a> {
    content: &'a [u8],
    ending: &'a [u8],
}

struct OwnedLine {
    content: Vec<u8>,
    ending: Vec<u8>,
}

impl From<&RawLine<'_>> for OwnedLine {
    fn from(line: &RawLine<'_>) -> Self {
        Self { content: line.content.to_vec(), ending: line.ending.to_vec() }
    }
}

fn is_blank_line(content: &[u8]) -> bool {
    content.iter().all(|b| b.is_ascii_whitespace())
}

fn split_raw_lines(bytes: &[u8]) -> Vec<RawLine<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let mut end = start;
        while end < bytes.len() && bytes[end] != b'\n' {
            end += 1;
        }
        if end < bytes.len() {
            if end > start && bytes[end - 1] == b'\r' {
                lines.push(RawLine { content: &bytes[start..end - 1], ending: &bytes[end - 1..=end] });
            } else {
                lines.push(RawLine { content: &bytes[start..end], ending: &bytes[end..=end] });
            }
            start = end + 1;
        } else {
            lines.push(RawLine { content: &bytes[start..end], ending: b"" });
            start = end;
        }
    }
    lines
}

fn is_section_header(content: &[u8]) -> bool {
    content.len() >= 2 && content.first() == Some(&b'[') && content.last() == Some(&b']')
}

fn validate_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err("IP cannot be empty".to_string());
    }
    if host.chars().any(|ch| ch == ',' || ch.is_whitespace()) {
        return Err("IP cannot contain commas or whitespace".to_string());
    }
    Ok(())
}

fn validate_port(port: &str) -> Result<u16, String> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Port must be an integer between 1 and 65535".to_string());
    }
    let parsed = port.parse::<u16>().map_err(|_| "Port must be an integer between 1 and 65535".to_string())?;
    if parsed == 0 {
        return Err("Port must be an integer between 1 and 65535".to_string());
    }
    Ok(parsed)
}

fn parse_tcp_endpoint(raw_value: &[u8]) -> Option<SybaseDseditConfig> {
    let text = std::str::from_utf8(raw_value).ok()?;
    let mut parts = text.split(',');
    let protocol = parts.next()?;
    let host = parts.next()?;
    let port = parts.next()?;
    if parts.next().is_some() || protocol != "TCP" {
        return None;
    }
    validate_host(host).ok()?;
    let parsed_port = validate_port(port).ok()?;
    Some(SybaseDseditConfig { host: host.to_string(), port: parsed_port.to_string() })
}

fn find_pos_server_section(lines: &[RawLine<'_>]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|line| line.content == SYBASE_SECTION_LINE)?;
    let end = lines[start + 1..]
        .iter()
        .position(|line| is_section_header(line.content))
        .map(|offset| start + 1 + offset)
        .unwrap_or(lines.len());
    Some((start, end))
}

pub(crate) fn parse_sybase_dsedit_bytes(bytes: &[u8]) -> SybaseDseditConfig {
    let lines = split_raw_lines(bytes);
    let Some((start, end)) = find_pos_server_section(&lines) else {
        return SybaseDseditConfig::default();
    };

    let mut first_master: Option<&[u8]> = None;
    let mut first_query: Option<&[u8]> = None;
    for line in &lines[start + 1..end] {
        if first_master.is_none() {
            if let Some(value) = line.content.strip_prefix(MASTER_PREFIX) {
                first_master = Some(value);
                continue;
            }
        }
        if first_query.is_none() {
            if let Some(value) = line.content.strip_prefix(QUERY_PREFIX) {
                first_query = Some(value);
            }
        }
    }

    // Prefer master=; only fall back to query= when master= is absent.
    first_master.or(first_query).and_then(parse_tcp_endpoint).unwrap_or_default()
}

fn normalize_section_spacing(lines: Vec<OwnedLine>, newline: &[u8]) -> Vec<u8> {
    let mut normalized: Vec<OwnedLine> = Vec::with_capacity(lines.len() + 4);

    for mut line in lines {
        if line.ending.is_empty() {
            line.ending = newline.to_vec();
        }
        if is_section_header(&line.content) {
            while normalized.last().is_some_and(|prev| is_blank_line(&prev.content)) {
                normalized.pop();
            }
            if !normalized.is_empty() {
                normalized.push(OwnedLine { content: Vec::new(), ending: newline.to_vec() });
            }
        }
        normalized.push(line);
    }

    while normalized.last().is_some_and(|prev| is_blank_line(&prev.content)) {
        normalized.pop();
    }
    if !normalized.is_empty() {
        normalized.push(OwnedLine { content: Vec::new(), ending: newline.to_vec() });
    }

    let total_len = normalized.iter().map(|line| line.content.len() + line.ending.len()).sum();
    let mut out = Vec::with_capacity(total_len);
    for line in normalized {
        out.extend_from_slice(&line.content);
        out.extend_from_slice(&line.ending);
    }
    out
}

pub(crate) fn update_sybase_dsedit_bytes(original: &[u8], host: &str, port: u16) -> Vec<u8> {
    let lines = split_raw_lines(original);
    let newline = lines.iter().find(|line| !line.ending.is_empty()).map(|line| line.ending).unwrap_or(DEFAULT_NEWLINE);
    let master_line = format!("master=TCP,{host},{port}").into_bytes();
    let query_line = format!("query=TCP,{host},{port}").into_bytes();

    let Some((section_start, section_end)) = find_pos_server_section(&lines) else {
        let mut updated: Vec<OwnedLine> = lines.iter().map(OwnedLine::from).collect();
        updated.push(OwnedLine { content: SYBASE_SECTION_LINE.to_vec(), ending: newline.to_vec() });
        updated.push(OwnedLine { content: master_line, ending: newline.to_vec() });
        updated.push(OwnedLine { content: query_line, ending: newline.to_vec() });
        return normalize_section_spacing(updated, newline);
    };

    let mut body: Vec<OwnedLine> = Vec::with_capacity(section_end - section_start + 2);
    let mut replaced_master = false;
    let mut replaced_query = false;

    for line in &lines[section_start + 1..section_end] {
        if line.content.starts_with(MASTER_PREFIX) {
            if !replaced_master {
                body.push(OwnedLine { content: master_line.clone(), ending: line.ending.to_vec() });
                replaced_master = true;
            }
            continue;
        }
        if line.content.starts_with(QUERY_PREFIX) {
            if !replaced_query {
                body.push(OwnedLine { content: query_line.clone(), ending: line.ending.to_vec() });
                replaced_query = true;
            }
            continue;
        }
        // Keep unrelated lines verbatim as raw bytes so non-UTF-8 comments stay intact.
        body.push(OwnedLine::from(line));
    }

    let mut missing = Vec::new();
    if !replaced_master {
        missing.push(OwnedLine { content: master_line, ending: newline.to_vec() });
    }
    if !replaced_query {
        missing.push(OwnedLine { content: query_line, ending: newline.to_vec() });
    }

    if !missing.is_empty() {
        let insert_idx = body.iter().rposition(|line| !is_blank_line(&line.content)).map(|idx| idx + 1).unwrap_or(0);
        body.splice(insert_idx..insert_idx, missing);
    }

    let mut updated = Vec::with_capacity(lines.len() + 2);
    updated.extend(lines[..section_start].iter().map(OwnedLine::from));
    updated.push(OwnedLine::from(&lines[section_start]));
    updated.extend(body);
    updated.extend(lines[section_end..].iter().map(OwnedLine::from));
    normalize_section_spacing(updated, newline)
}

pub(crate) fn read_sybase_dsedit_from_path(path: &Path) -> Result<SybaseDseditConfig, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(parse_sybase_dsedit_bytes(&bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(SybaseDseditConfig::default()),
        Err(err) => Err(format!("Failed to read {}: {err}", path.display())),
    }
}

pub(crate) fn read_sybase_dsedit_from_paths(paths: &[&Path]) -> Result<SybaseDseditConfig, String> {
    for path in paths {
        let config = read_sybase_dsedit_from_path(path)?;
        if !config.host.is_empty() {
            return Ok(config);
        }
    }
    Ok(SybaseDseditConfig::default())
}

pub(crate) fn save_sybase_dsedit_to_paths(paths: &[&Path], host: &str, port: &str) -> Result<(), String> {
    validate_host(host)?;
    let parsed_port = validate_port(port)?;

    let mut prepared = Vec::with_capacity(paths.len());
    for path in paths {
        let existing = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(format!("Failed to read {}: {err}", path.display())),
        };
        prepared.push((*path, update_sybase_dsedit_bytes(&existing, host, parsed_port)));
    }

    for (path, updated) in prepared {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed to create directory {}: {err}", parent.display()))?;
        }
        fs::write(path, updated).map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn save_sybase_dsedit_to_path(path: &Path, host: &str, port: &str) -> Result<(), String> {
    save_sybase_dsedit_to_paths(&[path], host, port)
}

#[cfg(target_os = "windows")]
fn sybase_sql_ini_paths() -> [&'static Path; 2] {
    SYBASE_SQL_INI_PATHS.map(Path::new)
}

#[tauri::command]
pub async fn read_sybase_dsedit() -> Result<SybaseDseditConfig, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| read_sybase_dsedit_from_paths(&sybase_sql_ini_paths()))
            .await
            .map_err(|err| format!("Task join error: {err}"))?
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("dsedit is only supported on Windows".to_string())
    }
}

#[tauri::command]
pub async fn save_sybase_dsedit(host: String, port: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(move || save_sybase_dsedit_to_paths(&sybase_sql_ini_paths(), &host, &port))
            .await
            .map_err(|err| format!("Task join error: {err}"))?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host, port);
        Err("dsedit is only supported on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        std::env::temp_dir().join(format!("dbx-dsedit-{name}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn missing_file_returns_empty_host_and_default_port() {
        let dir = unique_temp_dir("missing");
        let path = dir.join("sql.ini");
        let config = read_sybase_dsedit_from_path(&path).unwrap();
        assert_eq!(config, SybaseDseditConfig { host: String::new(), port: "5000".to_string() });
    }

    #[test]
    fn reads_pos_server_master_tcp_endpoint() {
        let content = b"[other]\r\nmaster=TCP,1.1.1.1,4100\r\n\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5001\r\nquery=TCP,10.5.9.96,5001\r\n";
        let config = parse_sybase_dsedit_bytes(content);
        assert_eq!(config, SybaseDseditConfig { host: "10.5.9.96".to_string(), port: "5001".to_string() });
    }

    #[test]
    fn strict_case_and_whitespace_matching() {
        for raw in [
            &b"[POS_SERVER]\r\nmaster=TCP,10.5.9.96,5000\r\n"[..],
            &b" [pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\n"[..],
            &b"[pos_server] \r\nmaster=TCP,10.5.9.96,5000\r\n"[..],
            &b"[pos_server]\r\nMaster=TCP,10.5.9.96,5000\r\n"[..],
            &b"[pos_server]\r\n master=TCP,10.5.9.96,5000\r\n"[..],
            &b"[pos_server]\r\nmaster = TCP,10.5.9.96,5000\r\n"[..],
            &b"[pos_server]\r\nmaster=tcp,10.5.9.96,5000\r\n"[..],
            &b"[pos_server]\r\nmaster=TCP, 10.5.9.96,5000\r\n"[..],
            &b"[pos_server]\r\nmaster=TCP,10.5.9.96,5000 \r\n"[..],
        ] {
            assert_eq!(parse_sybase_dsedit_bytes(raw), SybaseDseditConfig::default());
        }
    }

    #[test]
    fn falls_back_to_query_only_when_master_is_absent() {
        let query_only = b"[pos_server]\r\nquery=TCP,10.5.9.99,5002\r\n";
        assert_eq!(
            parse_sybase_dsedit_bytes(query_only),
            SybaseDseditConfig { host: "10.5.9.99".to_string(), port: "5002".to_string() }
        );

        let invalid_master = b"[pos_server]\r\nmaster=NLWNSCK,10.5.9.96,5000\r\nquery=TCP,10.5.9.99,5002\r\n";
        assert_eq!(parse_sybase_dsedit_bytes(invalid_master), SybaseDseditConfig::default());
    }

    #[test]
    fn save_creates_missing_directory_and_file_with_crlf_and_trailing_blank_line() {
        let dir = unique_temp_dir("create");
        let path = dir.join("client").join("ini").join("sql.ini");

        save_sybase_dsedit_to_path(&path, "10.5.9.96", "5000").unwrap();
        let written = fs::read(&path).unwrap();
        assert_eq!(written, b"[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n\r\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_preserves_other_sections_raw_gbk_bytes_and_deduplicates_keys() {
        // "; 中文注释" in GBK: 0xD6 0xD0 0xCE 0xC4
        let mut original = Vec::new();
        original.extend_from_slice(b"; ");
        original.extend_from_slice(&[0xD6, 0xD0, 0xCE, 0xC4]);
        original.extend_from_slice(
            b"\r\n[other_srv]\r\nmaster=TCP,1.2.3.4,4000\r\n\r\n[pos_server]\r\nmaster=NLWNSCK,1.1.1.1,4100\r\nmaster=TCP,2.2.2.2,4200\r\nextra=keep\r\n\r\n[tail]\r\nquery=TCP,9.9.9.9,9000\r\n",
        );

        let updated = update_sybase_dsedit_bytes(&original, "10.5.9.96", 5000);

        let mut expected = Vec::new();
        expected.extend_from_slice(b"; ");
        expected.extend_from_slice(&[0xD6, 0xD0, 0xCE, 0xC4]);
        expected.extend_from_slice(
            b"\r\n\r\n[other_srv]\r\nmaster=TCP,1.2.3.4,4000\r\n\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nextra=keep\r\nquery=TCP,10.5.9.96,5000\r\n\r\n[tail]\r\nquery=TCP,9.9.9.9,9000\r\n\r\n",
        );
        assert_eq!(updated, expected);
    }

    #[test]
    fn save_appends_section_with_single_blank_line_between_sections_and_at_eof() {
        let original = b"[other]\r\nmaster=TCP,1.1.1.1,4100";
        let updated = update_sybase_dsedit_bytes(original, "10.5.9.96", 5000);
        assert_eq!(
            updated,
            b"[other]\r\nmaster=TCP,1.1.1.1,4100\r\n\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n\r\n"
        );
    }

    #[test]
    fn save_normalizes_blank_lines_across_sections_and_is_idempotent() {
        let original = b" \r\n;; Sybase Interfaces file \r\n \r\n\r\n[other]\r\nmaster=TCP,1.1.1.1,4100\r\n[pos_server]\r\nmaster=TCP,2.2.2.2,4200\r\n   \r\n\r\n\r\n[tail]\r\nquery=TCP,9.9.9.9,9000\r\n\r\n   \r\n";
        let expected = b" \r\n;; Sybase Interfaces file \r\n\r\n[other]\r\nmaster=TCP,1.1.1.1,4100\r\n\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n\r\n[tail]\r\nquery=TCP,9.9.9.9,9000\r\n\r\n";

        let once = update_sybase_dsedit_bytes(original, "10.5.9.96", 5000);
        assert_eq!(once, expected);

        let twice = update_sybase_dsedit_bytes(&once, "10.5.9.96", 5000);
        assert_eq!(twice, expected);
    }

    #[test]
    fn read_from_paths_prefers_primary_and_falls_back_to_secondary() {
        let dir = unique_temp_dir("read-multi");
        let primary = dir.join("ini").join("sql.ini");
        let secondary = dir.join("client").join("ini").join("sql.ini");

        fs::create_dir_all(primary.parent().unwrap()).unwrap();
        fs::create_dir_all(secondary.parent().unwrap()).unwrap();
        fs::write(&primary, b";; header only\r\n \r\n").unwrap();
        fs::write(&secondary, b"[pos_server]\r\nmaster=TCP,10.5.9.96,5001\r\nquery=TCP,10.5.9.96,5001\r\n\r\n")
            .unwrap();

        let fallback = read_sybase_dsedit_from_paths(&[primary.as_path(), secondary.as_path()]).unwrap();
        assert_eq!(fallback, SybaseDseditConfig { host: "10.5.9.96".to_string(), port: "5001".to_string() });

        fs::write(&primary, b"[pos_server]\r\nmaster=TCP,10.5.9.88,5002\r\nquery=TCP,10.5.9.88,5002\r\n\r\n").unwrap();
        let preferred = read_sybase_dsedit_from_paths(&[primary.as_path(), secondary.as_path()]).unwrap();
        assert_eq!(preferred, SybaseDseditConfig { host: "10.5.9.88".to_string(), port: "5002".to_string() });

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_to_paths_updates_both_files_independently() {
        let dir = unique_temp_dir("save-multi");
        let primary = dir.join("ini").join("sql.ini");
        let secondary = dir.join("client").join("ini").join("sql.ini");

        fs::create_dir_all(primary.parent().unwrap()).unwrap();
        fs::write(&primary, b" \r\n;; Sybase Interfaces file \r\n \r\n").unwrap();

        save_sybase_dsedit_to_paths(&[primary.as_path(), secondary.as_path()], "10.5.9.96", "5000").unwrap();

        assert_eq!(
            fs::read(&primary).unwrap(),
            b" \r\n;; Sybase Interfaces file \r\n\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n\r\n"
        );
        assert_eq!(
            fs::read(&secondary).unwrap(),
            b"[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n\r\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_rejects_invalid_host_and_port() {
        let dir = unique_temp_dir("invalid");
        let primary = dir.join("ini").join("sql.ini");
        let secondary = dir.join("client").join("ini").join("sql.ini");
        let paths = [primary.as_path(), secondary.as_path()];

        assert!(save_sybase_dsedit_to_paths(&paths, "", "5000").is_err());
        assert!(save_sybase_dsedit_to_paths(&paths, "10.5.9.96,1", "5000").is_err());
        assert!(save_sybase_dsedit_to_paths(&paths, "10.5.9.96 ", "5000").is_err());
        assert!(save_sybase_dsedit_to_paths(&paths, "10.5.9.96", "").is_err());
        assert!(save_sybase_dsedit_to_paths(&paths, "10.5.9.96", "0").is_err());
        assert!(save_sybase_dsedit_to_paths(&paths, "10.5.9.96", "65536").is_err());
        assert!(save_sybase_dsedit_to_paths(&paths, "10.5.9.96", "50a0").is_err());
        assert!(!primary.exists());
        assert!(!secondary.exists());
    }
}
