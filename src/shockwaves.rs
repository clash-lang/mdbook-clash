use crate::{
    blocks::{Block, BlockKind},
    cache, command,
    config::Config,
    source,
};
use anyhow::{bail, Context, Result};
use base64::Engine;
use std::{io::Result as IoResult, path::PathBuf};
use std::{fs, path::Path};

#[derive(Debug)]
pub(crate) struct OutputImage {
    pub file_path: String,
    pub resolution: (u32, u32),
}

impl OutputImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            file_path: "images/render.png".to_string(),
            resolution: (width, height),
        }
    }

    pub fn markdown(&self, config: &Config, cache_key: &str) -> IoResult<String> {
        let directory = cache::directory(config, "shockwaves", cache_key);
        let source_path = directory.join(&self.file_path);
        let image_data = fs::read(source_path)?;
        let encoder_engine = base64::engine::general_purpose::STANDARD;
        let base64_encoded = encoder_engine.encode(image_data);

        Ok(format!(
            r#"<img src="{}" width="{}" height="{}">"#,
            format!("data:image/png;base64,{base64_encoded}"),
            self.resolution.0,
            self.resolution.1
        ))
    }
}

#[derive(Debug)]
pub(crate) struct Output {
    pub cache_key: String,
    pub images: Vec<OutputImage>,
}

pub(crate) fn run(
    config: &Config,
    chapter: &Path,
    block: &Block,
    source_text: &str,
) -> Result<Output> {
    // Check if the shockwaves library is installed in the mdbook directory, if it is not then error
    // By enforcing that the wasm version is in the project root, we prevent cases where individual
    // people have different libraries installed
    if let Err(e) = std::fs::read(".surfer/translators/surfer_shockwaves.wasm") {
        let e: anyhow::Error = e.into();
        return Err(
            e.context("Could not read surfer_shockwaves.wasm library file, is it installed?")
        );
    }

    let BlockKind::Surfer(shockwaves) = &block.kind else {
        bail!("Tried using shockwaves integration with the wrong block kind",);
    };

    let cache_key = cache::key(
        config,
        "shockwaves",
        serde_json::json!({
            "source": source_text,
            "shockwave": shockwaves,
            "clash": config.clash_cmd,
            "clash_fingerprint": command::fingerprint(&config.clash_cmd)?,
            "clash_args": config.clash_args,
            "surfer": config.surfer_cmd,
            "surfer_fingerprint": command::fingerprint(&config.surfer_cmd)?,
        }),
    )?;

    let directory = cache::directory(config, "shockwaves", &cache_key);
    let _lock = cache::lock(&directory)?;
    let bin_dir = directory.join("bin");
    let shockwaves_vcd = match &shockwaves.generator_out_vcd {
        Some(out_path) => bin_dir.join(out_path),
        None => bin_dir.join("waveform.vcd"),
    };
    // TODO: we don't do much of anything with the json, although the plugin needs it
    // Maybe we should add a check to see if it's there?
    let _shockwaves_json = bin_dir.join("waveform.json");
    let image_dir = directory.join("images");
    let output_image = image_dir.join("render.png");

    if cache::hit(config, &directory, "shockwaves", &cache_key)? {
        log::info!(
            "shockwaves cache hit for {}:{}",
            config.display_path(chapter),
            block.line
        );
        return Ok(Output {
            cache_key,
            images: vec![OutputImage::new(shockwaves.width, shockwaves.height)],
        });
    }
    cache::reset(&directory)?;

    let module = source::module_name(source_text);
    let module_path = source::module_path(&directory.join("src"), &module);
    log::info!("Module path {module_path:?} (module: {module:?})");
    fs::create_dir_all(module_path.parent().expect("module has a parent"))
        .with_context(|| format!("failed to create source directory for {module}"))?;
    fs::create_dir_all(&bin_dir)
        .with_context(|| format!("failed to create {}", bin_dir.display()))?;
    fs::create_dir_all(&image_dir)
        .with_context(|| format!("failed to create image directory {}", image_dir.display()))?;
    fs::write(&module_path, source_text)
        .with_context(|| format!("failed to write {}", module_path.display()))?;

    let bin_exec = bin_dir.join(&module);

    let mut clash_args = config.clash_args.clone();
    clash_args.extend([
        module_path.display().to_string(),
        "-main-is".to_string(),
        match shockwaves.generator_main.clone() {
            Some(main) => format!("{}.{}", module, main),
            None => format!("{}.main{}", module, block.index),
        },
        "-outputdir".to_string(),
        bin_dir.display().to_string(),
        "-o".to_string(),
        bin_exec.display().to_string(),
    ]);
    let default_styling = "scope_add_recursive logic; item_compound_unfold_all; set_time_unit none; variable_list_width 150; set_visible_variable_values false";
    let surfer_args = vec![
        "-C".to_string(),
        format!(
            "load_file {}; {}; zoom_to -1 {}; {}; save_image {}x{} {}",
            shockwaves_vcd.display().to_string(),
            (shockwaves.override_default_style == Some(true))
                .then_some("")
                .unwrap_or(default_styling),
            shockwaves.cycle_end - shockwaves.cycle_start - 1,
            shockwaves.surfer_batch.join(";"),
            shockwaves.width,
            shockwaves.height,
            output_image.display().to_string()
        ),
        "oneshot".to_string(),
    ];

    command::run_and_display(&config.clash_cmd, &clash_args, None)?;
    command::run_and_display(&vec![bin_exec.display().to_string()], &[], Some(bin_dir))?;
    command::run_and_display(&config.surfer_cmd, &surfer_args, None)?;

    cache::commit(config, &directory, "shockwaves", &cache_key)?;

    Ok(Output {
        cache_key,
        images: vec![OutputImage::new(shockwaves.width, shockwaves.height)],
    })
}

/// Render the markdown for a particular shockwaves block
pub(crate) fn markdown(config: &Config, output: &Output) -> IoResult<String> {
    let cache_key = &output.cache_key;
    let mut full_md = String::new();
    for image in output.images.iter() {
        full_md.push_str(&image.markdown(config, cache_key)?);
        full_md.push_str("\n\n");
    }
    Ok(full_md)
}
