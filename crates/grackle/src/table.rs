//! The results in gpui-kit's table. It lays out the columns and lets the mouse change their widths. The
//! selection, the keys and the scroll position are Grackle's, in view.rs.

use crate::columns::{Column, MIN_WIDTH};
use crate::view::SearchView;
use gpui_kit::component::scroll::ScrollbarHandle;
use gpui_kit::component::table::{self, TableDelegate, TableState};
use gpui_kit::{App, Bounds, Context, Edges, Pixels, Point, Size, Stateful, WeakEntity, Window, div, point, prelude::*, px, size};
use std::cell::Cell;
use std::rc::Rc;

/// What the table shows. It gets only the rows in view: it counts in f32 pixels, which can't address
/// single ones in a list of a million rows.
///
/// The table asks for the numbers while the window is being changed, so they are copies. The cells it
/// asks for later, and those come from the window.
pub struct Rows {
    pub view: WeakEntity<SearchView>,
    pub columns: Vec<Column>,
    /// Of those columns.
    pub widths: Vec<f32>,
    /// The width that they had together, for the last frame.
    pub room: f32,
    /// The first row in view, and how many there are.
    pub first: usize,
    pub count: usize,
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.count
    }

    fn column(&self, ix: usize, _: &App) -> table::Column {
        let column = self.columns[ix];
        table::Column::new(column.key(), column.title())
            .width(px(self.widths[ix]))
            .min_width(px(MIN_WIDTH))
            .max_width(px(10_000.))
            // the cells have their own, so that a header can be coloured from edge to edge
            .paddings(Edges::all(px(0.)))
    }

    /// A double click on a column's edge.
    fn fit_column(&mut self, ix: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> Option<Pixels> {
        let (view, column) = (self.view.clone(), self.columns[ix]);
        cx.defer(move |cx| {
            view.update(cx, |view, cx| view.reset_width(column, cx)).ok();
        });
        None
    }

    fn render_header(&mut self, _: &mut Window, cx: &mut Context<TableState<Self>>) -> Stateful<gpui_kit::Div> {
        let header = self.view.update(cx, |view, cx| view.render_header(cx));
        header.unwrap_or_else(|_| div().id("header"))
    }

    fn render_th(&mut self, ix: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let column = self.columns[ix];
        // it covers the cell, so it can't be in anything smaller
        let title = self.view.update(cx, |view, cx| view.render_title(column, cx));
        title.unwrap_or_else(|_| div().id(ix))
    }

    fn render_tr(&mut self, row: usize, window: &mut Window, cx: &mut Context<TableState<Self>>) -> Stateful<gpui_kit::Div> {
        let ix = self.first + row;
        let tr = self.view.update(cx, |view, cx| view.render_row(ix, window, cx));
        tr.unwrap_or_else(|_| div().id(ix))
    }

    fn render_td(&mut self, row: usize, ix: usize, window: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let (row, column) = (self.first + row, self.columns[ix]);
        let scale = window.scale_factor();
        let cell = self.view.read_with(cx, |view, cx| view.render_cell(row, column, scale, cx));
        cell.ok().flatten().unwrap_or_else(div)
    }

    fn render_last_empty_col(&mut self, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement {
        div()
    }

    fn render_empty(&mut self, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement {
        div()
    }
}

/// The scroll position, for gpui-kit's scroll bar.
#[derive(Clone)]
pub struct ListScroll {
    /// The first visible row, with fraction.
    pub top: Rc<Cell<f64>>,
    pub total: usize,
    pub height: f64,
    /// The height of a row.
    pub row: f64,
}

impl ListScroll {
    /// The last position.
    pub fn max(&self) -> f64 {
        (self.total as f64 - self.height / self.row).max(0.)
    }

    /// The same in the scroll bar's pixels.
    fn extent(&self) -> f32 {
        f32::from(self.content_size().height) - self.height as f32
    }
}

impl ScrollbarHandle for ListScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        Bounds::default() // the bar uses its own
    }

    fn offset(&self) -> Point<Pixels> {
        let max = self.max();
        let part = if max > 0. { self.top.get() / max } else { 0. };
        point(px(0.), px(-(part as f32 * self.extent())))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let extent = self.extent();
        if extent > 0. {
            self.top.set((-f32::from(offset.y) / extent).clamp(0., 1.) as f64 * self.max());
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        size(px(0.), px((self.total as f64 * self.row) as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_position() {
        let list = |total, top| ListScroll {
            top: Rc::new(Cell::new(top)),
            total,
            height: 500.,
            row: 25.,
        };
        let fits = list(3, 0.);
        assert_eq!((fits.max(), fits.offset().y), (0., px(0.)));
        // the ends are reached exactly, also where f32 has no single pixels any more
        for total in [21, 2_400_256, 10_000_000] {
            let list = list(total, total as f64 - 20.);
            assert_eq!(list.top.get(), list.max());
            let end = list.offset();
            list.set_offset(point(px(0.), px(0.)));
            assert_eq!(list.top.get(), 0.);
            list.set_offset(end);
            assert_eq!(list.top.get(), list.max());
        }
    }
}
