//! Phase 4a CLI subcommands: `pkg-extract`, `tex-to-png`, and `scene-dump`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use frame_pkg::{PkgArchive, PkgError, TexFile, normalize_virtual_path};
use frame_render::{WeShaderStage, translate_we_shader};
use frame_scene::{
    MaterialDefinition, ModelDefinition, SceneDocument, SceneObjectKind, WallpaperProject,
};

/// `frame-tools pkg-extract <input.pkg> <output-dir>`
pub fn cmd_pkg_extract(args: &[String]) -> Result<(), String> {
    let pkg_path = args
        .first()
        .map(Path::new)
        .ok_or_else(|| "usage: frame-tools pkg-extract <input.pkg> <output-dir>".to_string())?;
    let out_dir = args
        .get(1)
        .map(Path::new)
        .ok_or_else(|| "usage: frame-tools pkg-extract <input.pkg> <output-dir>".to_string())?;

    let archive = PkgArchive::open(pkg_path).map_err(|e| e.to_string())?;
    let total_bytes: usize = archive.entries().iter().map(|e| e.length).sum();
    let written = archive.extract_all(out_dir).map_err(|e| e.to_string())?;

    println!(
        "Extracted {} ({}) -> `{}`: {} file(s), {} payload bytes.",
        pkg_path.display(),
        archive.magic(),
        out_dir.display(),
        written.len(),
        total_bytes
    );
    for (entry, path) in archive.entries().iter().zip(written.iter()) {
        println!(
            "  [{:>8} B] {} -> {}",
            entry.length,
            entry.normalized_path,
            path.display()
        );
    }
    Ok(())
}

/// `frame-tools tex-to-png <input.tex | dir | input.pkg> <output-dir>`
pub fn cmd_tex_to_png(args: &[String]) -> Result<(), String> {
    let input = args.first().map(Path::new).ok_or_else(|| {
        "usage: frame-tools tex-to-png <input.tex|dir|input.pkg> <output-dir>".to_string()
    })?;
    let out_dir = args.get(1).map(Path::new).ok_or_else(|| {
        "usage: frame-tools tex-to-png <input.tex|dir|input.pkg> <output-dir>".to_string()
    })?;

    let mut converted = 0usize;
    let mut unsupported: Vec<(String, String)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    if input.is_file() && has_ext(input, "pkg") {
        let archive = PkgArchive::open(input).map_err(|e| e.to_string())?;
        for entry in archive.entries() {
            if entry.normalized_path.to_ascii_lowercase().ends_with(".tex") {
                let rel_png = PathBuf::from(&entry.normalized_path).with_extension("png");
                let dst = out_dir.join(rel_png);
                convert_single_tex_bytes(
                    &entry.normalized_path,
                    archive.entry_bytes(entry),
                    &dst,
                    &mut converted,
                    &mut unsupported,
                    &mut warnings,
                );
            }
        }
    } else if input.is_file() {
        let bytes =
            fs::read(input).map_err(|e| format!("failed to read {}: {e}", input.display()))?;
        let stem = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("texture");
        let dst = out_dir.join(format!("{stem}.png"));
        convert_single_tex_bytes(
            &input.display().to_string(),
            &bytes,
            &dst,
            &mut converted,
            &mut unsupported,
            &mut warnings,
        );
    } else if input.is_dir() {
        let mut tex_files = Vec::new();
        collect_files_with_ext(input, "tex", &mut tex_files)?;
        for file_path in tex_files {
            let rel = file_path.strip_prefix(input).unwrap_or(&file_path);
            let dst = out_dir.join(rel).with_extension("png");
            let bytes = fs::read(&file_path)
                .map_err(|e| format!("failed to read {}: {e}", file_path.display()))?;
            convert_single_tex_bytes(
                &rel.display().to_string(),
                &bytes,
                &dst,
                &mut converted,
                &mut unsupported,
                &mut warnings,
            );
        }
    } else {
        return Err(format!("input path not found: `{}`", input.display()));
    }

    println!("\n=== tex-to-png Summary ===");
    println!("  Converted PNGs : {converted}");
    println!("  Unsupported    : {}", unsupported.len());
    if !unsupported.is_empty() {
        println!("  Unsupported texture details (explicitly reported, never silently skipped):");
        for (name, reason) in &unsupported {
            println!("    - {name}: {reason}");
        }
    }
    if !warnings.is_empty() {
        println!("  Header/format diagnostics ({}):", warnings.len());
        for w in &warnings {
            println!("    - {w}");
        }
    }

    Ok(())
}

