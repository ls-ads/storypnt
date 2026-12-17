// The same three authoring views run in the desktop and browser hosts.
impl App {
    pub(super) fn draw_world(&mut self, frame: &mut Frame, area: Rect) {
        let tree_width = (area.width / 3).clamp(22, 34).min(area.width);
        let [tree_area, sheet_area] =
            Layout::horizontal([Constraint::Length(tree_width), Constraint::Min(1)]).areas(area);
        let in_tree = self.world_view.focus == Focus::Tree;
        let inner = pane(frame, tree_area, "world", in_tree, &self.theme);
        self.world_view
            .tree
            .draw(inner, frame.buffer_mut(), in_tree, &self.theme);
        let title = self.world_view.sheet.title();
        let inner = pane(frame, sheet_area, &title, !in_tree, &self.theme);
        self.world_view
            .sheet
            .draw(inner, frame.buffer_mut(), !in_tree, &self.theme);
    }

    pub(super) fn draw_plot(&mut self, frame: &mut Frame, area: Rect) {
        // The lower pane takes six lines inside its border, fewer on a
        // short screen, so the events keep most of the room.
        let lower = if area.height >= 20 { 8 } else { (area.height / 3).max(3) };
        let [upper_area, lower_area] = Layout::vertical([Constraint::Min(3), Constraint::Length(lower)]).areas(area);
        let on_events = !self.plot.on_impacts;
        let title = self.plot.title();
        let inner = pane(frame, upper_area, &title, on_events, &self.theme);
        self.plot.draw(inner, frame.buffer_mut(), true, &self.theme);
        let title = self.plot.detail_title();
        let inner = pane(frame, lower_area, &title, !on_events, &self.theme);
        self.plot
            .draw_detail(inner, frame.buffer_mut(), !on_events, &self.theme);
    }

    pub(super) fn draw_draft(&mut self, frame: &mut Frame, area: Rect) {
        let tree_width = (area.width * 11 / 20).clamp(30.min(area.width), 70.max(area.width / 2));
        let [tree_area, page_area] =
            Layout::horizontal([Constraint::Length(tree_width.min(area.width)), Constraint::Min(1)]).areas(area);
        let reading = self.draft.reading;
        let inner = pane(frame, tree_area, "draft", !reading, &self.theme);
        self.draft.draw(inner, frame.buffer_mut(), !reading, &self.theme);
        let title = self.draft.row().map_or_else(String::new, |row| self.draft.name(row));
        let inner = pane(frame, page_area, &title, reading, &self.theme);
        let empty = match self.draft.row() {
            Some(DraftRow::Scene(..)) => "Not written yet. e writes it in your editor.",
            _ => "",
        };
        self.draft.pager.draw(inner, frame.buffer_mut(), empty, &self.theme);
    }
}
