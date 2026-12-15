use crate::blocks::{
    Block, Attributes, Action,
    block_attr, code_attr, surfer_attr, trace_attr, netlist_attr,
};
use crate::attributes::{RawAttributes, parse_attributes};
use crate::source;

use anyhow::{anyhow, bail, Result};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use std::collections::HashMap;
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
        // log::error!("{event:?}");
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
                    //log::error!("ending html block {start} {html}");
                    if html.starts_with("<?") && html.ends_with("?>") { // <? tag options ?>
                        let line = content[..start.min(content.len())]
                            .bytes()
                            .filter(|byte| *byte == b'\n')
                            .count()
                            + 1;
                        let html = html[2..html.len() - 2].trim();
                        let (tag, options) = html.split_once(char::is_whitespace).unwrap_or((html, ""));
                        // log::error!("found tag: {tag} {options}");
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
                    //log::info!("{html}");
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
                /*
                if block_a.trace
                    trace_a = trace_attr(attr)
                    trace = Some(trace_a)
                    block_a.get("main").assert_none("cannot set main function when using trace")
                    block_a.main, "trace_main")
                    attr.set("vcd", "waveform.vcd")
                    attr.set("signals", trace_a.signals.join(";"))
                    block_a.surfer = block_a.surfer.or(Some("true"))
                */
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

                //simulation
                /*
                sim_block = if let Some(trace_a) = trace {
                    Block::new()
                } else {
                    &mut blocks[i]
                };
                if block_a.main
                if surfer {

                }
                */

                //log::info!("code block: {:?} {:?}",blocks[blocks.len()-1],attr);
            }
            _ => {}
        }
    }

    set_hidden(&mut blocks);
    set_parents(&mut blocks).within(source)?;
    check_cycles(&blocks).within(source)?;
    set_listings(&mut blocks).within(source)?;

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

fn set_hidden(blocks: &mut Vec<Block>) {
    for b in blocks {
        if let Some(hidden) = b.attr.hidden {
            if hidden {
                b.code_block = None;
            } else if b.code_block.is_none() {
                b.code_block = Some(b.code.clone());
            }
        }
    }
}

fn set_parents(blocks: &mut Vec<Block>) -> Result<()> {
    let mut groups: HashMap<String,usize> = HashMap::new(); // latest within group
    let mut ids: HashMap<String,usize> = HashMap::new(); // block with that id

    // find the parent of each block
    for i in 0..blocks.len() {
        let mut parents: Vec<usize> = blocks[i].parent.iter().map(|p|*p).collect();

        // find previous block in group
        if let Some(g) = &blocks[i].attr.group {
            if let Some(j) = groups.get(g) {
                parents.push(*j)
            }
            // register as last block of group
            groups.insert(g.to_string(),i);
        }

        // find explicit parent
        if let Some(p) = &blocks[i].attr.parent {
            if p.starts_with("#") { // id
                let p = &p[1..];
                match ids.get(p) {
                    Some(j) => parents.push(*j),
                    None => {
                        bail!("Could not find block with id {p} as parent for block {i}")
                    }
                }
            } else {
                match groups.get(p) {
                    Some(j) => parents.push(*j),
                    None => {
                        bail!("Could not find group {p} as parent for block {i}")
                    }
                }
            }
        }
        // set the parent
        if parents.len()>1 {
            bail!("Multiple parents set for block {i} with group {:?} and parent {:?}",blocks[i].attr.group,blocks[i].attr.parent)
        }
        if parents.len()==1 {
            blocks[i].parent=Some(parents[0])
        }

        // register ids
        if let Some(id) = &blocks[i].attr.id {
            match ids.get(id) {
                None => {ids.insert(id.to_string(),i);}
                _ => {
                    bail!("Block id {id} used multiple times")
                }
            }
        }
    }
    Ok(())
}

