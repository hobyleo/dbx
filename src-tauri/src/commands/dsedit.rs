use serde::Serialize;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

#[cfg(target_os = "windows")]
const SYBASE_SQL_INI_PATH: &str = r"C:\sybase\client\ini\sql.ini";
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

pub(crate) fn update_sybase_dsedit_bytes(original: &[u8], host: &str, port: u16) -> Vec<u8> {
    let lines = split_raw_lines(original);
    let newline = lines.iter().find(|line| !line.ending.is_empty()).map(|line| line.ending).unwrap_or(DEFAULT_NEWLINE);
    let master_line = format!("master=TCP,{host},{port}").into_bytes();
    let query_line = format!("query=TCP,{host},{port}").into_bytes();

    let Some((section_start, section_end)) = find_pos_server_section(&lines) else {
        let mut out = Vec::with_capacity(original.len() + master_line.len() + query_line.len() + 32);
        out.extend_from_slice(original);
        if !original.is_empty() && !original.ends_with(b"\n") {
            out.extend_from_slice(newline);
        }
        out.extend_from_slice(SYBASE_SECTION_LINE);
        out.extend_from_slice(newline);
        out.extend_from_slice(&master_line);
        out.extend_from_slice(newline);
        out.extend_from_slice(&query_line);
        out.extend_from_slice(newline);
        return out;
    };

    let mut header_ending = lines[section_start].ending.to_vec();
    let mut body: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(section_end - section_start + 2);
    let mut replaced_master = false;
    let mut replaced_query = false;

    for line in &lines[section_start + 1..section_end] {
        if line.content.starts_with(MASTER_PREFIX) {
            if !replaced_master {
                body.push((master_line.clone(), line.ending.to_vec()));
                replaced_master = true;
            }
            continue;
        }
        if line.content.starts_with(QUERY_PREFIX) {
            if !replaced_query {
                body.push((query_line.clone(), line.ending.to_vec()));
                replaced_query = true;
            }
            continue;
        }
        // Keep unrelated lines verbatim as raw bytes so non-UTF-8 comments stay intact.
        body.push((line.content.to_vec(), line.ending.to_vec()));
    }

    let mut missing = Vec::new();
    if !replaced_master {
        missing.push((master_line, newline.to_vec()));
    }
    if !replaced_query {
        missing.push((query_line, newline.to_vec()));
    }

    if !missing.is_empty() {
        let insert_idx = body.iter().rposition(|(content, _)| !content.is_empty()).map(|idx| idx + 1).unwrap_or(0);
        if insert_idx == 0 {
            if header_ending.is_empty() {
                header_ending = newline.to_vec();
            }
        } else if body[insert_idx - 1].1.is_empty() {
            body[insert_idx - 1].1 = newline.to_vec();
        }
        body.splice(insert_idx..insert_idx, missing);
    }

    let mut out = Vec::with_capacity(original.len() + 64);
    for line in &lines[..section_start] {
        out.extend_from_slice(line.content);
        out.extend_from_slice(line.ending);
    }
    out.extend_from_slice(lines[section_start].content);
    out.extend_from_slice(&header_ending);
    for (content, ending) in body {
        out.extend_from_slice(&content);
        out.extend_from_slice(&ending);
    }
    for line in &lines[section_end..] {
        out.extend_from_slice(line.content);
        out.extend_from_slice(line.ending);
    }
    out
}

pub(crate) fn read_sybase_dsedit_from_path(path: &Path) -> Result<SybaseDseditConfig, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(parse_sybase_dsedit_bytes(&bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(SybaseDseditConfig::default()),
        Err(err) => Err(format!("Failed to read {}: {err}", path.display())),
    }
}

pub(crate) fn save_sybase_dsedit_to_path(path: &Path, host: &str, port: &str) -> Result<(), String> {
    validate_host(host)?;
    let parsed_port = validate_port(port)?;

    let existing = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(format!("Failed to read {}: {err}", path.display())),
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("Failed to create directory {}: {err}", parent.display()))?;
    }

    let updated = update_sybase_dsedit_bytes(&existing, host, parsed_port);
    fs::write(path, updated).map_err(|err| format!("Failed to write {}: {err}", path.display()))
}

#[tauri::command]
pub async fn read_sybase_dsedit() -> Result<SybaseDseditConfig, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| read_sybase_dsedit_from_path(Path::new(SYBASE_SQL_INI_PATH)))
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
        tauri::async_runtime::spawn_blocking(move || {
            save_sybase_dsedit_to_path(Path::new(SYBASE_SQL_INI_PATH), &host, &port)
        })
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
    fn save_creates_missing_directory_and_file_with_crlf() {
        let dir = unique_temp_dir("create");
        let path = dir.join("client").join("ini").join("sql.ini");

        save_sybase_dsedit_to_path(&path, "10.5.9.96", "5000").unwrap();
        let written = fs::read(&path).unwrap();
        assert_eq!(written, b"[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n");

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
            b"\r\n[other_srv]\r\nmaster=TCP,1.2.3.4,4000\r\n\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nextra=keep\r\nquery=TCP,10.5.9.96,5000\r\n\r\n[tail]\r\nquery=TCP,9.9.9.9,9000\r\n",
        );
        assert_eq!(updated, expected);
    }

    #[test]
    fn save_appends_section_when_missing_without_trailing_newline() {
        let original = b"[other]\r\nmaster=TCP,1.1.1.1,4100";
        let updated = update_sybase_dsedit_bytes(original, "10.5.9.96", 5000);
        assert_eq!(
            updated,
            b"[other]\r\nmaster=TCP,1.1.1.1,4100\r\n[pos_server]\r\nmaster=TCP,10.5.9.96,5000\r\nquery=TCP,10.5.9.96,5000\r\n"
        );
    }

    #[test]
    fn save_rejects_invalid_host_and_port() {
        let dir = unique_temp_dir("invalid");
        let path = dir.join("sql.ini");

        assert!(save_sybase_dsedit_to_path(&path, "", "5000").is_err());
        assert!(save_sybase_dsedit_to_path(&path, "10.5.9.96,1", "5000").is_err());
        assert!(save_sybase_dsedit_to_path(&path, "10.5.9.96 ", "5000").is_err());
        assert!(save_sybase_dsedit_to_path(&path, "10.5.9.96", "").is_err());
        assert!(save_sybase_dsedit_to_path(&path, "10.5.9.96", "0").is_err());
        assert!(save_sybase_dsedit_to_path(&path, "10.5.9.96", "65536").is_err());
        assert!(save_sybase_dsedit_to_path(&path, "10.5.9.96", "50a0").is_err());
        assert!(!path.exists());
    }
}
