//! Page arrangement for SumatraPDF-style view modes.
//!
//! A document is displayed as a sequence of *rows*. Each row holds one or two pages:
//! - `Single`: one page per row.
//! - `Facing`: pages paired as (1,2), (3,4), ...
//! - `Book`:   cover page alone, then (2,3), (4,5), ... — like a printed book.
//!
//! Continuous mode (toggled independently with `c`) stacks every row in one scroll area;
//! otherwise only the row containing the current page is shown.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Single,
    Facing,
    Book,
}

impl ViewMode {
    pub fn to_db(self) -> i32 {
        match self {
            ViewMode::Single => 0,
            ViewMode::Facing => 1,
            ViewMode::Book => 2,
        }
    }

    pub fn from_db(v: i32) -> Self {
        match v {
            1 => ViewMode::Facing,
            2 => ViewMode::Book,
            _ => ViewMode::Single,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Single => "Single Page",
            ViewMode::Facing => "Facing",
            ViewMode::Book => "Book View",
        }
    }

    /// Number of rows needed to show `page_count` pages.
    pub fn row_count(self, page_count: usize) -> usize {
        match (self, page_count) {
            (_, 0) => 0,
            (ViewMode::Single, n) => n,
            (ViewMode::Facing, n) => (n + 1) / 2,
            (ViewMode::Book, n) => (n + 2) / 2,
        }
    }

    /// Index of the row that contains `page`.
    pub fn row_of(self, page: usize) -> usize {
        match self {
            ViewMode::Single => page,
            ViewMode::Facing => page / 2,
            ViewMode::Book if page == 0 => 0,
            ViewMode::Book => (page + 1) / 2,
        }
    }

    /// Page indices displayed in `row` (left to right).
    pub fn pages_in_row(self, row: usize, page_count: usize) -> std::ops::Range<usize> {
        let (start, width) = match self {
            ViewMode::Single => (row, 1),
            ViewMode::Facing => (row * 2, 2),
            ViewMode::Book if row == 0 => (0, 1),
            ViewMode::Book => (row * 2 - 1, 2),
        };
        let start = start.min(page_count);
        start..(start + width).min(page_count)
    }

    /// First page of `row` — the page navigation lands on when moving by row.
    pub fn first_page_of_row(self, row: usize, page_count: usize) -> usize {
        self.pages_in_row(row, page_count).start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(mode: ViewMode, n: usize) -> Vec<Vec<usize>> {
        (0..mode.row_count(n)).map(|r| mode.pages_in_row(r, n).collect()).collect()
    }

    #[test]
    fn facing_pairs_pages() {
        assert_eq!(rows(ViewMode::Facing, 5), vec![vec![0, 1], vec![2, 3], vec![4]]);
    }

    #[test]
    fn book_puts_cover_alone() {
        assert_eq!(rows(ViewMode::Book, 5), vec![vec![0], vec![1, 2], vec![3, 4]]);
        assert_eq!(rows(ViewMode::Book, 4), vec![vec![0], vec![1, 2], vec![3]]);
        assert_eq!(rows(ViewMode::Book, 1), vec![vec![0]]);
    }

    #[test]
    fn row_of_is_consistent_with_pages_in_row() {
        for mode in [ViewMode::Single, ViewMode::Facing, ViewMode::Book] {
            for n in 0..12 {
                for (r, pages) in rows(mode, n).iter().enumerate() {
                    for &p in pages {
                        assert_eq!(mode.row_of(p), r, "{mode:?} n={n} p={p}");
                    }
                }
            }
        }
    }
}