fn check_cycles(blocks: &Vec<Block>) -> Result<()> {
    let mut pass = vec![usize::MAX; blocks.len()];
    for i in 0..blocks.len() {
        let mut c = i;
        loop {
            if pass[c] == i { // already visited this pass -> loop
                bail!("Found cyclical dependency for block {i}");
            }
            if pass[c] != usize::MAX { // already visited in another pass -> ok
                break;
            }
            pass[c] = i; // visit for the first time
            let Some(p) = blocks[c].parent else {break}; // move to parent
            c = p;
        }
    }
    Ok(())
}

fn set_listings(blocks: &mut Vec<Block>) -> Result<()> {
    // First, we need to figure out which blocks get listings by default.
    // We take the last blocks that are human-written, i.e. we look at all automatically
    // genererated leaves, prune those, and then look at the remaining leaves.
    // Do not create listings for blocks without parents.

    let mut dep = vec![0; blocks.len()]; // number of blocks dependent on this block
    for b in &*blocks {
        if let Some(p) = b.parent {
            dep[p] += 1;
        }
    }

    let mut leaves = vec![];
    let mut good_leaves = vec![];
    for i in 0..blocks.len() {
        if dep[i]==0 {
            leaves.push(i);
        }
    }
    while let Some(i) = leaves.pop() {
        if blocks[i].generated {
            if let Some(p) = blocks[i].parent {
                dep[p] -= 1;
                if dep[p]==0 {
                    leaves.push(p);
                }
            }
        } else if blocks[i].parent.is_some() { // skip blocks if they are not part of a bigger script
            good_leaves.push(i);
        }
    }

    let mut listings = vec![];
    for i in 0..blocks.len() {
        if blocks[i].attr.listing.unwrap_or(good_leaves.contains(&i)) {
            // log::info!("i{} {:?} {:?} {:?}",i,blocks[i].attr.listing_title,blocks[i].attr.group,blocks[i]);
            let title = (if let Some(title) = &blocks[i].attr.listing_title {
                title
            } else {
                if let Some(id) = &blocks[i].attr.id {
                    id
                } else if let Some(g) = &blocks[i].attr.group {
                    g
                } else {
                    bail!("Could not find a name for the listing of block {i}");
                }
            }).clone();
            let anchor = format!("mdbook-clash-listing-{}", listings.len());
            blocks[i].listing = Some((anchor.clone(),title.clone()));
            
            // check uniqueness
            if listings.contains(&title) {
                bail!("Two listings use the same name: {title}")
            }
            listings.push(title.clone());

            // register with ancestors
            let mut c = i;
            loop {
                blocks[c].in_listings.push((anchor.clone(),title.clone()));
                let Some(p) = blocks[c].parent else {break};
                c = p;
            }
        }
    }
    Ok(())
}

pub(crate) fn make_listings(blocks: &[Block]) -> Vec<(String,String,String)> { // anchor, title, code
    let mut listings = vec![];
    for i in 0..blocks.len() {
        if let Some((anchor,title)) = &blocks[i].listing {
            let code = make_code(i,&blocks);
            listings.push((anchor.clone(),title.clone(),code));
        }
    }
    listings
}

pub(crate) fn make_code(i: usize, blocks: &[Block]) -> String {
    let mut code = vec![];
    
    fn _mk_code<'a>(j: usize, code: &mut Vec<&'a str>, blocks: &'a [Block]) {
        if let Some(p) = blocks[j].parent {
            _mk_code(p, code, blocks);
        }
        if !blocks[j].code.trim().is_empty() {
            code.push(&blocks[j].code.trim());
        }
    }

    _mk_code(i, &mut code, &blocks);
    code.join("\n\n")
}

// pub(crate) fn units(blocks: &[Block]) -> Vec<Vec<&Block>> {
//     let mut units = Vec::<Vec<&Block>>::new();
//     let mut groups = HashMap::<&str, usize>::new();
//     for block in blocks {
//         if let Some(group) = block.get_group() {
//             let index = *groups.entry(group).or_insert_with(|| {
//                 units.push(Vec::new());
//                 units.len() - 1
//             });
//             units[index].push(block);
//         } else {
//             units.push(vec![block]);
//         }
//     }
//     units
// }

