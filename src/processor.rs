use crate::config::Config;
use crate::blocks::{self, Action};
use crate::{doctest, markdown, netlist, runhs, shockwaves, source, synthesis};
use crate::markdown::ErrAt;

use anyhow::{bail, Context, Result};
use mdbook_preprocessor::book::{Book, BookItem, Chapter};
use std::path::Path;
use std::fs;

pub(crate) struct Processor {
    pub config: Config,
}

impl Processor {
    pub fn run(&self, book: &mut Book) -> Result<()> {
        // clear generated folder
        let gen_dir = self.config.root.join(&self.config.book_source).join("generated");
        if gen_dir.exists() {
            fs::remove_dir_all(gen_dir).with_context(|| "Failed to remove `generated` directory")?;
        }

        for item in &mut book.items {
            if let BookItem::Chapter(chapter) = item {
                self.chapter(chapter)?;
            }
        }
        Ok(())
    }

    fn chapter(&self, chapter: &mut Chapter) -> Result<()> {
        let rel_path = chapter
            .path
            .as_deref()
            .unwrap_or_else(|| Path::new("<unknown chapter>"));
        let ch = rel_path.display().to_string();
        let path = self.config.chapter_path(rel_path);
        let display_path = self.config.display_path(&path);
        let blocks = markdown::blocks(&chapter.content, &display_path)?;

        let listings = blocks::make_listings(&blocks);

        let mut edits = Vec::new();
        for i in 0..blocks.len() {
            //if blocks[i].actions.is_empty() {continue};

            let code = blocks::assemble_code(i,&blocks);

            let mut main_output = None;
            let mut synthesis_output = None;

            let mut additions = vec![];
            if let Some(code) = &blocks[i].code_block {
                additions.push(source::code(code));
                for (anchor,title) in &blocks[i].in_listings {
                    // log::warn!("View listing {title} (#{anchor})");
                    let md_link = format!("\n\n<p class=\"link-to-full-listing\"><a href=\"#{anchor}\">View listing <code>{title}</code></a></p>\n");
                    additions.push(md_link);
                }
            }

            for action in &blocks[i].actions {
                match action {
                    //Action::Build => todo!(), // compile the code, but do not run it
                    Action::Run(main) => { // compile and run a main function
                        main_output = Some(runhs::run(&self.config, &path, blocks[i].line, main, &blocks::assemble_code(i,&blocks)).at(&ch,blocks[i].line)?);
                    }
                    Action::Eval(line,tests) => { // doctest
                        doctest::run(
                            &self.config,
                            &path,
                            *line,
                            blocks::assemble_code(i,&blocks),
                            tests
                        ).at(&ch,blocks[i].line)?;
                    }
                    Action::Verilog(top_entity) => { // create verilog
                        synthesis_output = Some(synthesis::run(
                            &self.config,
                            &path,
                            &blocks[i],
                            &code,
                            top_entity,
                        ).at(&ch,blocks[i].line)?);
                    }
                    Action::Surfer(attr) => { // run main function and run surfer on created vcd file
                        let Some(main_output) = &main_output else {
                            bail!("Cannot run surfer without first running a main function")
                        };
                        let output = shockwaves::run(
                            &self.config,
                            &path,
                            blocks[i].line,
                            attr,
                            main_output,
                        ).at(&ch,blocks[i].line)?;

                        let md = shockwaves::markdown(&self.config, rel_path, &output).at(&ch,blocks[i].line)?;
                        additions.push(md);
                    }
                    Action::Netlist(attr) => { // synthesize and create a netlist image
                        let Some(synthesis_output) = &synthesis_output else {
                            bail!("Cannot run netlist without first running Verilog synthesis")
                        };
                        let md = netlist::run(
                            &self.config,
                            &path,
                            &blocks[i],
                            attr,
                            synthesis_output,
                        ).at(&ch,blocks[i].line)?;
                        additions.push(md);
                    },
                }
            }

            let rendered_md = additions.join("");
            edits.push((i,blocks[i].start, blocks[i].end, rendered_md))
        }

        edits.sort_by_key(|edit| edit.0);
        for (_, start, end, replacement) in edits.into_iter().rev() {
            // log::warn!("replace {start}-{end} with {replacement}");
            chapter.content.replace_range(start..end, &replacement);
        }
        if !listings.is_empty() {
            chapter.content.push_str("\n\n## Full code listings\n");
            for (anchor, title, source) in &listings {
                chapter.content.push_str(&source::listing(anchor, title, source));
            }
        }

        for item in &mut chapter.sub_items {
            if let BookItem::Chapter(chapter) = item {
                self.chapter(chapter)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::ClashPreprocessor;
    use mdbook_preprocessor::Preprocessor;

    #[test]
    fn supports_only_html() {
        let preprocessor = ClashPreprocessor;
        assert!(preprocessor.supports_renderer("html").unwrap());
        assert!(!preprocessor.supports_renderer("markdown").unwrap());
    }
}
