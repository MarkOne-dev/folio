use crate::shell::FolioShell;
use gpui_kit::gpui::{ClipboardItem, Context, Pixels, Point, ScrollStrategy};

impl FolioShell {
        /// Toggles the Google Docs-style document outline sidebar in PDF Studio.
    pub(crate) fn toggle_pdf_outline(&mut self, cx: &mut Context<Self>) {
        self.pdf_studio.outline_open = !self.pdf_studio.outline_open;
        cx.notify();
    }

    /// Scrolls the PDF Studio viewport to `page_index_0`.
    pub(crate) fn jump_to_pdf_page(&mut self, page_index_0: usize, cx: &mut Context<Self>) {
        if self.pdf_studio.page_count == 0 {
            return;
        }
        let target = page_index_0.min(self.pdf_studio.page_count.saturating_sub(1));
        self.pdf_studio.active_page_0 = target;
        self.pdf_studio
            .sheet_scroll
            .scroll_to_item(target, ScrollStrategy::Top);
        self.request_pdf_pages(target..target.saturating_add(2), cx);
        cx.notify();
    }

    /// Copies the currently selected PDF text (if any) to the system clipboard.
    pub(crate) fn copy_pdf_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.pdf_studio.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Starts a text selection drag on `page_index` at window coordinates `position`.
    pub(crate) fn begin_pdf_text_selection(
        &mut self,
        page_index: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(word_idx) = self.hit_test_pdf_word(page_index, position) else {
            self.pdf_studio.text_selection = None;
            self.pdf_studio.dragging_text = false;
            cx.notify();
            return;
        };
        self.pdf_studio.text_selection = Some(crate::authoring::pdf_studio::PdfTextSelection {
            page_index,
            anchor_word: word_idx,
            focus_word: word_idx,
        });
        self.pdf_studio.dragging_text = true;
        cx.notify();
    }

    /// Updates the active text selection drag to the word nearest `position`.
    pub(crate) fn update_pdf_text_selection(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !self.pdf_studio.dragging_text {
            return;
        }
        let Some(mut sel) = self.pdf_studio.text_selection else {
            return;
        };
        if let Some(word_idx) = self.hit_test_pdf_word(sel.page_index, position)
            && sel.focus_word != word_idx
        {
            sel.focus_word = word_idx;
            self.pdf_studio.text_selection = Some(sel);
            cx.notify();
        }
    }

    /// Ends an active text selection drag.
    pub(crate) fn end_pdf_text_selection(&mut self, cx: &mut Context<Self>) {
        if self.pdf_studio.dragging_text {
            self.pdf_studio.dragging_text = false;
            cx.notify();
        }
    }

    fn hit_test_pdf_word(&self, page_index: usize, position: Point<Pixels>) -> Option<usize> {
        let bounds = *self.pdf_studio.page_bounds.borrow().get(&page_index)?;
        let bw: f32 = bounds.size.width.into();
        let bh: f32 = bounds.size.height.into();
        if bw <= 1.0 || bh <= 1.0 {
            return None;
        }
        let layer = self.pdf_studio.text_layers.get(&page_index)?;
        if layer.words.is_empty() {
            return None;
        }
        let local_x: f32 = (position.x - bounds.origin.x).into();
        let local_y: f32 = (position.y - bounds.origin.y).into();
        let x_pt = (local_x / bw) * layer.width_pt;
        let y_pt = (local_y / bh) * layer.height_pt;

        if let Some(exact) = layer.words.iter().position(|w| {
            x_pt >= w.x_min - 2.0
                && x_pt <= w.x_max + 2.0
                && y_pt >= w.y_min - 2.0
                && y_pt <= w.y_max + 2.0
        }) {
            return Some(exact);
        }

        layer
            .words
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = word_distance_sq(a, x_pt, y_pt);
                let db = word_distance_sq(b, x_pt, y_pt);
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    }
}

fn word_distance_sq(
    word: &folio_authoring::typst::PdfTextWord,
    x_pt: f32,
    y_pt: f32,
) -> f32 {
    let dx = if x_pt < word.x_min {
        word.x_min - x_pt
    } else if x_pt > word.x_max {
        x_pt - word.x_max
    } else {
        0.0
    };
    let dy = if y_pt < word.y_min {
        word.y_min - y_pt
    } else if y_pt > word.y_max {
        y_pt - word.y_max
    } else {
        0.0
    };
    // Bias vertical distance slightly so dragging horizontally stays on the same line.
    dx * dx + (dy * 2.5) * (dy * 2.5)
}
