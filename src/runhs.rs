use crate::{
    cache,
    command, command::ExitOk,
    config::Config,
    source,
};
use anyhow::{Context, Result};
use std::{fs, path::Path, path::PathBuf};

#[derive(Debug)]
pub(crate) struct Output {
    pub run_dir: PathBuf,
    // pub main: String,
    pub cache_key: String,
    pub output_hash: String,
}

pub(crate) fn run(
    config: &Config,
    chapter: &Path,
    line: usize,
    main: &str,
    source_text: &str,
) -> Result<Output> {
    let cache_key = cache::key(
        config,
        "main",
        serde_json::json!({
            "source": source_text,
            "main": main,
            "clash": config.clash_cmd,
            "clash_fingerprint": command::fingerprint(&config.clash_cmd)?,
            "clash_args": config.clash_args,
        }),
    )?;

    let directory = cache::directory(config, "main", &cache_key);
    let _lock = cache::lock(&directory)?;
    let bin_dir = directory.join("bin");
    let src_dir = directory.join("src");
    let run_dir = directory.join("run");

    if cache::hit(config, &directory, "main", &cache_key)? {
        log::info!(
            "main function cache hit for {}:{}",
            config.display_path(chapter),
            line
        );
        let output_hash = cache::directory_hash(&run_dir)?;
        return Ok(Output {
            run_dir,
            // main: main.to_string(),
            cache_key,
            output_hash,
        });
    }
    cache::reset(&directory)?;

    let module = source::module_name(source_text);
    let module_path = source::module_path(&src_dir, &module);
    log::info!("Module path {module_path:?} (module: {module:?})");

    fs::create_dir_all(module_path.parent().expect("module has a parent"))
        .with_context(|| format!("failed to create source directory for {module}"))?;
    fs::create_dir_all(&bin_dir)
        .with_context(|| format!("failed to create {}", bin_dir.display()))?;
    fs::create_dir_all(&run_dir)
        .with_context(|| format!("failed to create {}", bin_dir.display()))?;
    
    fs::write(&module_path, source_text)
        .with_context(|| format!("failed to write {}", module_path.display()))?;

    let bin_exec = bin_dir.join(&module);

    let mut clash_args = config.clash_args.clone();
    clash_args.extend([
        module_path.display().to_string(),
        "-main-is".to_string(),
        format!("{}.{}",module,main),
        "-outputdir".to_string(),
        bin_dir.display().to_string(),
        "-o".to_string(),
        bin_exec.display().to_string(),
    ]);

    command::run_and_display(&config.clash_cmd, &clash_args, None)?.exit_ok()?;
    command::run_and_display(&vec![bin_exec.display().to_string()], &[], Some(run_dir.clone()))?.exit_ok()?;

    cache::commit(config, &directory, "main", &cache_key)?;
    let output_hash = cache::directory_hash(&run_dir)?;
    Ok(Output {
        run_dir,
        // main: main.to_string(),
        cache_key,
        output_hash,
    })
}
