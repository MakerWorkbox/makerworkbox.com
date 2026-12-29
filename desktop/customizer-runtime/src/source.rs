use crate::{Document, ResolutionLock, digest, parameters};
use scad_engine::{
    MemoryFiles, join_path, normalize_path, parent_path,
    syntax::{self, FileId, Severity},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

const MAX_FILES: usize = 500;
const MAX_BYTES: usize = 50 * 1024 * 1024;
const MAX_DEPTH: usize = 32;

pub enum Source<'a> {
    Local(&'a Path, BTreeMap<String, &'a [u8]>),
    Snapshot(BTreeMap<String, Vec<u8>>),
}

fn check_path(path: &str) -> Result<(), String> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains(':')
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|part| part.is_empty() || part.ends_with(['.', ' ']))
        || normalize_path(path) != path
    {
        return Err(format!(
            "Invalid path or outside the selected folder: {path}"
        ));
    }
    let ext = path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "scad" | "cfg" | "dat" | "txt" | "json" | "stl" | "off" | "amf" | "3mf" | "obj" | "dxf"
        | "svg" | "png" | "ttf" | "otf" | "ttc" => Ok(()),
        _ => Err(format!("Unsupported file type: {path}")),
    }
}

pub(crate) fn is_font(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".ttf", ".otf", ".ttc"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Return normalized root-relative files needed by a pinned provider.
/// Use the engine's lexer so strings and comments cannot introduce includes.
/// Both import() expressions (JSON data) and module calls can refer to assets.
pub fn dependencies(path: &str, bytes: &[u8]) -> Result<Vec<String>, String> {
    use syntax::lexer::{Token, lex};
    check_path(path)?;
    if bytes.len() > MAX_BYTES {
        return Err("File exceeds 50 MiB".into());
    }
    if !path.to_ascii_lowercase().ends_with(".scad") {
        return Ok(vec![]);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{path}: expected UTF-8"))?;
    let lexed = lex(text, FileId(0));
    if let Some(error) = lexed
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
    {
        return Err(format!("{path}: {}", error.message));
    }
    let mut found = BTreeSet::new();
    for (i, (token, _)) in lexed.tokens.iter().enumerate() {
        let name = match token {
            Token::Include(name) | Token::Use(name) => {
                if !name.to_ascii_lowercase().ends_with(".scad")
                    && !(matches!(token, Token::Use(_)) && is_font(name))
                {
                    return Err(format!("{path}: unsupported library {name}"));
                }
                name
            }
            Token::Ident(call)
                if matches!(
                    call.as_str(),
                    "import"
                        | "import_stl"
                        | "import_dxf"
                        | "import_off"
                        | "surface"
                        | "dxf_dim"
                        | "dxf_cross"
                ) =>
            {
                let Some(name) = asset_path(&lexed.tokens[i + 1..]) else {
                    continue;
                };
                name
            }
            _ => continue,
        };

        let child = join_path(parent_path(path), name);
        check_path(&child).map_err(|e| format!("{path} → {e}"))?;
        found.insert(child);
        if found.len() > MAX_FILES {
            return Err(format!("Document exceeds {MAX_FILES} files"));
        }
    }
    Ok(found.into_iter().collect())
}

fn asset_path(tokens: &[(syntax::lexer::Token, syntax::Span)]) -> Option<&str> {
    use syntax::lexer::Token::{Ident, Punct, String};
    let [(Punct("("), _), rest @ ..] = tokens else {
        return None;
    };
    if let [(String(name), _), (Punct("," | ")"), _), ..] = rest {
        return Some(name);
    }
    let mut depth = 0usize;
    for (i, (token, _)) in rest.iter().enumerate() {
        match token {
            Punct("(" | "[") => depth += 1,
            Punct(")" | "]") if depth == 0 => break,
            Punct(")" | "]") => depth -= 1,
            Ident(arg) if depth == 0 && arg == "file" => {
                if let [
                    (Punct("="), _),
                    (String(name), _),
                    (Punct("," | ")"), _),
                    ..,
                ] = &rest[i + 1..]
                {
                    return Some(name);
                }
            }
            _ => {}
        }
    }
    None
}

struct Loader<'a> {
    source: Source<'a>,
    document: Document,
    remaining: usize,
    visiting: BTreeSet<String>,
    heights: BTreeMap<String, usize>,
}

impl Loader<'_> {
    fn load(&mut self, path: &str, depth: usize) -> Result<usize, String> {
        check_path(path)?;
        let cached = self.heights.get(path).copied();
        if depth + cached.unwrap_or(0) > MAX_DEPTH {
            return Err(format!("Dependency depth exceeds {MAX_DEPTH} at {path}"));
        }
        if let Some(height) = cached {
            return Ok(height);
        }
        if !self.visiting.insert(path.into()) {
            return Err(format!("Dependency cycle at {path}"));
        }
        if self.document.lock.files.len() == MAX_FILES {
            return Err(format!("Document exceeds {MAX_FILES} files"));
        }
        let bytes = match &mut self.source {
            Source::Local(root, buffers) => {
                let buffer = buffers.get(path);
                #[cfg(windows)]
                let buffer = buffer.or_else(|| {
                    let folded = path.to_lowercase();
                    buffers.iter().find(|(name, _)| name.to_lowercase() == folded).map(|(_, bytes)| bytes)
                });
                match buffer {
                Some(bytes) if bytes.len() > self.remaining => return Err("Document exceeds 50 MiB".into()),
                Some(bytes) => bytes.to_vec(),
                None => crate::local::read(root, path, self.remaining)?,
                }
            },
            Source::Snapshot(files) => files
                .remove(path)
                .ok_or_else(|| format!("Missing file: {path}"))?,
        };
        self.remaining = self
            .remaining
            .checked_sub(bytes.len())
            .ok_or("Document exceeds 50 MiB")?;
        self.document.lock.files.insert(path.into(), digest(&bytes));
        let mut height = 0;
        if path.to_ascii_lowercase().ends_with(".scad") {
            let source =
                std::str::from_utf8(&bytes).map_err(|_| format!("{path}: expected UTF-8"))?;
            let parsed = syntax::parse(source, FileId(0));
            if let Some(d) = parsed
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Error)
            {
                return Err(format!("{path}: {}", d.message));
            }
            if depth == 0 {
                self.document.parameters = parameters::analyze(source, &parsed)?;
                let schema = parameters::schema(&self.document.parameters);
                self.document.lock.schema =
                    digest(&serde_json::to_vec(&schema).map_err(|e| e.to_string())?);
            }
            drop(parsed);
            for child in dependencies(path, &bytes)? {
                let child_height = self
                    .load(&child, depth + 1)
                    .map_err(|e| format!("{path} → {e}"))?;
                height = height.max(child_height + 1);
            }
        }
        self.document.files.insert(path, Arc::<[u8]>::from(bytes));
        self.visiting.remove(path);
        self.heights.insert(path.into(), height);
        Ok(height)
    }
}

