//! Launcher, fuzzy search, frecency, and math evaluator for `akita-shell`.

pub mod calc;
pub mod fuzzy;
pub mod index;

pub use calc::{CalcError, evaluate, format_result, try_eval_query};
pub use fuzzy::{fold_char, fold_str, frecency_weight, fuzzy_score};
pub use index::{
    SearchEntry, SearchError, SearchIndex, parse_appmanifest, parse_vdf_library_paths,
};