fn convert_single_tex_bytes(
    label: &str,
    bytes: &[u8],
    dst_png: &Path,
    converted: &mut usize,
    unsupported: &mut Vec<(String, String)>,
    warnings: &mut Vec<String>,
) {
    let tex = match TexFile::from_bytes(bytes) {
        Ok(t) => t,
        Err(err) => {
            unsupported.push((label.to_string(), format!("parse error: {err}")));
            return;
        }
    };

    let unk_flags = tex.header.unknown_flag_bits();
    if unk_flags != 0 {
        warnings.push(format!("{label}: unknown TEXI flag bits 0x{unk_flags:08X}"));
    }
    if tex.trailing_bytes > 0 {
        warnings.push(format!(
            "{label}: {} unconsumed trailing bytes after TEXB/TEXS",
            tex.trailing_bytes
        ));
    }

    let img_count = tex.images.len();
    for idx in 0..img_count {
        let out_path = if img_count == 1 {
            dst_png.to_path_buf()
        } else {
            let stem = dst_png
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("tex");
            dst_png.with_file_name(format!("{stem}_img{idx}.png"))
        };
        match tex.write_png(idx, &out_path) {
            Ok((w, h)) => {
                println!(
                    "  [OK] {label} (img {idx}, {}, {:?}, {}x{}) -> {}",
                    tex.container_magic,
                    tex.header.format,
                    w,
                    h,
                    out_path.display()
                );
                *converted += 1;
            }
            Err(PkgError::UnsupportedTexFormat { format_id }) => {
                unsupported.push((
                    label.to_string(),
                    format!("unsupported pixel format ID {format_id}"),
                ));
            }
            Err(PkgError::EmbeddedVideoTexture) => {
                unsupported.push((
                    label.to_string(),
                    "embedded MP4 video texture (not a static PNG)".to_string(),
                ));
            }
            Err(err) => {
                unsupported.push((label.to_string(), err.to_string()));
            }
        }
    }
}

