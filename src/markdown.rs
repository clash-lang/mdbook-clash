use crate::blocks::{
    self,
    Block, Attributes, Action,
    block_attr, code_attr, surfer_attr, trace_attr, netlist_attr,
};
use crate::attributes::{RawAttributes, parse_attributes};
use crate::source;

use anyhow::{anyhow, bail, Result};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use std::path::PathBuf;

pub(crate) trait ErrAt {
    fn at(self, source: &str, line: usize) -> Self;
    fn within(self, source: &str) -> Self;
}

impl<T> ErrAt for Result<T> {
    fn at(self, source: &str, line: usize) -> Self {
        self.map_err(|err| anyhow!("error at {source}:{line}:1: {err}"))
    }
    fn within(self, source: &str) -> Self {
        self.map_err(|err| anyhow!("error in {source}: {err}"))
    }
}


pub(crate) fn blocks(content: &str, source: &str) -> Result<Vec<Block>> {
    let mut blocks = Vec::new();

    let mut active_code: Option<(String, usize, String)> = None; // info, start, code
    let mut active_html: Option<(usize, String)> = None; // start, html

    for (event, range) in Parser::new(content).into_offset_iter() {
        match event {
            // The Html event gets fired for html block start, end and their contents
            // So we need some internal state to keep track if we are inside of a <surfer> block or
            // not
            Event::Start(Tag::HtmlBlock) => {
                active_html = Some((range.start, String::new()));
            }
            Event::Html(raw) => {
                if let Some((_,ref mut html)) = active_html {
                    html.push_str(&raw);
                }
            }
            Event::End(TagEnd::HtmlBlock) => {
                if let Some((start,html)) = active_html.take() {
                    let html = html.trim();

                    if html.starts_with("<?") && html.ends_with("?>") { // <? tag options ?>
                        let line = content[..start.min(content.len())]
                            .bytes()
                            .filter(|byte| *byte == b'\n')
                            .count()
                            + 1;
                        let html = html[2..html.len() - 2].trim();
                        let (tag, options) = html.split_once(char::is_whitespace).unwrap_or((html, ""));

                        match tag {
                            "surfer" => {
                                let mut attr = parse_attributes(options).at(source,line)?;
                                let block_a = block_attr(&mut attr).at(source,line)?;
                                let surfer_a = surfer_attr(&mut attr).at(source,line)?;
                                attr.assert_empty().at(source,line)?;
                                
                                blocks.push(Block::new(String::new(),None,line,start,range.end,blocks.len(),block_a,vec![Action::Run(surfer_a.main.clone().unwrap_or("main".to_string())),Action::Surfer(surfer_a)]));
                            }
                            "trace" => {
                                let mut attr = parse_attributes(options).at(source,line)?;
                                let block_a = block_attr(&mut attr).at(source,line)?;
                                let mut surfer_a = surfer_attr(&mut attr).at(source,line)?;
                                let trace_a = trace_attr(&mut attr).at(source,line)?;
                                attr.assert_empty().at(source,line)?;

                                if block_a.group.is_some() {
                                    bail!("Trace blocks should not be included in a group because they introduce code; use `parent=` instead")
                                }
                                
                                if let Some(vcd) = surfer_a.vcd {
                                    bail!("Cannot set vcd file when using trace (currently set to {vcd:?})");
                                }
                                surfer_a.vcd = Some(PathBuf::from("waveform.vcd"));
                                
                                if let Some(main) = surfer_a.main {
                                    bail!("Cannot set main function when using trace (currently set to {main:?})");
                                }
                                surfer_a.main = Some("trace_main".to_string());
                                
                                let code = source::trace_code(&surfer_a.signals,&trace_a);

                                blocks.push(Block::new(code,None,line,start,range.end,blocks.len(),block_a,vec![Action::Run("trace_main".to_string()),Action::Surfer(surfer_a)]));
                            }
                            "netlist" => {
                                let mut attr = parse_attributes(options).at(source,line)?;
                                let block_a = block_attr(&mut attr).at(source,line)?;
                                let netlist_a = netlist_attr(&mut attr).at(source,line)?;
                                attr.assert_empty().at(source,line)?;
                                // log::error!("found netlist :D");
                                blocks.push(Block::new(String::new(),None,line,start,range.end,blocks.len(),block_a,vec![Action::Verilog(netlist_a.top_entity.clone()),Action::Netlist(netlist_a)]));
                            }
                            _ => {}
                        }
                    }
                }
                active_html = None;
            }

            // Standard fenced code blocks
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                active_code = Some((info.to_string(), range.start, String::new()));
            }
            Event::Text(text) => {
                if let Some((_, _, code)) = &mut active_code {
                    code.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                let Some((info, start, code)) = active_code.take() else {
                    continue;
                };
                let line = content[..start.min(content.len())]
                    .bytes()
                    .filter(|byte| *byte == b'\n')
                    .count()
                    + 1;
                
                let Some(mut attr) = attributes(&info).at(source,line)?
                else {
                    continue;
                };

                let block_a = block_attr(&mut attr).at(source,line)?;
                let code_a = code_attr(&mut attr).at(source,line)?;
                attr.assert_empty().at(source,line)?;

                let mut actions = vec![];
                if let Some(top_entity) = code_a.top_entity {
                    actions.push(Action::Verilog(top_entity));
                }
                if let Some(main) = code_a.main {
                    actions.push(Action::Run(main))
                }

                let (code_exec, tests) = source::split_doctests(&code);
                let id = blocks.len();
                blocks.push(Block::new(code_exec.to_string(),Some(code),line,start,range.end,id,block_a,actions));

                // doctest
                if !tests.is_empty() {
                    let mut block = Block::new(String::new(),None,line,range.end,range.end,blocks.len(),Attributes::default(),vec![Action::Eval(line,tests)]);
                    block.parent = Some(id);
                    blocks.push(block);
                }
            }
            _ => {}
        }
    }

    blocks::set_hidden(&mut blocks);
    blocks::set_parents(&mut blocks).within(source)?;
    blocks::check_cycles(&blocks).within(source)?;
    blocks::set_listings(&mut blocks).within(source)?;

//     for b in &blocks {
//         log::error!("
// Block: {} (line {} | {}-{})
// Parent: {:?}
// Actions: {:?}
// Listing: {:?} (part of {:?})
// Attr: {:?}
// Code:
//   {}
// Visible:
//   {}
// ",b.index,b.line,b.start,b.end,b.parent,b.actions,b.listing,b.in_listings,b.attr,b.code.replace("\n","\n  "),b.code_block.as_ref().map_or("-",|v|v).replace("\n","\n  "));
//     }

    Ok(blocks)
}



