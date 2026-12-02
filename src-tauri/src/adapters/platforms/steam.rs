//! Steam library discovery from local manifests (LIB-01).
//!
//! Reads `<steam>/steamapps/libraryfolders.vdf` and `<library>/steamapps/appmanifest_*.acf`.
//! The text KeyValues (VDF) format is not officially documented by Valve; the parser follows the
//! de-facto format used by these files and is covered by fixture tests. Read-only.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum SteamError {
    #[error("Steam installation not found")]
    NotInstalled,
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("VDF parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    /// Case-insensitive child lookup (Steam key casing is inconsistent across files).
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Obj(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(entries) => entries,
            Vdf::Str(_) => &[],
        }
    }
}

/// Parses a text VDF document. Returns the implicit root object.
pub fn parse_vdf(input: &str) -> Result<Vdf, SteamError> {
    let mut tokens = Tokenizer {
        chars: input.char_indices().peekable(),
        src: input,
    };
    let root = parse_object(&mut tokens, true)?;
    Ok(Vdf::Obj(root))
}

enum Token {
    Str(String),
    Open,
    Close,
}

struct Tokenizer<'a> {
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    src: &'a str,
}

impl Tokenizer<'_> {
    fn next_token(&mut self) -> Result<Option<Token>, SteamError> {
        loop {
            let Some(&(i, c)) = self.chars.peek() else {
                return Ok(None);
            };
            match c {
                c if c.is_whitespace() || c == '\u{feff}' => {
                    self.chars.next();
                }
                '/' if self.src[i..].starts_with("//") => {
                    for (_, c) in self.chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                '{' => {
                    self.chars.next();
                    return Ok(Some(Token::Open));
                }
                '}' => {
                    self.chars.next();
                    return Ok(Some(Token::Close));
                }
                '"' => {
                    self.chars.next();
                    return self.quoted().map(|s| Some(Token::Str(s)));
                }
                _ => return Ok(Some(Token::Str(self.bare()))),
            }
        }
    }

    fn quoted(&mut self) -> Result<String, SteamError> {
        let mut out = String::new();
        while let Some((_, c)) = self.chars.next() {
            match c {
                '"' => return Ok(out),
                '\\' => match self.chars.next().map(|(_, c)| c) {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => break,
                },
                c => out.push(c),
            }
        }
        Err(SteamError::Parse("unterminated string".into()))
    }

    fn bare(&mut self) -> String {
        let mut out = String::new();
        while let Some(&(_, c)) = self.chars.peek() {
            if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                break;
            }
            out.push(c);
            self.chars.next();
        }
        out
    }
}

