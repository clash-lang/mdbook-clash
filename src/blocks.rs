//use crate::builder_gen::*;
use crate::attributes::RawAttributes;
use anyhow::{anyhow, Result};
use serde::Serialize;

/// Standard 'block' of *something*, this may be a code block, or a custom HTML tag
#[derive(Clone, Debug)]
pub(crate) struct Block {
    // block metadata
    pub line: usize,
    pub start: usize,
    pub end: usize,

    // code
    pub code: String,

    // structure
    pub parent: Option<usize>, // index of the parent block, if any
    pub index: usize,

    // what to do with this block
    pub generated: bool, // whether to tread this block as generated code
    pub hidden: bool, // whether or not to hide this block (typically the same as generated)
    pub actions: Vec<Action>, // actions to be performed
    pub listing: Option<(String,String)>, // (anchor,title) listing to generate
    pub in_listings: Vec<(String,String)>, // listing (anchor,title) the block is a part of

    pub attr: Attributes, // attributes shared for all blocks
}

impl Block {
    pub fn new(code: String, line: usize, start: usize, end: usize, index: usize, attr: Attributes, generated: bool, actions: Vec<Action>) -> Self {
        Self {
            code,
            line,
            start,
            end,
            index,
            parent: None,
            attr,
            generated: generated,
            hidden: generated,
            actions: actions,
            listing: None,
            in_listings: vec![],
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Compile, // compile but do not run anything
    Run(String), // run a function (probably main)
    Eval(String,String), // evaluate an expression and match against the result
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
        /// Specify the Clash top entity
        // pub top_entity: Option<String>,
        // /// A list of arguments passed to yosys
        // pub yosys: Vec<String>,
        // /// Wether or not to generate a netlist image using netlistsvg
        // pub netlistsvg: bool,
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
    pub signals: Vec<String>,
    pub time_start: u32,
    pub time_end: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub surfer_batch: Vec<String>,
    pub override_default_style: bool,
}

pub(crate) fn surfer_attr(attr: &mut RawAttributes) -> Result<SurferAttributes> {
    let signals: Vec<String> = attr.extract("signals")?.ok_or_else(||anyhow!("Waveform requires a signal list"))?;
    let default_height = 30+35*signals.len() as u32;
    Ok(SurferAttributes {
        signals: signals,
        time_start: attr.extract("time_start")?.unwrap_or(0),
        time_end: attr.extract("time_end")?,
        width: attr.extract("width")?.unwrap_or(1000),
        height: attr.extract("height")?.unwrap_or(default_height), // lousy estimate when subsignals are involved
        surfer_batch: attr.extract("batch")?.unwrap_or_else(|| vec![]),
        override_default_style: attr.extract("override_style")?.unwrap_or(false),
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

