fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "meditation_request",
        "meditation_reduced_motion",
        "codex_usage_today",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("unable to generate the desktop manifest");
}
