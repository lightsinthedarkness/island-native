/// Lightweight UTF-8 custom text input state for inline Chat Reply and Command Bar.
#[derive(Debug, Clone, Default)]
pub struct TextInputState {
    pub text: String,
    pub cursor_char: usize,
    pub select_all: bool,
    pub focused: bool,
    pub last_activity_ms: i64,
}

impl TextInputState {
    pub fn focus(&mut self, now_ms: i64) {
        self.focused = true;
        self.select_all = false;
        self.cursor_char = self.text.chars().count();
        self.last_activity_ms = now_ms;
    }

    pub fn blur(&mut self) {
        self.focused = false;
        self.select_all = false;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor_char = 0;
        self.select_all = false;
    }

    pub fn set_text(&mut self, s: &str, now_ms: i64) {
        self.text = s.to_string();
        self.cursor_char = self.text.chars().count();
        self.select_all = false;
        self.last_activity_ms = now_ms;
    }

    fn byte_index_of_char(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    pub fn insert_char(&mut self, ch: char, now_ms: i64) {
        if ch.is_control() {
            return;
        }
        if self.select_all {
            self.text.clear();
            self.cursor_char = 0;
            self.select_all = false;
        }
        let max_chars = 240;
        if self.text.chars().count() >= max_chars {
            return;
        }
        let b = self.byte_index_of_char(self.cursor_char);
        self.text.insert(b, ch);
        self.cursor_char += 1;
        self.last_activity_ms = now_ms;
    }

    pub fn insert_str(&mut self, s: &str, now_ms: i64) {
        for ch in s.chars() {
            if ch == '\r' || ch == '\n' {
                self.insert_char(' ', now_ms);
            } else if !ch.is_control() {
                self.insert_char(ch, now_ms);
            }
        }
    }

    pub fn backspace(&mut self, now_ms: i64) {
        if self.select_all {
            self.clear();
            self.last_activity_ms = now_ms;
            return;
        }
        if self.cursor_char > 0 {
            let start = self.byte_index_of_char(self.cursor_char - 1);
            let end = self.byte_index_of_char(self.cursor_char);
            self.text.replace_range(start..end, "");
            self.cursor_char -= 1;
            self.last_activity_ms = now_ms;
        }
    }

    pub fn delete(&mut self, now_ms: i64) {
        if self.select_all {
            self.clear();
            self.last_activity_ms = now_ms;
            return;
        }
        let len = self.text.chars().count();
        if self.cursor_char < len {
            let start = self.byte_index_of_char(self.cursor_char);
            let end = self.byte_index_of_char(self.cursor_char + 1);
            self.text.replace_range(start..end, "");
            self.last_activity_ms = now_ms;
        }
    }

    pub fn move_left(&mut self, now_ms: i64) {
        self.select_all = false;
        if self.cursor_char > 0 {
            self.cursor_char -= 1;
        }
        self.last_activity_ms = now_ms;
    }

    pub fn move_right(&mut self, now_ms: i64) {
        self.select_all = false;
        let len = self.text.chars().count();
        if self.cursor_char < len {
            self.cursor_char += 1;
        }
        self.last_activity_ms = now_ms;
    }

    pub fn move_home(&mut self, now_ms: i64) {
        self.select_all = false;
        self.cursor_char = 0;
        self.last_activity_ms = now_ms;
    }

    pub fn move_end(&mut self, now_ms: i64) {
        self.select_all = false;
        self.cursor_char = self.text.chars().count();
        self.last_activity_ms = now_ms;
    }

    pub fn select_all(&mut self, now_ms: i64) {
        if !self.text.is_empty() {
            self.select_all = true;
            self.cursor_char = self.text.chars().count();
            self.last_activity_ms = now_ms;
        }
    }

    pub fn text_before_cursor(&self) -> &str {
        let b = self.byte_index_of_char(self.cursor_char);
        &self.text[..b]
    }

    pub fn caret_visible(&self, now_ms: i64) -> bool {
        if !self.focused {
            return false;
        }
        let elapsed = (now_ms - self.last_activity_ms).max(0);
        (elapsed / 530) % 2 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_input_utf8_editing_and_navigation() {
        let mut s = TextInputState::default();
        s.focus(1000);
        assert!(s.focused);
        assert!(s.caret_visible(1000));
        assert!(!s.caret_visible(1530));
        assert!(s.caret_visible(2060));

        s.insert_str("Halo 🚀 dunia", 1100);
        assert_eq!(s.text, "Halo 🚀 dunia");
        assert_eq!(s.cursor_char, 12);

        // Move left past "dunia" (5 chars) + space
        for _ in 0..6 {
            s.move_left(1200);
        }
        assert_eq!(s.text_before_cursor(), "Halo 🚀");
        s.backspace(1300); // removes rocket emoji cleanly (4 UTF-8 bytes)
        assert_eq!(s.text, "Halo  dunia");
        s.delete(1400); // removes extra space
        assert_eq!(s.text, "Halo dunia");

        s.move_home(1500);
        assert_eq!(s.text_before_cursor(), "");
        s.insert_char('!', 1600);
        assert_eq!(s.text, "!Halo dunia");

        s.select_all(1700);
        s.insert_str("Baris 1\r\nBaris 2", 1800);
        assert_eq!(s.text, "Baris 1  Baris 2");

        s.move_end(1900);
        assert_eq!(s.text_before_cursor(), "Baris 1  Baris 2");
        s.blur();
        assert!(!s.caret_visible(1900));
    }
}