// fn surfer_block(
//     item: &str,
//     surfer_integration: SurferBlockParser,
// ) -> anyhow::Result<SurferBlockParser> {
//     surfer_integration.map_builder(|builder| {
//         let (property, value) = match item.split_once("=").map(|(a, b)| (a.trim(), b.trim())) {
//             Some((key, value)) => (SurferBlockProperty::try_from(key)?, value),
//             None => bail!("Non-property being set in <surfer> block"),
//         };

//         macro_rules! parse_u32 {
//             ($prop:literal, $value:expr) => {
//                 match $value.parse() {
//                     Ok(n) => n,
//                     Err(err) => {
//                         bail!(concat!($prop, " property is not a u32: {}"), err);
//                     }
//                 }
//             };
//         }

//         macro_rules! parse_bool {
//             ($prop:literal, $value:expr) => {
//                 match $value {
//                     "true" => Some(true),
//                     "false" => Some(false),
//                     _ => {
//                         bail!(concat!($prop, " property is not a true/false"));
//                     }
//                 }
//             };
//         }

//         Ok(match property {
//             SurferBlockProperty::Group => builder.with_group(value.to_string()),
//             SurferBlockProperty::CycleStart => {
//                 builder.with_cycle_start(parse_u32!("cycle_start", value))
//             }
//             SurferBlockProperty::CycleEnd => builder.with_cycle_end(parse_u32!("cycle_end", value)),
//             SurferBlockProperty::Width => builder.with_width(parse_u32!("width", value)),
//             SurferBlockProperty::Height => builder.with_height(parse_u32!("height", value)),
//             SurferBlockProperty::Signals => {
//                 builder.with_signals(value.split(",").map(|s| s.trim().to_string()).collect())
//             }
//             SurferBlockProperty::SurferBatch => {
//                 builder.with_surfer_batch(value.split(",").map(|s| s.trim().to_string()).collect())
//             }
//             SurferBlockProperty::OverrideDefaultStyle => {
//                 builder.with_override_default_style(parse_bool!("override_default_style", value))
//             }
//         })
//     })
//}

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

    // let mut attrs = Attributes::default();
    // for value in values
    //     .into_iter()
    //     .map(str::to_string)
    //     .chain(shell_words::split(trailing).context("invalid quoted attribute")?)
    // {
    //     if value == "netlistsvg" {
    //         if attrs.netlistsvg {
    //             bail!("netlistsvg was specified more than once");
    //         }
    //         attrs.netlistsvg = true;
    //     } else if value == "hidden" {
    //         if attrs.hidden {
    //             bail!("hidden was specified more than once");
    //         }
    //         attrs.hidden = true;
    //     } else if let Some(group) = value.strip_prefix("group=") {
    //         if group.is_empty() {
    //             bail!("group requires an identifier");
    //         }
    //         if attrs.group.replace(group.to_string()).is_some() {
    //             bail!("group was specified more than once");
    //         }
    //     } else if let Some(binding) = value.strip_prefix("topEntity=") {
    //         if binding.is_empty() {
    //             bail!("topEntity requires a binding name");
    //         }
    //         if attrs.top_entity.replace(binding.to_string()).is_some() {
    //             bail!("topEntity was specified more than once");
    //         }
    //     } else if let Some(commands) = value.strip_prefix("yosys=") {
    //         if !attrs.yosys.is_empty() {
    //             bail!("yosys was specified more than once");
    //         }
    //         attrs.yosys = commands
    //             .split(';')
    //             .map(str::trim)
    //             .filter(|command| !command.is_empty())
    //             .map(str::to_string)
    //             .collect();
    //         if attrs.yosys.is_empty() {
    //             bail!("yosys requires at least one command");
    //         }
    //     } else {
    //         bail!("unknown attribute `{value}`");
    //     }
    // }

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
