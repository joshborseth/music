//! `--shaders <dir>`: shader files read at run time, for authors, so an
//! edit to a `.glsl` shows on the next run without a build.
//!
//! Every program the renderer compiles goes through `gpu::program`, and
//! every shader file's text appears in its sources word for word (after
//! `#version`, the `FILM` define, and `#line`s), so the override is a
//! substitution there: each file the directory holds whose text differs
//! from the embedded one replaces that text wherever it appears. Files the
//! directory lacks keep their embedded text. The scene table (names, layers,
//! vertex counts, blending) stays compiled in, so a new file nothing names
//! is ignored, with a warning.

use std::borrow::Cow;
use std::path::Path;
use std::sync::OnceLock;

/// Every file in `shaders/` and its embedded text (`build.rs`).
const EMBEDDED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/film_shaders.rs"));

/// (embedded text, the directory's text) for each file that differs.
static OVERRIDES: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();

/// Read `dir`'s shader files. Returns the names overridden, and warnings.
pub fn load(dir: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|error| format!("--shaders {}: {error}", dir.display()))?;
    let mut overrides = Vec::new();
    let mut names = Vec::new();
    let mut warnings = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !(name.ends_with(".glsl") || name.ends_with(".vert") || name.ends_with(".frag")) {
            continue;
        }
        let Some((_, embedded)) = EMBEDDED.iter().find(|(file, _)| *file == name) else {
            warnings.push(format!(
                "--shaders: {name} is no shader the renderer compiles (the scene table is built in); ignored"
            ));
            continue;
        };
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("--shaders {}: {error}", path.display()))?;
        if text == *embedded {
            continue;
        }
        if embedded.trim().is_empty() {
            warnings.push(format!(
                "--shaders: {name} is empty in the build; can't override it"
            ));
            continue;
        }
        names.push(name.to_owned());
        overrides.push((*embedded, text));
    }
    names.sort();
    let _ = OVERRIDES.set(overrides);
    Ok((names, warnings))
}

/// `source` with each overridden file's text swapped for the directory's,
/// in one pass over the original (a replacement is never searched again).
pub fn rewrite(source: &str) -> Cow<'_, str> {
    let Some(overrides) = OVERRIDES.get().filter(|overrides| !overrides.is_empty()) else {
        return Cow::Borrowed(source);
    };
    let mut out = String::new();
    let mut at = 0;
    let mut changed = false;
    loop {
        // The earliest file's text from here; the longest where two start
        // at the same place.
        let next = overrides
            .iter()
            .filter_map(|(embedded, text)| {
                source[at..]
                    .find(embedded)
                    .map(|offset| (at + offset, embedded.len(), text))
            })
            .min_by_key(|(start, length, _)| (*start, std::cmp::Reverse(*length)));
        let Some((start, length, text)) = next else {
            break;
        };
        out.push_str(&source[at..start]);
        out.push_str(text);
        at = start + length;
        changed = true;
    }
    if !changed {
        return Cow::Borrowed(source);
    }
    out.push_str(&source[at..]);
    Cow::Owned(out)
}
