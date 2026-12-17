// The host supplies the editor, history and generation actions.
impl App {
    pub(super) fn on_draft_key(&mut self, code: KeyCode, times: isize) {
        if self.draft.reading {
            match code {
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Char('h') | KeyCode::Left => self.draft.reading = false,
                KeyCode::Char('e') => self.edit_scene(),
                KeyCode::Char('r') => self.plan_from_draft(false),
                KeyCode::Char('R') => self.plan_from_draft(true),
                KeyCode::Char('y') => self.copy_scene(),
                KeyCode::Char('b') => self.toggle_shows(Shows::Brief),
                KeyCode::Char('x') => self.toggle_shows(Shows::Findings),
                KeyCode::Char('c') => self.compare_newest(),
                KeyCode::Enter if self.draft.shows == Shows::Findings => self.list_scene_checks(),
                _ => {}
            }
            return;
        }
        match code {
            KeyCode::Char('l') | KeyCode::Right => {
                self.draft.open();
                self.load_pager();
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.draft.close();
                self.load_pager();
            }
            KeyCode::Enter => match self.draft.row() {
                Some(Row::Scene(..)) => self.draft_read(),
                _ => self.draft.toggle(),
            },
            KeyCode::Tab | KeyCode::BackTab => self.draft_read(),
            KeyCode::Char('e') => self.edit_scene(),
            KeyCode::Char('r') => self.plan_from_draft(false),
            KeyCode::Char('R') => self.plan_from_draft(true),
            KeyCode::Char('b') => self.toggle_shows(Shows::Brief),
            KeyCode::Char('x') => self.toggle_shows(Shows::Findings),
            KeyCode::Char('c') => self.compare_newest(),
            KeyCode::Char('v') => self.scene_versions(),
            KeyCode::Char('s') => self.toggle_final(),
            KeyCode::Char('J') => self.move_book_object(times as i64),
            KeyCode::Char('K') => self.move_book_object(-(times as i64)),
            KeyCode::Char('y') => self.copy_scene(),
            _ => {}
        }
    }

    /// Move the focus to the scene on the right, to read it.
    pub(super) fn draft_read(&mut self) {
        if self.draft.scene().is_none() {
            self.say("move to a scene to read it");
            return;
        }
        self.load_pager();
        self.draft.reading = true;
    }
}