pub fn load(source: Source<'_>, entry: &str) -> Result<Document, String> {
    // Use an explicit stack for recursive parsing, as the engine does.
    #[cfg(target_arch = "wasm32")]
    return analyze(source, entry);
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("scad-analysis".into())
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, move || analyze(source, entry))
            .map_err(|e| format!("Cannot start analysis: {e}"))?
            .join()
            .map_err(|_| "SCAD analysis failed".to_string())?
    })
}

fn analyze(source: Source<'_>, entry: &str) -> Result<Document, String> {
    let entry = entry.replace('\\', "/");
    if !entry.to_ascii_lowercase().ends_with(".scad") {
        return Err("Choose a SCAD entry file".into());
    }
    if let Source::Snapshot(files) = &source {
        if files.len() > MAX_FILES || files.values().map(Vec::len).sum::<usize>() > MAX_BYTES {
            return Err("Snapshot exceeds 500 files or 50 MiB".into());
        }
        for path in files.keys() {
            check_path(path)?;
        }
    }
    let document = Document {
        entry: entry.clone(),
        lock: ResolutionLock {
            engine: "scad-engine@0.1.3".into(),
            files: BTreeMap::new(),
            schema: String::new(),
        },
        files: MemoryFiles::default(),
        parameters: vec![],
    };
    let mut loader = Loader {
        source,
        document,
        remaining: MAX_BYTES,
        visiting: BTreeSet::new(),
        heights: BTreeMap::new(),
    };
    loader.load(&entry, 0)?;
    Ok(loader.document)
}
