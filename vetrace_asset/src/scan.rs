use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use vetrace_project::{ProjectPath, ProjectPaths};

use crate::{AssetError, AssetRecord, AssetResult};

/// Where Studio keeps the scene that it plays, which is no asset.
pub(crate) const TEMPORARY_FOLDER: &str = ".vetrace";

#[derive(Clone, Debug)]
pub(crate) struct DiscoveredFile {
    pub source: ProjectPath,
    pub absolute: PathBuf,
    pub hash: String,
    pub size: u64,
    pub modified_unix_ms: u64,
}

/// Lists the files, and hashes those that aren't as `known`: reading all of a large
/// project takes long.
pub(crate) fn discover_files<'a>(
    paths: &ProjectPaths,
    known: impl IntoIterator<Item = &'a AssetRecord>,
) -> AssetResult<Vec<DiscoveredFile>> {
    let mut files = Vec::new();
    let known = known.into_iter().map(|record| (&record.source, record)).collect();
    visit_assets(paths, paths.assets(), &known, &mut files)?;
    files.sort_by(|left, right| left.source.cmp(&right.source));
    Ok(files)
}

fn visit_assets(
    paths: &ProjectPaths,
    directory: &Path,
    known: &HashMap<&ProjectPath, &AssetRecord>,
    output: &mut Vec<DiscoveredFile>,
) -> AssetResult<()> {
    let entries = fs::read_dir(directory)
        .map_err(|error| AssetError::io("scan asset directory", directory, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| AssetError::io("read asset directory entry", directory, error))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| AssetError::io("read asset metadata", &path, error))?;
        if metadata.file_type().is_symlink() { continue; }
        if metadata.is_dir() {
            if path.ends_with(TEMPORARY_FOLDER) { continue; }
            visit_assets(paths, &path, known, output)?;
        } else if metadata.is_file() {
            let source = paths.to_project_path(&path)
                .map_err(|error| AssetError::InvalidPath(error.to_string()))?;
            let size = metadata.len();
            let modified_unix_ms = metadata.modified().ok().map(system_time_ms).unwrap_or(0);
            let unchanged = known.get(&source).filter(|record| {
                modified_unix_ms > 0 && record.modified_unix_ms == modified_unix_ms && record.source_size == size
            });
            let hash = match unchanged {
                Some(record) => record.source_hash.clone(),
                None => hash_file(&path)?,
            };
            output.push(DiscoveredFile { source, absolute: path, hash, size, modified_unix_ms });
        }
    }
    Ok(())
}

fn hash_file(path: &Path) -> AssetResult<String> {
    let mut file = fs::File::open(path).map_err(|error| AssetError::io("open asset for hashing", path, error))?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|error| AssetError::io("hash asset", path, error))?;
        if count == 0 { break; }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn system_time_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().min(u64::MAX as u128) as u64
}
