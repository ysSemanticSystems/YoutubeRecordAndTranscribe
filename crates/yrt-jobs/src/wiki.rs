use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiDocument {
    pub title: String,
    pub path: String,
    pub content: String,
    pub patch_tag: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WikiImportSummary {
    pub name: String,
    pub document_count: u32,
    pub chunk_count: u32,
    pub documents: Vec<WikiDocument>,
}

pub fn import_wiki_directory(path: &Path) -> anyhow::Result<WikiImportSummary> {
    if !path.exists() {
        anyhow::bail!("wiki import path does not exist: {}", path.display());
    }
    let mut documents = Vec::new();
    walk_markdown(path, path, &mut documents)?;
    let chunk_count = documents
        .iter()
        .map(|d| chunk_count_estimate(&d.content))
        .sum();
    Ok(WikiImportSummary {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "wiki".into()),
        document_count: documents.len() as u32,
        chunk_count,
        documents,
    })
}

fn walk_markdown(root: &Path, dir: &Path, out: &mut Vec<WikiDocument>) -> anyhow::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_markdown(root, &path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            let content = std::fs::read_to_string(&path)?;
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            let title = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| rel.clone());
            let patch_tag = detect_patch_tag(&rel, &content);
            out.push(WikiDocument {
                title,
                path: rel,
                content,
                patch_tag,
            });
        }
    }
    Ok(())
}

fn detect_patch_tag(path: &str, content: &str) -> Option<String> {
    for line in content.lines().take(20) {
        if let Some(tag) = line.strip_prefix("patch:") {
            return Some(tag.trim().to_string());
        }
    }
    path.split('/')
        .find(|part| part.starts_with("patch-"))
        .map(|s| s.to_string())
}

fn chunk_count_estimate(text: &str) -> u32 {
    if text.is_empty() {
        0
    } else {
        ((text.len() as f32) / 900.0).ceil() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn imports_markdown_tree() {
        let dir = tempdir().unwrap();
        let patch_dir = dir.path().join("patch-32.2");
        std::fs::create_dir_all(&patch_dir).unwrap();
        std::fs::write(
            patch_dir.join("Alleycat.md"),
            "# Alleycat\n\nA tier 1 minion.\n",
        )
        .unwrap();
        let summary = import_wiki_directory(dir.path()).unwrap();
        assert_eq!(summary.document_count, 1);
        assert_eq!(summary.documents[0].title, "Alleycat");
        assert_eq!(summary.documents[0].patch_tag.as_deref(), Some("patch-32.2"));
    }
}
