//! breve's file search: an index of file and folder names made for one job, giving the launcher the
//! few likeliest files at each keystroke. `docs/internals/file-search.md` says why it is made so.

mod base;
mod builder;
mod cover;
mod crawl;
pub mod fold;
mod grams;
mod index;
mod layout;
mod library;
mod os;
mod query;
mod rank;
mod refresh;
mod scope;
mod score;
mod search;
pub mod tree;

pub use crawl::Pace;
pub use index::{EntryId, Index};
pub use layout::{Bytes, File};
pub use library::Library;
pub use os::{SEPARATOR, built_in_drives, drives};
pub use query::Query;
pub use scope::Scope;
