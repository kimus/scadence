use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub directory: bool,
    pub expanded: bool,
}

#[derive(Default)]
pub struct Project {
    root: Option<PathBuf>,
    expanded: BTreeSet<PathBuf>,
    pub entries: Vec<Entry>,
}

impl Project {
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn open(&mut self, root: &Path) -> io::Result<()> {
        self.replace(std::path::absolute(root)?, BTreeSet::new())
    }

    pub fn reveal(&mut self, file: &Path) -> io::Result<()> {
        let parent = file
            .parent()
            .ok_or_else(|| io::Error::other("File has no parent folder"))?;
        let Some(root) = self.root().filter(|root| parent.starts_with(root)) else {
            return self.open(parent);
        };
        let mut expanded = self.expanded.clone();
        expanded.extend(
            parent
                .ancestors()
                .take_while(|p| *p != root)
                .map(Path::to_owned),
        );
        self.replace(root.to_owned(), expanded)
    }

    pub fn toggle(&mut self, directory: &Path) -> io::Result<()> {
        let Some(root) = self.root().map(Path::to_owned) else {
            return Ok(());
        };
        let mut expanded = self.expanded.clone();
        if !expanded.remove(directory) {
            expanded.insert(directory.to_owned());
        }
        self.replace(root, expanded)
    }

    fn replace(&mut self, root: PathBuf, expanded: BTreeSet<PathBuf>) -> io::Result<()> {
        let mut entries = Vec::new();
        read_entries(&root, &expanded, 0, &mut entries)?;
        *self = Self {
            root: Some(root),
            expanded,
            entries,
        };
        Ok(())
    }
}

fn read_entries(
    root: &Path,
    expanded: &BTreeSet<PathBuf>,
    depth: usize,
    output: &mut Vec<Entry>,
) -> io::Result<()> {
    let mut children = Vec::new();
    for child in fs::read_dir(root)? {
        let child = child?;
        if child.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        // Do not follow symlinked directories into other trees.
        children.push((
            !child.file_type()?.is_dir(),
            child.file_name(),
            child.path(),
        ));
    }
    children.sort_unstable();
    for (file, _, path) in children {
        let is_expanded = !file && expanded.contains(&path);
        if is_expanded {
            output.push(Entry {
                path: path.clone(),
                depth,
                directory: true,
                expanded: true,
            });
            read_entries(&path, expanded, depth + 1, output)?;
        } else {
            output.push(Entry {
                path,
                depth,
                directory: !file,
                expanded: false,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveals_nested_files_without_expanding_other_folders() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("lib"))?;
        fs::create_dir(root.join("other"))?;
        let file = root.join("lib/model.scad");
        fs::write(&file, "cube(5);")?;
        fs::write(root.join(".hidden"), "")?;
        let mut project = Project::default();
        project.open(root)?;
        assert_eq!(project.entries.len(), 2);
        project.reveal(&file)?;
        assert_eq!(project.entries.len(), 3);
        assert!(project.entries[0].expanded);
        assert_eq!(project.entries[1].path, file);
        project.toggle(&root.join("lib"))?;
        assert_eq!(project.entries.len(), 2);
        Ok(())
    }
}
