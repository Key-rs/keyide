//! 断点持久化模型：按文件保存 1 基行号并支持切换。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugBreakpoints {
    #[serde(default)]
    pub files: Vec<(PathBuf, Vec<u32>)>,
}

impl DebugBreakpoints {
    #[allow(dead_code)]
    pub fn lines_for(&self, path: &Path) -> &[u32] {
        self.files
            .iter()
            .find(|(file, _)| file == path)
            .map(|(_, lines)| lines.as_slice())
            .unwrap_or(&[])
    }

    #[allow(dead_code)]
    pub fn is_set(&self, path: &Path, line: u32) -> bool {
        self.lines_for(path).contains(&line)
    }

    /// 切换 1 基行号断点，返回切换后是否处于设置状态。
    pub fn toggle(&mut self, path: &Path, line: u32) -> bool {
        if line == 0 {
            return false;
        }
        if let Some((_, lines)) = self.files.iter_mut().find(|(file, _)| file == path) {
            if let Some(index) = lines.iter().position(|existing| *existing == line) {
                lines.remove(index);
                if lines.is_empty() {
                    self.files.retain(|(file, _)| file != path);
                }
                return false;
            }
            lines.push(line);
            lines.sort_unstable();
            return true;
        }
        self.files.push((path.to_path_buf(), vec![line]));
        self.files.sort_by(|a, b| a.0.cmp(&b.0));
        true
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.files.iter().all(|(_, lines)| lines.is_empty())
    }

    pub fn grouped(&self) -> Vec<(PathBuf, Vec<u32>)> {
        self.files
            .iter()
            .filter_map(|(path, lines)| {
                let mut lines: Vec<u32> = lines.iter().copied().filter(|line| *line > 0).collect();
                lines.sort_unstable();
                lines.dedup();
                (!lines.is_empty()).then(|| (path.clone(), lines))
            })
            .collect()
    }
}
