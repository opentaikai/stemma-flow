//! Printable reports generated from tree data.

pub mod administrative;
pub mod ahnentafel_list;
pub mod audit;
pub mod book;
pub mod calendar;
mod chart_text;
pub mod cleanup;
pub mod descendant_list;
pub mod family_group;
pub mod fan_chart;
pub mod group_roster;
pub mod hourglass;
pub mod html;
pub mod individual_list;
pub mod individual_summary;
pub mod kinship;
pub mod list_entry;
mod naming;
pub mod output;
pub mod pdf;
pub mod pedigree;
pub mod photo_tree;
pub mod print;
pub mod relationship;
pub mod research_log;
pub mod scrapbook;
pub mod svg;
pub mod timeline;
pub mod wall_chart;
pub mod website;

// Callers migrate in the next phase.
#[allow(unused_imports)]
pub(crate) use naming::{StemStyle, file_name, sanitize_stem};
