include!("runtime.rs");

#[allow(dead_code)]
#[path = "../src/content.rs"]
mod content;
#[allow(dead_code)]
#[path = "../src/diff.rs"]
mod diff;
#[allow(dead_code)]
#[path = "../src/find.rs"]
mod find;
#[allow(dead_code)]
#[path = "../src/check/measure.rs"]
mod measure;
#[allow(dead_code)]
#[path = "../src/model.rs"]
mod model;
#[allow(dead_code)]
#[path = "../src/plot.rs"]
mod plot;
#[allow(dead_code)]
#[path = "../src/prose.rs"]
mod prose;
#[allow(dead_code)]
#[path = "../src/targets.rs"]
mod targets;
#[allow(dead_code)]
#[path = "../src/values.rs"]
mod values;
#[allow(dead_code)]
#[path = "../src/world.rs"]
mod world;

mod book;
#[allow(dead_code)]
mod tui;
use book::tools;
use tui::App as Browser;

// The terminal host owns storage. There is no ambient user config to load.
mod folders {
    pub fn config_dir() -> Option<std::path::PathBuf> {
        None
    }
}
mod compile {
    // The scene list is imported without generation history.
    pub type Change = std::convert::Infallible;
}
