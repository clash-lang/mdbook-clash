use crate::builder_gen::*;
use anyhow::{bail, Result};
use paste::paste;
use serde::Serialize;

#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub kind: BlockKind,
    pub index: usize,
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

pub(crate) trait HasGroup {
    fn get_group(&self) -> Option<&str>;
}

#[derive(Clone, Debug)]
pub(crate) enum BlockKind {
    Code(CodeBlock),
    Surfer(SurferBlock),
}

impl HasGroup for BlockKind {
    fn get_group(&self) -> Option<&str> {
        match self {
            BlockKind::Code(code_block) => code_block.get_group(),
            BlockKind::Surfer(surfer_block) => surfer_block.get_group(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CodeBlock {
    pub attrs: Attributes,
    pub code: String,
}

impl HasGroup for CodeBlock {
    fn get_group(&self) -> Option<&str> {
        self.attrs.group.as_deref()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Attributes {
    pub group: Option<String>,
    pub top_entity: Option<String>,
    pub yosys: Vec<String>,
    pub netlistsvg: bool,
    pub hidden: bool,
}

impl HasGroup for SurferBlock {
    fn get_group(&self) -> Option<&str> {
        Some(self.group.as_str())
    }
}

impl HasGroup for Block {
    fn get_group(&self) -> Option<&str> {
        self.kind.get_group()
    }
}

auto_builder!(
    SurferBlock <- SurferBlockBuilder (SurferBlockProperty) =
        group (String) required("Do not know from what code block to monitor signals"),
        cycle_start (u32) required("Do not know which cycle to start simulation from"),
        cycle_end (u32) required("Do not know which cycle to end simulation at"),
        width (u32) required("Do not know image width"),
        height (u32) required("Do not know image height"),
        signals (Vec<String>) warn("No signals specified to monitor, an empty image will be generated"),
        surfer_batch (Vec<String>),
        override_default_style (Option<bool>)
);

impl SurferBlockBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

#[derive(Debug)]
pub(crate) enum SurferBlockParser {
    None,
    Builder(SurferBlockBuilder),
    Final(SurferBlock),
}

impl SurferBlockParser {
    pub(crate) fn map_builder<F>(self, mapper: F) -> anyhow::Result<Self>
    where
        F: FnOnce(SurferBlockBuilder) -> anyhow::Result<SurferBlockBuilder>,
    {
        match self {
            SurferBlockParser::None => Ok(self),
            SurferBlockParser::Builder(surfer_block_builder) => {
                Ok(Self::Builder(mapper(surfer_block_builder)?))
            }
            SurferBlockParser::Final(_) => Ok(self),
        }
    }
}