fn attributes(info: &str) -> Result<Option<RawAttributes>> {
    let (language, trailing) = info.split_once(char::is_whitespace).unwrap_or((info, ""));
    let mut prefix = language.split(',');
    let language = prefix.next().unwrap_or_default();
    let mut values = prefix.collect::<Vec<_>>();

    if language != "clash" && !values.contains(&"clash") {
        return Ok(None);
    }
    if language != "haskell" && language!="hs" && language != "clash" {
        bail!("expected `haskell`, found `{language}`");
    }
    values.retain(|value| *value != "clash");

    let attr = parse_attributes(trailing)?;
    Ok(Some(attr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_clash_blocks() {
        let content = r#"
```haskell
ignored
```

```haskell,clash
double x = x + x

>>> double 1
2
```

~~~haskell,clash topEntity=adder
adder x y = x + y
~~~
"#;
        let blocks: Vec<CodeBlock> = blocks(content, "chapter.md")
            .unwrap()
            .into_iter()
            .map(|block| match block.kind {
                BlockKind::Code(code_block) => code_block,
                BlockKind::Surfer(_surfer_block) => panic!("Not a code block!"),
            })
            .collect();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].attrs.top_entity, None);
        assert_eq!(blocks[1].attrs.top_entity.as_deref(), Some("adder"));
    }
}
