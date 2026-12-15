use crate::{
    blocks::SurferAttributes,
    cache,
    command, command::ExitOk,
    config::Config,
    runhs,
};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path,PathBuf};

#[derive(Debug)]
pub(crate) struct OutputImage {
    pub file_path: PathBuf,
    pub resolution: (u32, u32),
}

impl OutputImage {
    pub fn new(path: PathBuf, width: u32, height: u32) -> Self {
        Self {
            file_path: path,
            resolution: (width, height),
        }
    }

    // pub fn markdown(&self, config: &Config, cache_key: &str) -> String {
    //     let directory = cache::directory(config, "shockwaves", cache_key);
    //     let image_path = directory.join(&self.file_path);
    //     format!(
    //         r#"<img src="{}" width="{}" height="{}">"#,
    //         image_path.display().to_string(),
    //         self.resolution.0,
    //         self.resolution.1
    //     )
    // }
}

#[derive(Debug)]
pub(crate) struct Output {
    pub cache_key: String,
    pub images: Vec<OutputImage>, //TODO: why is this a vector?
}

pub(crate) fn run(
    config: &Config,
    chapter: &Path,
    line: usize,
    attr: &SurferAttributes,
    main: &runhs::Output,
) -> Result<Output> {
    // Check if the shockwaves library is installed in the mdbook directory, if it is not then error
    // By enforcing that the wasm version is in the project root, we prevent cases where individual
    // people have different libraries installed
    // if let Err(e) = std::fs::read(".surfer/translators/surfer_shockwaves.wasm") { //TODO surfer can find it, so this link is probably relative to the wrong place
    //     let e: anyhow::Error = e.into();
    //     return Err(
    //         e.context("Could not read surfer_shockwaves.wasm library file, is it installed?")
    //     );
    // }

    let cache_key = cache::key(
        config,
        "shockwaves",
        serde_json::json!({
            "main": main.cache_key,
            "main_output": main.output_hash,
            "attributes": attr,
            "surfer": config.clash_cmd, // TODO this seems incorrect
            "surfer_fingerprint": command::fingerprint(&config.surfer_cmd)?,
        }),
    )?;

    let directory = cache::directory(config, "shockwaves", &cache_key);
    let _lock = cache::lock(&directory)?;

    let vcd = main.run_dir.join(attr.vcd.clone().unwrap_or_else(|| PathBuf::from("waveform.vcd")));
    // TODO: we don't do much of anything with the json, although the plugin needs it
    // Maybe we should add a check to see if it's there?
    // let _shockwaves_json = shockwaves_vcd.(transform to json);
    let image_dir = directory.join("images");
    let output_image = image_dir.join("render.png");

    if cache::hit(config, &directory, "shockwaves", &cache_key)? {
        log::info!(
            "shockwaves cache hit for {}:{}",
            config.display_path(chapter),
            line
        );
        return Ok(Output {
            cache_key,
            images: vec![OutputImage::new(output_image,attr.width, attr.height)],
        });
    }
    cache::reset(&directory)?;

    // check that vcd exists
    if !vcd.exists() {
        bail!("VCD file does not exist")
    }

    fs::create_dir_all(&image_dir)
        .with_context(|| format!("failed to create image directory"))?;

    let default_styling = "scope_add_recursive logic; item_compound_unfold_all; set_time_unit none; variable_list_width 150; set_visible_variable_values false; zoom_fit";
    let surfer_args = vec![
        "-C".to_string(),
        format!(
            "load_file {}; {}; {}; save_image {}x{} {}", // zoom_to -1 {};
            vcd.display().to_string(),
            (attr.override_default_style == true)
                .then_some("")
                .unwrap_or(default_styling),
            //0, // TODO: attr.cycle_end - shockwaves.cycle_start - 1, // questionable practices :/
            attr.surfer_batch.join(";"),
            attr.width,
            attr.height,
            output_image.display().to_string()
        ),
        "oneshot".to_string(),
    ];

    command::run_and_display(&config.surfer_cmd, &surfer_args, None)?.exit_ok()?;

    if !output_image.exists() {
        bail!("Failed to generate waveform image")
    }

    cache::commit(config, &directory, "shockwaves", &cache_key)?;
    Ok(Output {
        cache_key,
        images: vec![OutputImage::new(output_image,attr.width, attr.height)],
    })
}

pub(crate) fn markdown(config: &Config, chapter: &Path, output: &Output) -> Result<String> {
    let cache_key = &output.cache_key;
    Ok(output
        .images
        .iter()
        .map(|image| {
            let rel_path = PathBuf::new()
                .join("generated")
                .join(chapter.parent().expect("chapter has parent"))
                .join(format!("sw_{cache_key}.png"));
            let path = config.root
                .join(&config.book_source)
                .join(&rel_path);
            log::warn!("Copying image {:?} to {:?} based on chapter {:?}",image.file_path,path,chapter);

            fs::create_dir_all(path.parent().unwrap()).with_context(|| format!("Failed to create folder for {:?}",path))?;
            fs::copy(&image.file_path,&path).with_context(|| format!("Failed to copy image from {:?} to {:?}",image.file_path,path))?; // copy file
            Ok(format!(
                "<img src=\"{}\" width=\"{}\">\n", // do not set height, or the image might end up squashed!
                rel_path.display().to_string(),
                image.resolution.0
            ))
        })
        .collect::<Result<Vec<_>>>()?
        .join("\n\n")
    )
}
