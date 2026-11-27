use std::path::PathBuf;
use std::process::Command;

/// Lightweight multi-line UTF-8 text buffer for inline SKILL.md editing.
#[derive(Debug, Clone, Default)]
pub struct SkillEditor {
    pub active: bool,
    pub skill_name: String,
    pub file_path: PathBuf,
    pub lines: Vec<String>,
    pub row: usize,
    /// Character (Unicode scalar) index within `lines[row]`.
    pub col: usize,
    pub dirty: bool,
    pub scroll_y: f32,
}

impl SkillEditor {
    pub fn open(&mut self, skill_name: &str, file_path: PathBuf, content: &str) {
        self.active = true;
        self.skill_name = skill_name.to_string();
        self.file_path = file_path;
        let mut lines: Vec<String> = content
            .replace("\r\n", "\n")
            .split('\n')
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        self.lines = lines;
        self.row = 0;
        self.col = 0;
        self.dirty = false;
        self.scroll_y = 0.0;
    }

    pub fn close(&mut self) {
        self.active = false;
        self.dirty = false;
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    fn byte_idx(s: &str, char_col: usize) -> usize {
        s.char_indices()
            .nth(char_col)
            .map(|(idx, _)| idx)
            .unwrap_or(s.len())
    }

    pub fn insert_str(&mut self, s: &str) {
        let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
        let mut parts = normalized.split('\n');
        if let Some(first) = parts.next() {
            let line = &mut self.lines[self.row];
            let b = Self::byte_idx(line, self.col);
            line.insert_str(b, first);
            self.col += first.chars().count();
        }
        for next in parts {
            let tail = {
                let line = &mut self.lines[self.row];
                let b = Self::byte_idx(line, self.col);
                line.split_off(b)
            };
            self.row += 1;
            let mut new_line = next.to_string();
            new_line.push_str(&tail);
            self.col = next.chars().count();
            self.lines.insert(self.row, new_line);
        }
        self.dirty = true;
    }

    pub fn insert_newline(&mut self) {
        let tail = {
            let line = &mut self.lines[self.row];
            let b = Self::byte_idx(line, self.col);
            line.split_off(b)
        };
        self.row += 1;
        self.col = 0;
        self.lines.insert(self.row, tail);
        self.dirty = true;
    }

    pub fn backspace(&mut self) {
        if self.col > 0 {
            let line = &mut self.lines[self.row];
            let start = Self::byte_idx(line, self.col - 1);
            let end = Self::byte_idx(line, self.col);
            line.drain(start..end);
            self.col -= 1;
            self.dirty = true;
        } else if self.row > 0 {
            let current = self.lines.remove(self.row);
            self.row -= 1;
            self.col = self.lines[self.row].chars().count();
            self.lines[self.row].push_str(&current);
            self.dirty = true;
        }
    }

    pub fn delete_forward(&mut self) {
        let len = self.lines[self.row].chars().count();
        if self.col < len {
            let line = &mut self.lines[self.row];
            let start = Self::byte_idx(line, self.col);
            let end = Self::byte_idx(line, self.col + 1);
            line.drain(start..end);
            self.dirty = true;
        } else if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].push_str(&next);
            self.dirty = true;
        }
    }

    pub fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.lines[self.row].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        let len = self.lines[self.row].chars().count();
        if self.col < len {
            self.col += 1;
        } else if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.row > 0 {
            self.row -= 1;
            let len = self.lines[self.row].chars().count();
            self.col = self.col.min(len);
        }
    }

    pub fn move_down(&mut self) {
        if self.row + 1 < self.lines.len() {
            self.row += 1;
            let len = self.lines[self.row].chars().count();
            self.col = self.col.min(len);
        }
    }

    pub fn move_home(&mut self) {
        self.col = 0;
    }

    pub fn move_end(&mut self) {
        self.col = self.lines[self.row].chars().count();
    }

    pub fn paste_from_clipboard(&mut self) {
        if let Ok(out) = Command::new("pbpaste").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                if !s.is_empty() {
                    self.insert_str(&s);
                }
            }
        }
    }

    pub fn copy_all_to_clipboard(&self) {
        if let Ok(mut child) = Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(self.text().as_bytes());
            }
            let _ = child.wait();
        }
    }

    pub fn ensure_caret_visible(&mut self, line_h: f32, viewport_h: f32) {
        let caret_y = self.row as f32 * line_h;
        if caret_y < self.scroll_y + line_h {
            self.scroll_y = (caret_y - line_h).max(0.0);
        } else if caret_y + line_h * 2.0 > self.scroll_y + viewport_h {
            self.scroll_y = (caret_y + line_h * 2.0 - viewport_h).max(0.0);
        }
    }
}