/// `frame-tools scene-dump <scene.json | scene.pkg | scene-folder>`
pub fn cmd_scene_dump(args: &[String]) -> Result<(), String> {
    let input = args.first().map(Path::new).ok_or_else(|| {
        "usage: frame-tools scene-dump <scene.json|scene.pkg|scene-folder>".to_string()
    })?;

    let mut archive: Option<PkgArchive> = None;
    let mut base_dir: Option<PathBuf> = None;
    let mut project_meta: Option<WallpaperProject> = None;

    let scene_json_text = if input.is_dir() {
        base_dir = Some(input.to_path_buf());
        if input.join("project.json").exists() {
            project_meta = Some(WallpaperProject::load_from_dir(input).map_err(|e| e.to_string())?);
        }
        let pkg_path = input.join("scene.pkg");
        let loose_scene = input.join("scene.json");
        if pkg_path.exists() {
            let pkg = PkgArchive::open(&pkg_path).map_err(|e| e.to_string())?;
            let text = read_utf8_from_pkg(&pkg, "scene.json")?;
            archive = Some(pkg);
            text
        } else if loose_scene.exists() {
            fs::read_to_string(&loose_scene)
                .map_err(|e| format!("failed to read `{}`: {e}", loose_scene.display()))?
        } else {
            return Err(format!(
                "neither `scene.pkg` nor `scene.json` found under `{}`",
                input.display()
            ));
        }
    } else if has_ext(input, "pkg") {
        let pkg = PkgArchive::open(input).map_err(|e| e.to_string())?;
        let text = read_utf8_from_pkg(&pkg, "scene.json")?;
        archive = Some(pkg);
        text
    } else {
        base_dir = input.parent().map(Path::to_path_buf);
        fs::read_to_string(input)
            .map_err(|e| format!("failed to read `{}`: {e}", input.display()))?
    };

    let scene = SceneDocument::parse_str(&scene_json_text)
        .map_err(|e| format!("failed to parse scene.json: {e}"))?;

    println!("=== Scene Dump: {} ===", input.display());
    if let Some(proj) = &project_meta {
        println!(
            "Project: title={:?} type={:?} file={:?} properties={}",
            proj.title,
            proj.wallpaper_type(),
            proj.file,
            proj.all_properties().len()
        );
    }
    if let Some(pkg) = &archive {
        println!(
            "Archive: {} ({} entries, data_base=0x{:X})",
            pkg.magic(),
            pkg.entries().len(),
            pkg.data_base_offset()
        );
    }

    if let Some(ortho) = &scene.general.orthogonalprojection {
        println!("Projection: orthogonal {}x{}", ortho.width, ortho.height);
    }
    println!(
        "Camera: eye={:?} center={:?} up={:?}",
        scene.camera.eye, scene.camera.center, scene.camera.up
    );
    println!(
        "General: bloom={:?} hdr={:?} clearcolor={:?}",
        scene.general.bloom.as_ref().and_then(|d| d.base_value()),
        scene.general.hdr,
        scene
            .general
            .clearcolor
            .as_ref()
            .and_then(|d| d.base_value()),
    );

    let mut kind_counts: BTreeMap<SceneObjectKind, usize> = BTreeMap::new();
    let mut total_effects = 0usize;
    let mut total_scripts = 0usize;
    let mut model_paths: BTreeSet<String> = BTreeSet::new();
    let mut effect_files: BTreeSet<String> = BTreeSet::new();

    for obj in &scene.objects {
        *kind_counts.entry(obj.kind()).or_insert(0) += 1;
        total_effects += obj.effects.len();
        total_scripts += obj.script_binding_count();
        if let Some(img) = &obj.image {
            model_paths.insert(normalize_virtual_path(img));
        }
        for eff in &obj.effects {
            if !eff.file.is_empty() {
                effect_files.insert(normalize_virtual_path(&eff.file));
            }
        }
    }

    println!(
        "\nObjects ({} total, {} effects, {} script bindings):",
        scene.objects.len(),
        total_effects,
        total_scripts
    );
    for (kind, count) in &kind_counts {
        println!("  - {kind:?}: {count}");
    }
    for (idx, obj) in scene.objects.iter().enumerate() {
        println!(
            "  [{idx:>2}] id={:?} kind={:?} name={:?} effects={} scripts={}",
            obj.id,
            obj.kind(),
            obj.name,
            obj.effects.len(),
            obj.script_binding_count()
        );
    }

    // Resolve referenced models & materials when available in pkg or base_dir.
    let mut unknown_fields = scene.collect_all_unknown_fields();
    let mut shaders: BTreeSet<String> = BTreeSet::new();
    let mut textures: BTreeSet<String> = BTreeSet::new();
    let mut resolved_materials = 0usize;

    for model_path in &model_paths {
        if let Some(model_txt) =
            read_optional_asset(archive.as_ref(), base_dir.as_deref(), model_path)
            && let Ok(model) = ModelDefinition::parse_str(&model_txt)
        {
            model.collect_unknown_fields(model_path, &mut unknown_fields);
            if let Some(mat_path) = &model.material {
                let norm_mat = normalize_virtual_path(mat_path);
                if let Some(mat_txt) =
                    read_optional_asset(archive.as_ref(), base_dir.as_deref(), &norm_mat)
                    && let Ok(mat) = MaterialDefinition::parse_str(&mat_txt)
                {
                    resolved_materials += 1;
                    mat.collect_unknown_fields(&norm_mat, &mut unknown_fields);
                    for pass in &mat.passes {
                        if let Some(sh) = &pass.shader {
                            shaders.insert(sh.clone());
                        }
                        for tex in pass.textures.iter().flatten() {
                            textures.insert(normalize_virtual_path(tex));
                        }
                    }
                }
            }
        }
    }

    println!(
        "\nReferenced Assets: models={}, resolved_materials={}, unique_effects={}, unique_shaders={}, unique_textures={}",
        model_paths.len(),
        resolved_materials,
        effect_files.len(),
        shaders.len(),
        textures.len()
    );
    if !shaders.is_empty() {
        println!("  Shaders: {:?}", shaders.iter().collect::<Vec<_>>());
    }
    if !effect_files.is_empty() {
        println!("  Effects: {:?}", effect_files.iter().collect::<Vec<_>>());
    }

    // Explicit texture format audit if archive is loaded.
    if let Some(pkg) = &archive {
        let mut supported_tex = 0usize;
        let mut unsupported_tex = Vec::new();
        for entry in pkg.entries() {
            if entry.normalized_path.to_ascii_lowercase().ends_with(".tex") {
                match TexFile::from_bytes(pkg.entry_bytes(entry)) {
                    Ok(tex) if tex.is_video_mp4 || tex.header.is_video_flag() => {
                        unsupported_tex.push(format!(
                            "{}: embedded MP4 video ({})",
                            entry.normalized_path, tex.container_magic
                        ));
                    }
                    Ok(tex) if !tex.header.format.is_supported_for_png() => {
                        unsupported_tex.push(format!(
                            "{}: unsupported format {:?} ({})",
                            entry.normalized_path, tex.header.format, tex.container_magic
                        ));
                    }
                    Ok(_) => supported_tex += 1,
                    Err(err) => {
                        unsupported_tex
                            .push(format!("{}: parse error ({err})", entry.normalized_path));
                    }
                }
            }
        }
        println!(
            "\nTexture Audit (.tex in pkg): supported={supported_tex}, unsupported={}",
            unsupported_tex.len()
        );
        for item in &unsupported_tex {
            println!("  [UNSUPPORTED] {item}");
        }
    }

    // Explicit unknown-field audit (never silently ignored!).
    unknown_fields.sort();
    unknown_fields.dedup();
    println!(
        "\nUnknown / Unmodeled JSON Fields ({}):",
        unknown_fields.len()
    );
    if unknown_fields.is_empty() {
        println!("  (none)");
    } else {
        for field in &unknown_fields {
            println!("  - {field}");
        }
    }

    Ok(())
}

