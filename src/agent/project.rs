//! Project detection and context loading
//!
//! Automatically detects project type and loads relevant context files.

#![allow(dead_code)] // Module not yet integrated into UI

use std::path::{Path, PathBuf};
use tokio::fs;

/// Detected project type
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectType {
    Rust,
    Node,
    Python,
    Go,
    Terraform,
    Kubernetes,
    Docker,
    /// Multiple project types detected
    Multi(Vec<ProjectType>),
    /// Unknown or generic project
    Generic,
}

/// Information about a detected project
#[derive(Debug, Clone)]
pub struct ProjectInfo {
    /// Root directory of the project
    pub root: PathBuf,
    /// Detected project type(s)
    pub project_type: ProjectType,
    /// Files that should be loaded for context
    pub context_files: Vec<PathBuf>,
    /// Project name (if determinable)
    pub name: Option<String>,
}

/// Project marker configuration
struct ProjectMarker {
    /// Files that indicate this project type
    marker_files: &'static [&'static str],
    /// Project type this marker indicates
    project_type: ProjectType,
    /// Files to auto-load for context
    context_files: &'static [&'static str],
}

/// All known project markers
const PROJECT_MARKERS: &[ProjectMarker] = &[
    ProjectMarker {
        marker_files: &["Cargo.toml"],
        project_type: ProjectType::Rust,
        context_files: &["Cargo.toml", "src/lib.rs", "src/main.rs", "README.md"],
    },
    ProjectMarker {
        marker_files: &["package.json"],
        project_type: ProjectType::Node,
        context_files: &["package.json", "tsconfig.json", "README.md"],
    },
    ProjectMarker {
        marker_files: &["pyproject.toml", "setup.py", "requirements.txt"],
        project_type: ProjectType::Python,
        context_files: &[
            "pyproject.toml",
            "setup.py",
            "requirements.txt",
            "README.md",
        ],
    },
    ProjectMarker {
        marker_files: &["go.mod"],
        project_type: ProjectType::Go,
        context_files: &["go.mod", "go.sum", "main.go", "README.md"],
    },
    ProjectMarker {
        marker_files: &["main.tf", "terraform.tf"],
        project_type: ProjectType::Terraform,
        context_files: &[
            "main.tf",
            "variables.tf",
            "outputs.tf",
            "terraform.tfvars",
            "README.md",
        ],
    },
    ProjectMarker {
        marker_files: &["kustomization.yaml", "kustomization.yml"],
        project_type: ProjectType::Kubernetes,
        context_files: &["kustomization.yaml", "kustomization.yml"],
    },
    ProjectMarker {
        marker_files: &["Dockerfile", "docker-compose.yml", "docker-compose.yaml"],
        project_type: ProjectType::Docker,
        context_files: &[
            "Dockerfile",
            "docker-compose.yml",
            "docker-compose.yaml",
            ".dockerignore",
        ],
    },
];

/// Project detector
pub struct ProjectDetector;

impl ProjectDetector {
    /// Detect project type in the given directory
    pub async fn detect(path: impl AsRef<Path>) -> ProjectInfo {
        let path = path.as_ref();

        // Find project root (walk up to find marker files)
        let root = Self::find_project_root(path)
            .await
            .unwrap_or_else(|| path.to_path_buf());

        // Detect all matching project types
        let mut detected_types = Vec::new();
        let mut context_files = Vec::new();

        for marker in PROJECT_MARKERS {
            if Self::has_marker_files(&root, marker.marker_files).await {
                detected_types.push(marker.project_type.clone());

                // Add context files that exist
                for file in marker.context_files {
                    let file_path = root.join(file);
                    if file_path.exists() {
                        context_files.push(file_path);
                    }
                }
            }
        }

        // Deduplicate context files
        context_files.sort();
        context_files.dedup();

        // Determine final project type
        let project_type = match detected_types.len() {
            0 => ProjectType::Generic,
            1 => detected_types.into_iter().next().unwrap(),
            _ => ProjectType::Multi(detected_types),
        };

        // Try to determine project name
        let name = Self::detect_project_name(&root, &project_type).await;

        ProjectInfo {
            root,
            project_type,
            context_files,
            name,
        }
    }

    /// Find the project root by walking up the directory tree
    async fn find_project_root(start: &Path) -> Option<PathBuf> {
        let mut current = start.to_path_buf();

        loop {
            // Check for any marker files in current directory
            for marker in PROJECT_MARKERS {
                if Self::has_marker_files(&current, marker.marker_files).await {
                    return Some(current);
                }
            }

            // Also check for .git as a project root indicator
            if current.join(".git").exists() {
                return Some(current);
            }

            // Move up one directory
            if !current.pop() {
                break;
            }
        }

        None
    }

    /// Check if any of the marker files exist in the directory
    async fn has_marker_files(dir: &Path, markers: &[&str]) -> bool {
        for marker in markers {
            if dir.join(marker).exists() {
                return true;
            }
        }
        false
    }

