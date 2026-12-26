//! Writes an empty project, with no tracks, to the path given.
//!
//! The desktop drop check opens it so FONIQ auto-saves what the drops add.

use std::error::Error;
use std::path::PathBuf;

use foniq_project::Project;
use foniq_project_file::project_format_v1::save_project_v1;

fn main() -> Result<(), Box<dyn Error>> {
    let path = PathBuf::from(std::env::args().nth(1).ok_or("give the project's path")?);
    let project = Project {
        name: "Desktop drop".to_string(),
        ..Project::default()
    };
    save_project_v1(&path, None, project)?;
    Ok(())
}