fn read_utf8_from_pkg(pkg: &PkgArchive, path: &str) -> Result<String, String> {
    let bytes = pkg
        .get_bytes(path)
        .ok_or_else(|| format!("`{path}` not found inside .pkg archive"))?;
    String::from_utf8(bytes.to_vec()).map_err(|e| format!("`{path}` is not valid UTF-8: {e}"))
}

fn read_optional_asset(
    pkg: Option<&PkgArchive>,
    base_dir: Option<&Path>,
    rel_path: &str,
) -> Option<String> {
    if let Some(archive) = pkg
        && let Some(bytes) = archive.get_bytes(rel_path)
    {
        return String::from_utf8(bytes.to_vec()).ok();
    }
    if let Some(dir) = base_dir {
        let candidate = dir.join(rel_path);
        if candidate.is_file() {
            return fs::read_to_string(candidate).ok();
        }
    }
    None
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn collect_files_with_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read directory `{}`: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if p.is_dir() {
            collect_files_with_ext(&p, ext, out)?;
        } else if has_ext(&p, ext) {
            out.push(p);
        }
    }
    out.sort();
    Ok(())
}

/// `frame-tools shader-audit <we-assets-dir>`
/// Scans all `.vert` and `.frag` shaders under `<we-assets-dir>/shaders` and `<we-assets-dir>/effects`,
/// translating each through our clean-room WE -> GLSL 450 -> `naga` -> WGSL pipeline.
pub fn cmd_shader_audit(args: &[String]) -> Result<(), String> {
    let assets_dir = args.first().map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\assets")
    });
    if !assets_dir.is_dir() {
        return Err(format!(
            "WE assets directory not found: `{}` (pass path explicitly)",
            assets_dir.display()
        ));
    }

    let shaders_dir = assets_dir.join("shaders");
    let mut files = Vec::new();
    for subdir in ["shaders", "effects"] {
        let dir = assets_dir.join(subdir);
        if dir.is_dir() {
            collect_files_with_ext(&dir, "vert", &mut files)?;
            collect_files_with_ext(&dir, "frag", &mut files)?;
        }
    }
    files.sort();

    let mut passed = 0usize;
    let mut skipped_hlsl = 0usize;
    let mut failed: Vec<(String, String)> = Vec::new();
    let combos = BTreeMap::new();

    for path in &files {
        let rel_label = path
            .strip_prefix(&assets_dir)
            .unwrap_or(path)
            .display()
            .to_string();
        // Skip WE's raw DX11 HLSL playlist transition shaders (`shaders\HLSL\dx11*.{vert,frag}`)
        // which are native HLSL (not WE scene GLSL shaders).
        if rel_label
            .replace('\\', "/")
            .to_ascii_lowercase()
            .starts_with("shaders/hlsl/")
        {
            skipped_hlsl += 1;
            continue;
        }
        let stage = if has_ext(path, "vert") {
            WeShaderStage::Vertex
        } else {
            WeShaderStage::Fragment
        };
        let src = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                failed.push((path.display().to_string(), format!("io: {e}")));
                continue;
            }
        };
        let parent_dir = path.parent().unwrap_or(&shaders_dir);
        let grandparent_dir = parent_dir.parent().unwrap_or(&shaders_dir);

        let res = translate_we_shader(&src, stage, &combos, None, |inc| {
            let candidates = [
                parent_dir.join(inc),
                grandparent_dir.join(inc),
                shaders_dir.join(inc),
                assets_dir.join(inc),
            ];
            for c in candidates {
                if c.is_file()
                    && let Ok(text) = fs::read_to_string(&c)
                {
                    return Some(text);
                }
            }
            None
        });

        match res {
            Ok(_) => passed += 1,
            Err(err) => failed.push((rel_label, err.to_string())),
        }
    }

    let total = files.len().saturating_sub(skipped_hlsl);
    let pct = if total > 0 {
        passed as f64 * 100.0 / total as f64
    } else {
        0.0
    };
    println!("=== WE Stock Shader -> naga/WGSL Corpus Audit ===");
    println!("Assets dir : {}", assets_dir.display());
    println!("Total GLSL : {total} (skipped {skipped_hlsl} raw DX11 HLSL shaders)");
    println!("Passed     : {passed} ({pct:.1}%)");
    println!("Failed     : {}", failed.len());

    if !failed.is_empty() {
        println!("\nAll {} failures:", failed.len());
        for (file, err) in &failed {
            let one_line = err.lines().next().unwrap_or(err);
            println!("  [FAIL] {file}: {one_line}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use frame_pkg::{TEX_FLAG_SRGB, build_synthetic_pkg, build_synthetic_tex_v3};

    #[test]
    fn end_to_end_pkg_extract_tex_to_png_and_scene_dump_on_synthetic_pkg() {
        let tmp = std::env::temp_dir().join("frame_rust_phase4a_e2e");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let dxt5_block = [255, 0, 0, 0, 0, 0, 0, 0, 0x00, 0xF8, 0x00, 0x00, 0, 0, 0, 0];
        let tex_dxt5 = build_synthetic_tex_v3(4, TEX_FLAG_SRGB, 4, 4, 4, 4, -1, true, &dxt5_block);
        let tex_rgba =
            build_synthetic_tex_v3(0, 0, 2, 2, 2, 2, -1, false, &[10, 20, 30, 255].repeat(4));
        let tex_unsupported = build_synthetic_tex_v3(77, 0, 4, 4, 4, 4, -1, false, &[0u8; 16]);

        let scene_json = br#"{
            "camera": { "center": "960 540 0", "eye": "960 540 100", "up": "0 1 0" },
            "general": { "orthogonalprojection": { "width": 1920, "height": 1080 }, "unknown_root_opt": 1 },
            "objects": [{
                "id": 10,
                "name": "BG",
                "image": "models/bg.json",
                "effects": [{ "file": "effects/waterwaves/effect.json", "visible": true }]
            }]
        }"#;
        let model_json = br#"{ "material": "materials/bg.json" }"#;
        let mat_json =
            br#"{ "passes": [{ "shader": "genericimage2", "textures": ["materials/bg.tex"] }] }"#;

        let pkg_bytes = build_synthetic_pkg(
            "PKGV0002",
            &[
                ("scene.json", scene_json),
                ("models/bg.json", model_json),
                ("materials/bg.json", mat_json),
                ("materials/bg.tex", &tex_dxt5),
                ("materials/rgba.tex", &tex_rgba),
                ("materials/bc_future.tex", &tex_unsupported),
            ],
        );
        let pkg_path = tmp.join("scene.pkg");
        fs::write(&pkg_path, pkg_bytes).unwrap();

        let extract_dir = tmp.join("extracted");
        cmd_pkg_extract(&[
            pkg_path.display().to_string(),
            extract_dir.display().to_string(),
        ])
        .expect("pkg-extract succeeds");
        assert!(extract_dir.join("scene.json").is_file());

        let png_dir = tmp.join("pngs");
        cmd_tex_to_png(&[
            pkg_path.display().to_string(),
            png_dir.display().to_string(),
        ])
        .expect("tex-to-png succeeds while explicitly reporting unsupported formats");
        assert!(png_dir.join("materials/bg.png").is_file());
        assert!(png_dir.join("materials/rgba.png").is_file());
        assert!(!png_dir.join("materials/bc_future.png").exists());

        cmd_scene_dump(&[pkg_path.display().to_string()]).expect("scene-dump succeeds");

        let _ = fs::remove_dir_all(&tmp);
    }
}
