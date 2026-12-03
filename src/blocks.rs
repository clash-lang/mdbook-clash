use crate::builder_gen::*;
use anyhow::{bail, Result};
use paste::paste;
use serde::Serialize;

/// Standard 'block' of *something*, this may be a code block, or a custom HTML tag
#[derive(Clone, Debug)]
pub(crate) struct Block {
    /// What kind of block it is
    pub kind: BlockKind,
    /// The index of the block within a single markdown file, essentially just a nth block in the
    /// file
    pub index: usize,
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

impl HasGroup for Block {
    fn get_group(&self) -> Option<&str> {
        self.kind.get_group()
    }
}

/// A basic trait to propagate nested `group` properties
pub(crate) trait HasGroup {
    /// Retrieve the group of this `Block`
    fn get_group(&self) -> Option<&str>;
}

/// A tag to identify specific kind of blocks
#[derive(Clone, Debug)]
pub(crate) enum BlockKind {
    Code(CodeBlock),
    Surfer(SurferBlock),
    Trace(TraceBlock),
}

impl HasGroup for BlockKind {
    fn get_group(&self) -> Option<&str> {
        match self {
            BlockKind::Code(code_block) => code_block.get_group(),
            BlockKind::Surfer(surfer_block) => surfer_block.get_group(),
        }
    }
}

/// A 'standard' code block, with attributes attached as well as the code itself
///
/// This kind of block is started and ended by using tripple backtick (```)
///
/// Attributes are specified at the closing tripple backticks, not the opening ones!
#[derive(Clone, Debug)]
pub(crate) struct CodeBlock {
    /// The code block attributes, these are listed at the closing tripple backticks, not the
    /// opening!
    pub attrs: Attributes,
    /// The code within the tripple backticks
    pub code: String,
}

impl HasGroup for CodeBlock {
    fn get_group(&self) -> Option<&str> {
        self.attrs.group.as_deref()
    }
}

/// The 'standard' code block attributes, the user specifies these in the markdown file, which is
/// why most attributes are optional
#[derive(Clone, Debug, Default)]
pub(crate) struct Attributes {
    /// Which code group this code segment belongs too, this allows the document writer to write
    /// several code segment which get linked together with a 'View full code' listing
    pub group: Option<String>,
    /// Specify the Clash top entity
    pub top_entity: Option<String>,
    /// A list of arguments passed to yosys
    pub yosys: Vec<String>,
    /// Wether or not to generate a netlist image using netlistsvg
    pub netlistsvg: bool,
    /// Wether or not to show this code segment, useful for hiding boilerplate the user already
    /// knows
    pub hidden: bool,
}

// Creates the Surfer custom HTML tag (and the builder pattern to create a parser for it easily)
// NOTE: this is NOT a doc comment, as the `auto_builder!` macro does not create comments as of now
auto_builder!(
    SurferBlock <- SurferBlockBuilder (SurferBlockProperty) =
        group (String) required("Do not know from what code block to monitor signals"),
        vcd (String) required("Do not know VCD source"),
        time_start (u32),
        time_end (u32) required("Do not know which time to end viewport at"),
        width (u32) required("Do not know image width"),
        height (u32) required("Do not know image height"),
        signals (Vec<String>) warn("No signals specified to monitor, an empty image will be generated"),
        surfer_batch (Vec<String>),
        override_default_style (Option<bool>)
);

// A variant of SurferBlock that explicitly traces signals.
auto_builder!(
    TraceBlock <- TraceBlockBuilder (TraceBlockProperty) =
        group (String) required("Do not know from what code block to monitor signals"),
        cycle_start (u32) required("Do not know which cycle to start simulation from"),
        cycle_end (u32) required("Do not know which cycle to end simulation at"),
        width (u32) required("Do not know image width"),
        height (u32) required("Do not know image height"),
        signals (Vec<String>) warn("No signals specified to monitor, an empty image will be generated"),
        surfer_batch (Vec<String>),
        override_default_style (Option<bool>)
);

impl HasGroup for SurferBlock {
    fn get_group(&self) -> Option<&str> {
        Some(self.group.as_str())
    }
}
impl HasGroup for TraceBlock {
    fn get_group(&self) -> Option<&str> {
        Some(self.group.as_str())
    }
}

impl SurferBlockBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }
}
impl TraceBlockBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }
}