fn parse_object(tokens: &mut Tokenizer, is_root: bool) -> Result<Vec<(String, Vdf)>, SteamError> {
    let mut entries = Vec::new();
    loop {
        let key = match tokens.next_token()? {
            None if is_root => return Ok(entries),
            None => return Err(SteamError::Parse("unexpected end of input".into())),
            Some(Token::Close) if !is_root => return Ok(entries),
            Some(Token::Close) => return Err(SteamError::Parse("unexpected '}'".into())),
            Some(Token::Open) => return Err(SteamError::Parse("unexpected '{'".into())),
            Some(Token::Str(k)) => k,
        };
        let value = match tokens.next_token()? {
            Some(Token::Str(v)) => Vdf::Str(v),
            Some(Token::Open) => Vdf::Obj(parse_object(tokens, false)?),
            _ => return Err(SteamError::Parse(format!("missing value for key '{key}'"))),
        };
        entries.push((key, value));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamApp {
    pub app_id: String,
    pub name: String,
    pub install_dir: PathBuf,
    pub library_path: PathBuf,
    /// Raw `StateFlags` value; bit 4 = fully installed (community-documented, not official).
    pub state_flags: Option<u32>,
    pub fully_installed: bool,
    pub build_id: Option<String>,
    pub size_on_disk: Option<u64>,
    pub last_updated_unix: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub steam_root: PathBuf,
    pub libraries: Vec<PathBuf>,
    pub apps: Vec<SteamApp>,
    /// Non-fatal problems (unreadable library, malformed manifest). The scan continues.
    pub warnings: Vec<String>,
}

const STATE_FULLY_INSTALLED: u32 = 4;

pub fn parse_library_folders(text: &str) -> Result<Vec<PathBuf>, SteamError> {
    let root = parse_vdf(text)?;
    let folders = root
        .get("libraryfolders")
        .ok_or_else(|| SteamError::Parse("missing 'libraryfolders'".into()))?;
    Ok(folders
        .entries()
        .iter()
        .filter_map(|(_, v)| match v {
            Vdf::Obj(_) => v.get("path").and_then(Vdf::as_str).map(PathBuf::from),
            // Very old format: "1" "D:\\SteamLibrary"
            Vdf::Str(s) if !s.is_empty() && (s.contains('\\') || s.contains('/')) => {
                Some(PathBuf::from(s))
            }
            Vdf::Str(_) => None,
        })
        .collect())
}

pub fn parse_app_manifest(text: &str, library_path: &Path) -> Result<SteamApp, SteamError> {
    let root = parse_vdf(text)?;
    let state = root
        .get("AppState")
        .ok_or_else(|| SteamError::Parse("missing 'AppState'".into()))?;
    let field = |k: &str| state.get(k).and_then(Vdf::as_str).map(str::to_owned);
    let app_id = field("appid").ok_or_else(|| SteamError::Parse("missing appid".into()))?;
    let install_dir_name =
        field("installdir").ok_or_else(|| SteamError::Parse("missing installdir".into()))?;
    let state_flags = field("StateFlags").and_then(|s| s.parse().ok());
    Ok(SteamApp {
        name: field("name").unwrap_or_else(|| format!("Steam App {app_id}")),
        app_id,
        install_dir: library_path
            .join("steamapps")
            .join("common")
            .join(install_dir_name),
        library_path: library_path.to_path_buf(),
        state_flags,
        fully_installed: state_flags.is_some_and(|f| f & STATE_FULLY_INSTALLED != 0),
        build_id: field("buildid"),
        size_on_disk: field("SizeOnDisk").and_then(|s| s.parse().ok()),
        last_updated_unix: field("LastUpdated").and_then(|s| s.parse().ok()),
    })
}

/// Scans all libraries under `steam_root`. Duplicate app IDs (same app in two libraries) are
/// kept once, first library wins, and reported as a warning.
pub fn scan(steam_root: &Path) -> Result<ScanResult, SteamError> {
    let lib_file = steam_root.join("steamapps").join("libraryfolders.vdf");
    let mut warnings = Vec::new();
    let mut libraries = match std::fs::read_to_string(&lib_file) {
        Ok(text) => parse_library_folders(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(source) => {
            return Err(SteamError::Io {
                path: lib_file,
                source,
            });
        }
    };
    if !libraries.iter().any(|p| same_path(p, steam_root)) {
        libraries.insert(0, steam_root.to_path_buf());
    }

    let mut apps: Vec<SteamApp> = Vec::new();
    for library in &libraries {
        let steamapps = library.join("steamapps");
        let entries = match std::fs::read_dir(&steamapps) {
            Ok(entries) => entries,
            Err(e) => {
                warnings.push(format!("library {} not readable: {e}", library.display()));
                continue;
            }
        };
        let mut manifests: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"))
            })
            .collect();
        manifests.sort();
        for manifest in manifests {
            let parsed = std::fs::read_to_string(&manifest)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_app_manifest(&t, library).map_err(|e| e.to_string()));
            match parsed {
                Ok(app) if apps.iter().any(|a| a.app_id == app.app_id) => warnings.push(format!(
                    "duplicate appid {} in {}",
                    app.app_id,
                    library.display()
                )),
                Ok(app) => apps.push(app),
                Err(e) => warnings.push(format!("{}: {e}", manifest.display())),
            }
        }
    }
    Ok(ScanResult {
        steam_root: steam_root.to_path_buf(),
        libraries,
        apps,
        warnings,
    })
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Locates the Steam root via `HKCU\Software\Valve\Steam\SteamPath`.
#[cfg(windows)]
pub fn find_steam_root() -> Result<PathBuf, SteamError> {
    crate::adapters::windows::registry::read_string(
        crate::adapters::windows::registry::Hive::CurrentUser,
        r"Software\Valve\Steam",
        "SteamPath",
    )
    .map(PathBuf::from)
    .filter(|p| p.is_dir())
    .ok_or(SteamError::NotInstalled)
}

#[cfg(not(windows))]
pub fn find_steam_root() -> Result<PathBuf, SteamError> {
    Err(SteamError::NotInstalled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/steam")
    }

    #[test]
    fn parses_escapes_comments_and_nesting() {
        let v = parse_vdf("// c\n\"a\" { \"p\" \"C:\\\\x\\\\y\" \"q\\\"\" \"1\" }").unwrap();
        let a = v.get("A").unwrap();
        assert_eq!(a.get("p").unwrap().as_str(), Some("C:\\x\\y"));
        assert_eq!(a.get("q\"").unwrap().as_str(), Some("1"));
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(parse_vdf("\"a\" { \"b\" \"c\"").is_err());
        assert!(parse_vdf("\"a\" \"unterminated").is_err());
        assert!(parse_vdf("}").is_err());
    }

    #[test]
    fn scans_fixture_libraries() {
        let lib2 = fixture_root().join("library2");
        let text = std::fs::read_to_string(
            fixture_root().join("steam_root/steamapps/libraryfolders.vdf.in"),
        )
        .unwrap()
        .replace("@LIBRARY2@", &lib2.to_string_lossy().replace('\\', "\\\\"));
        let tmp = tempfile::tempdir().unwrap();
        // Copy the root library into a temp dir so the generated libraryfolders.vdf is not written
        // into the repository.
        let root = tmp.path().join("Steam");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::write(root.join("steamapps/libraryfolders.vdf"), text).unwrap();
        for name in ["appmanifest_620.acf", "appmanifest_999.acf"] {
            std::fs::copy(
                fixture_root().join("steam_root/steamapps").join(name),
                root.join("steamapps").join(name),
            )
            .unwrap();
        }

        let first = scan(&root).unwrap();
        let ids: Vec<_> = first.apps.iter().map(|a| a.app_id.as_str()).collect();
        assert_eq!(ids, ["620", "1145360"]);
        assert_eq!(first.apps[0].name, "Portal 2");
        assert!(first.apps[0].fully_installed);
        assert_eq!(first.apps[0].build_id.as_deref(), Some("8519406"));
        assert!(
            first.apps[0]
                .install_dir
                .ends_with("steamapps/common/Portal 2")
        );
        assert!(
            !first.apps[1].fully_installed,
            "StateFlags without the FullyInstalled bit must not count as installed"
        );
        assert_eq!(
            first.warnings.len(),
            1,
            "malformed manifest is a warning: {:?}",
            first.warnings
        );

        // Idempotent: a rescan yields the same result.
        let second = scan(&root).unwrap();
        assert_eq!(first.apps, second.apps);
    }

    #[test]
    fn missing_library_is_a_warning_not_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("steamapps")).unwrap();
        std::fs::write(
            tmp.path().join("steamapps/libraryfolders.vdf"),
            "\"libraryfolders\" { \"1\" { \"path\" \"Z:\\\\does\\\\not\\\\exist\" } }",
        )
        .unwrap();
        let result = scan(tmp.path()).unwrap();
        assert!(result.apps.is_empty());
        assert_eq!(result.warnings.len(), 1);
    }
}