    /// Try to detect the project name from config files
    async fn detect_project_name(root: &Path, project_type: &ProjectType) -> Option<String> {
        match project_type {
            ProjectType::Rust => {
                // Parse Cargo.toml
                let cargo_toml = root.join("Cargo.toml");
                if let Ok(content) = fs::read_to_string(&cargo_toml).await {
                    // Simple parsing - look for name = "..."
                    for line in content.lines() {
                        if line.trim().starts_with("name") {
                            if let Some(name) = line.split('=').nth(1) {
                                let name = name.trim().trim_matches('"').trim_matches('\'');
                                return Some(name.to_string());
                            }
                        }
                    }
                }
            }
            ProjectType::Node => {
                // Parse package.json
                let package_json = root.join("package.json");
                if let Ok(content) = fs::read_to_string(&package_json).await {
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                        if let Some(name) = json.get("name").and_then(|n| n.as_str()) {
                            return Some(name.to_string());
                        }
                    }
                }
            }
            ProjectType::Python => {
                // Parse pyproject.toml
                let pyproject = root.join("pyproject.toml");
                if let Ok(content) = fs::read_to_string(&pyproject).await {
                    // Simple parsing
                    for line in content.lines() {
                        if line.trim().starts_with("name") {
                            if let Some(name) = line.split('=').nth(1) {
                                let name = name.trim().trim_matches('"').trim_matches('\'');
                                return Some(name.to_string());
                            }
                        }
                    }
                }
            }
            ProjectType::Go => {
                // Parse go.mod
                let go_mod = root.join("go.mod");
                if let Ok(content) = fs::read_to_string(&go_mod).await {
                    if let Some(line) = content.lines().next() {
                        if line.starts_with("module") {
                            let module = line.trim_start_matches("module").trim();
                            // Get the last part of the module path
                            if let Some(name) = module.rsplit('/').next() {
                                return Some(name.to_string());
                            }
                        }
                    }
                }
            }
            _ => {}
        }

        // Fall back to directory name
        root.file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
    }

    /// Get a summary of the detected project for display
    pub fn format_project_info(info: &ProjectInfo) -> String {
        let mut output = String::new();

        output.push_str(&format!("📁 Project Root: {}\n", info.root.display()));

        if let Some(name) = &info.name {
            output.push_str(&format!("📛 Name: {name}\n"));
        }

        output.push_str(&format!(
            "🔧 Type: {}\n",
            Self::format_project_type(&info.project_type)
        ));

        if !info.context_files.is_empty() {
            output.push_str("📄 Context Files:\n");
            for file in &info.context_files {
                if let Some(name) = file.file_name() {
                    output.push_str(&format!("   - {}\n", name.to_string_lossy()));
                }
            }
        }

        output
    }

    /// Format project type for display
    fn format_project_type(project_type: &ProjectType) -> String {
        match project_type {
            ProjectType::Rust => "Rust".to_string(),
            ProjectType::Node => "Node.js".to_string(),
            ProjectType::Python => "Python".to_string(),
            ProjectType::Go => "Go".to_string(),
            ProjectType::Terraform => "Terraform".to_string(),
            ProjectType::Kubernetes => "Kubernetes".to_string(),
            ProjectType::Docker => "Docker".to_string(),
            ProjectType::Multi(types) => {
                let names: Vec<_> = types.iter().map(Self::format_project_type).collect();
                names.join(" + ")
            }
            ProjectType::Generic => "Generic".to_string(),
        }
    }
}

impl std::fmt::Display for ProjectType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", ProjectDetector::format_project_type(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_detect_rust_project() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            r#"
[package]
name = "test-project"
version = "0.1.0"
"#,
        )
        .await
        .unwrap();

        let info = ProjectDetector::detect(dir.path()).await;
        assert_eq!(info.project_type, ProjectType::Rust);
        assert_eq!(info.name, Some("test-project".to_string()));
    }

    #[tokio::test]
    async fn test_detect_node_project() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            r#"{"name": "my-app", "version": "1.0.0"}"#,
        )
        .await
        .unwrap();

        let info = ProjectDetector::detect(dir.path()).await;
        assert_eq!(info.project_type, ProjectType::Node);
        assert_eq!(info.name, Some("my-app".to_string()));
    }

    #[tokio::test]
    async fn test_detect_multi_project() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("Cargo.toml"), "[package]")
            .await
            .unwrap();
        fs::write(dir.path().join("Dockerfile"), "FROM rust")
            .await
            .unwrap();

        let info = ProjectDetector::detect(dir.path()).await;
        match info.project_type {
            ProjectType::Multi(types) => {
                assert!(types.contains(&ProjectType::Rust));
                assert!(types.contains(&ProjectType::Docker));
            }
            _ => panic!("Expected Multi project type"),
        }
    }

    #[tokio::test]
    async fn test_detect_generic_project() {
        let dir = tempdir().unwrap();
        // Empty directory

        let info = ProjectDetector::detect(dir.path()).await;
        assert_eq!(info.project_type, ProjectType::Generic);
    }
}
