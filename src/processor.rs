use crate::config::Config;
use crate::blocks::{Action};
use crate::{doctest, markdown, netlist, shockwaves, source, synthesis};
use anyhow::{anyhow, Result};
use mdbook_preprocessor::book::{Book, BookItem, Chapter};
use std::path::Path;

pub(crate) struct Processor {
    pub config: Config,
}

impl Processor {
    pub fn run(&self, book: &mut Book) -> Result<()> {
        for item in &mut book.items {
            if let BookItem::Chapter(chapter) = item {
                self.chapter(chapter)?;
            }
        }
        Ok(())
    }

    fn chapter(&self, chapter: &mut Chapter) -> Result<()> {
        let path = chapter
            .path
            .as_deref()
            .unwrap_or_else(|| Path::new("<unknown chapter>"));
        let path = self.config.chapter_path(path);
        let display_path = self.config.display_path(&path);
        let blocks = markdown::blocks(&chapter.content, &display_path)?;

        let listings = markdown::make_listings(&blocks);

        let mut edits = Vec::new();
        for i in 0..blocks.len() {
            if blocks[i].actions.is_empty() {continue};

            let code = markdown::make_code(i,&blocks);
            let mut synthesis_output = None;

            let mut additions = vec![];
            if !blocks[i].hidden {
                additions.push(source::code(&blocks[i].code));
                for (anchor,title) in &blocks[i].in_listings {
                    let md_link = format!("\n\n<p class=\"listing-link\"><a href=\"#{anchor}\">View listing {title}</a></p>\n");
                    additions.push(md_link);
                }
            }

            for action in &blocks[i].actions {
                match action {
                    Action::Compile => todo!(),
                    Action::Run(_main) => todo!(),
                    Action::Eval(_expr,_res) => todo!(),
                    Action::Verilog(top_entity) => {
                        synthesis_output = Some(synthesis::run(
                            &self.config,
                            &path,
                            &blocks[i],
                            &code,
                            top_entity,
                        )?);
                    }
                    Action::Surfer(attr) => {
                        let output = shockwaves::run(
                            &self.config,
                            &path,
                            &blocks[i],
                            attr,
                            &code)?;
                        let md = shockwaves::markdown(&self.config, &output);
                        additions.push(md);
                    }
                    Action::Netlist(attr) => {
                        let md = netlist::run(
                            &self.config,
                            &path,
                            &blocks[i],
                            attr,
                            synthesis_output.as_ref().ok_or_else(||anyhow!("Cannot run netlist without first running Verilog synthesis"))?
                        )?;
                        additions.push(md);
                    },
                }
            }

            let rendered_md = additions.join("");
            if !blocks[i].hidden {
                edits.push((blocks[i].end,   blocks[i].end, rendered_md))
            } else {
                edits.push((blocks[i].start, blocks[i].end, rendered_md))
            }
        }

        edits.sort_by_key(|edit| edit.0);
        for (start, end, replacement) in edits.into_iter().rev() {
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
