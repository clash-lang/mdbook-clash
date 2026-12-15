//use crate::builder_gen::*;
use crate::attributes::{RawAttributes, simple_list};
use crate::source;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

/// Standard 'block' of *something*, this may be a code block, or a custom HTML tag
#[derive(Clone, Debug)]
pub(crate) struct Block {
    // block metadata
    pub line: usize,
    pub start: usize,
    pub end: usize,

    // code
    pub code: String,
    pub code_block: Option<String>, // code to be displayed

    // structure
    pub parent: Option<usize>, // index of the parent block, if any
    //pub index: usize,

    // what to do with this block
    pub generated: bool, // whether to tread this block as generated code
    pub actions: Vec<Action>, // actions to be performed
    pub listing: Option<(String,String)>, // (anchor,title) listing to generate
    pub in_listings: Vec<(String,String)>, // listing (anchor,title) the block is a part of

    pub attr: Attributes, // attributes shared for all blocks
}

impl Block {
    pub fn new(code: String, code_block: Option<String>, line: usize, start: usize, end: usize, _index: usize, attr: Attributes, actions: Vec<Action>) -> Self {
        // log::warn!("new block with code:\n{code}");
        let generated = code_block.is_none();
        //let x = 
        Self {
            code,
            code_block,
            line,
            start,
            end,
            //index,
            parent: None,
            attr,
            generated,
            actions: actions,
            listing: None,
            in_listings: vec![],
        }
        //;
        // log::info!("new block: {x:?}");
        //x

    }
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    //Build, // compile but do not run anything
    Run(String), // run a function (probably main)
    Eval(usize,Vec<source::DocTest>), // evaluate an expression at a line number and match against the result
    Verilog(String), // compile to verilog
    Netlist(NetlistAttributes), // render a netlist
    Surfer(SurferAttributes), // render a waveform in vcd
}


/// The 'standard' code block attributes, the user specifies these in the markdown file, which is
/// why most attributes are optional
#[derive(Clone, Debug, Default)]
pub(crate) struct Attributes {
    /// Which code group this code segment belongs too, this allows the document writer to write
    /// several code segment which get linked together with a 'View full code' listing
    pub group: Option<String>,
    pub id: Option<String>,
    pub parent: Option<String>,
    /// Wether or not to show this code segment, useful for hiding boilerplate the user already
    /// knows.
    pub hidden: Option<bool>,
    /// Whether or not to generate a listing for this code segment and its parents.
    /// If this is not specified, it depends om some heuristics (prune invisible leaves, then create
    /// listings for the remaining leaves).
    pub listing: Option<bool>,
    /// Title for the listing, if generated. If missing, is populated from the id/group. Must be unique.
    pub listing_title: Option<String>,
}

pub(crate) fn block_attr(attr: &mut RawAttributes) -> Result<Attributes> {
    let listing_title = attr.extract("title")?;
    Ok(Attributes {
        group: attr.extract("group")?,
        id: attr.extract("id")?,
        parent: attr.extract("parent")?,
        hidden: attr.extract("hidden")?,
        listing: attr.extract("listing")?.or(if listing_title.is_some() {Some(true)} else {None}), // setting the title implies you want a listing, but it can still be turned off
        listing_title: listing_title,
    })
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CodeAttributes {
    /// Entity to synthesize
    pub top_entity: Option<String>,
    /// main function to run
    pub main: Option<String>,
}

pub(crate) fn code_attr(attr: &mut RawAttributes) -> Result<CodeAttributes> {
    Ok(CodeAttributes {
        top_entity: attr.extract("topentity")?,
        main: attr.extract("main")?,
    })
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SurferAttributes {
    pub main: Option<String>,
    pub vcd: Option<PathBuf>,
    pub signals: Vec<String>,
    pub time_start: u32,
    pub time_end: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub surfer_batch: Vec<String>,
    pub override_default_style: bool,
}

pub(crate) fn surfer_attr(attr: &mut RawAttributes) -> Result<SurferAttributes> {
    let signals: Vec<String> = simple_list(&attr.extract::<String>("signals")?.ok_or_else(||anyhow!("Waveform requires a signal list"))?);
    if signals.is_empty() {
        bail!("Signal list must not be empty")
    }
    let default_height = 30+35*signals.len() as u32;
    Ok(SurferAttributes {
        main: attr.extract("main")?,
        vcd: attr.extract("vcd")?,
        signals: signals,
        time_start: attr.extract("time_start")?.unwrap_or(0),
        time_end: attr.extract("time_end")?,
        width: attr.extract("width")?.unwrap_or(1000),
        height: attr.extract("height")?.unwrap_or(default_height), // lousy estimate when subsignals are involved :(
        surfer_batch: attr.extract("batch")?.unwrap_or_else(|| vec![]),
        override_default_style: attr.extract("override_style")?.unwrap_or(false),
    })
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TraceAttributes {
    pub cycle_start: u32,
    pub cycle_end: u32,
}

pub(crate) fn trace_attr(attr: &mut RawAttributes) -> Result<TraceAttributes> {
    Ok(TraceAttributes {
        cycle_start: attr.extract("cycle_start")?.unwrap_or(0),
        cycle_end: attr.extract("cycle_end")?.ok_or_else(|| anyhow!("trace requires cycle_end"))?,
    })
}


#[derive(Clone, Debug)]
pub(crate) struct NetlistAttributes {
    /// entity to synthesize
    pub top_entity: String,
    /// yosys commands to run
    pub yosys: Vec<String>,
}

pub(crate) fn netlist_attr(attr: &mut RawAttributes) -> Result<NetlistAttributes> {
    Ok(NetlistAttributes {
        top_entity: attr.extract("topentity")?.ok_or_else(||anyhow!("netlist requires topentity"))?,
        yosys: attr.extract("yosys")?.unwrap_or(vec![]),
    })
}


pub(crate) fn set_hidden(blocks: &mut Vec<Block>) {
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

pub(crate) fn set_parents(blocks: &mut Vec<Block>) -> Result<()> {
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

pub(crate) fn check_cycles(blocks: &Vec<Block>) -> Result<()> {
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

pub(crate) fn set_listings(blocks: &mut Vec<Block>) -> Result<()> {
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
            let code = assemble_code(i,&blocks);
            listings.push((anchor.clone(),title.clone(),code));
        }
    }
    listings
}

pub(crate) fn assemble_code(i: usize, blocks: &[Block]) -> String {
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
