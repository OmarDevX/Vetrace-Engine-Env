use std::fs;
use std::path::{Path, PathBuf};

use vetrace_project::RayTracing;

use crate::{BuildError, BuildRequest, BuildResult};

/// Puts NVIDIA's libraries next to the exported game, if the project uses DLSS.
/// They come from beside the player template or from the SDK that `DLSS_SDK`
/// names. A game without them uses the engine's own denoiser.
pub(crate) fn copy_dlss(request: &BuildRequest, staging: &Path, warnings: &mut Vec<String>) -> BuildResult<()> {
    if request.project.manifest().rendering.ray_tracing != RayTracing::Dlss { return Ok(()); }
    let windows = request.preset.target.resolves_to_windows();
    let sdk = std::env::var_os("DLSS_SDK").map(PathBuf::from);
    let platform = if windows { "Windows_x86_64" } else { "Linux_x86_64" };
    let places = [
        request.player_template.parent().map(Path::to_owned),
        sdk.as_ref().map(|sdk| sdk.join("lib").join(platform).join("rel")),
    ];
    let Some(libraries) = places.iter().flatten().find_map(|place| libraries_in(place, windows)) else {
        warnings.push(
            "The project uses DLSS, but NVIDIA's libraries are neither beside the player template nor in the SDK that DLSS_SDK names. The game will use the engine's own denoiser instead."
                .to_owned(),
        );
        return Ok(());
    };
    for library in &libraries {
        let target = staging.join(library.file_name().unwrap_or_default());
        fs::copy(library, &target).map_err(|error| BuildError::io("copy DLSS library", &target, error))?;
    }
    if let Some(license) = sdk.map(|sdk| sdk.join("LICENSE.txt")).filter(|license| license.is_file()) {
        let licenses = staging.join("licenses");
        fs::create_dir_all(&licenses).map_err(|error| BuildError::io("create licenses directory", &licenses, error))?;
        let target = licenses.join("NVIDIA-DLSS.txt");
        fs::copy(&license, &target).map_err(|error| BuildError::io("copy DLSS license", &target, error))?;
    }
    warnings.push(
        "This export contains NVIDIA DLSS. Before you publish it, read \"Shipping a game with DLSS\" in docs/ray-tracing.md: NVIDIA asks for credits, notices, and a message before a commercial release."
            .to_owned(),
    );
    Ok(())
}

/// The libraries for Super Resolution and Ray Reconstruction, if a directory
/// has both.
fn libraries_in(directory: &Path, windows: bool) -> Option<[PathBuf; 2]> {
    let names = if windows { ["nvngx_dlss.dll", "nvngx_dlssd.dll"] } else { ["libnvidia-ngx-dlss.so", "libnvidia-ngx-dlssd.so"] };
    let files: Vec<PathBuf> = fs::read_dir(directory).ok()?.flatten().map(|entry| entry.path()).filter(|path| path.is_file()).collect();
    let find = |name: &str| {
        // On Linux, a version follows.
        files.iter().find(|file| file.file_name().is_some_and(|file| file.to_string_lossy().starts_with(name))).cloned()
    };
    Some([find(names[0])?, find(names[1])?])
}
