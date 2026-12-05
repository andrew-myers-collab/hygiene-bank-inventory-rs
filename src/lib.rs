//! Hygiene bank inventory: stock by item and size, visit limits, and a low-stock report.
//! A Rust port of the Python project hygiene-bank-inventory.

pub mod catalog;
pub mod cli;
pub mod date;
pub mod demo;
pub mod error;
pub mod inventory;
pub mod json;
pub mod report;
pub mod store;
