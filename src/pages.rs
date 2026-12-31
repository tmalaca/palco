//! Page view: split a laid-out song into screen-sized pages along its
//! sections, as SongbookPro does ("Split songs over several pages",
//! `ChoSectionBuilder`, `blocksPerColumn`, `columnsToPage`).
//!
//! The song is first laid out as one long column. Its blocks (the header,
//! then one block per section) fill columns of the screen's height. A block
//! that doesn't fit in what is left of a column moves whole to the next column
//! only when little is left: where that would leave a large blank, it starts
//! there and goes on in the next column. It is always cut at the start of a
//! line (a chord line and its lyric line stay together), with at least two
//! lines before the cut (one where the blank would be larger still). Columns
//! are then grouped into pages.

/// A piece of the long layout shown in one column: content y from `y0` to `y1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub y0: f32,
    pub y1: f32,
}

/// Blocks from the section start positions: the header (before the first
/// section), then one block per section, up to the total height.
pub fn blocks(section_starts: &[f32], height: f32) -> Vec<(f32, f32)> {
    let mut cuts: Vec<f32> = vec![0.0];
    for &s in section_starts {
        if s > *cuts.last().unwrap() + 0.5 && s < height {
            cuts.push(s);
        }
    }
    cuts.push(height);
    cuts.windows(2).filter(|w| w[1] - w[0] > 0.5).map(|w| (w[0], w[1])).collect()
}

/// Tops of the pages, and the sections as the layout gives them.
pub type Pages = (Vec<f32>, Vec<(String, f32, f32)>);

/// The page of `new` with what page `page` of `old` started with: the same song after the
/// device was turned, or with another text size or view.
pub fn same_place(old: &Pages, page: usize, new: &Pages) -> usize {
    if old.0 == new.0 || old.1.len() != new.1.len() {
        return page;
    }
    let Some(top) = old.0.get(page).filter(|_| page > 0) else { return page };
    let y = match old.1.iter().rposition(|s| s.1 <= *top + 6.0) {
        Some(i) => {
            let (was, is) = (&old.1[i], &new.1[i]);
            is.1 + (top - was.1).max(0.0) / (was.2 - was.1).max(1.0) * (is.2 - is.1)
        }
        // no names to go by: as far into the song as before
        None => return page * new.0.len() / old.0.len(),
    };
    new.0.iter().rposition(|start| *start <= y + 1.0).unwrap_or(0)
}

/// A section that is only its name (followed at once by another section)
/// stays with the next one, so the name is not left alone at the bottom of a
/// page. Only when its first line then fits in the same column.
fn with_headings(blocks: &[(f32, f32)], row_starts: &[f32], col_h: f32) -> Vec<(f32, f32)> {
    let rows_in = |a: f32, b: f32| row_starts.iter().copied().filter(move |t| *t >= a && *t < b);
    let mut out: Vec<(f32, f32)> = Vec::new();
    for &(b0, b1) in blocks.iter().rev() {
        if let Some(next) = out.last_mut() {
            let first_line_end = rows_in(next.0, next.1).nth(1).unwrap_or(next.1);
            // (the block at the top is the song's header, not a section)
            if b0 > 0.0 && !row_starts.is_empty() && rows_in(b0, b1).next().is_none() && first_line_end - b0 <= col_h {
                next.0 = b0;
                continue;
            }
        }
        out.push((b0, b1));
    }
    out.reverse();
    out
}

/// The most of a column that may stay blank, so that a section is not cut.
const MAX_BLANK: f32 = 0.15;
/// Above this, one line under the section's name is enough to start it there.
const LARGE_BLANK: f32 = 0.2;

/// Fill columns of height `col_h` with the blocks. `row_starts` are the
/// tops of the lines (where an oversized block may be cut).
pub fn columns(blocks: &[(f32, f32)], row_starts: &[f32], col_h: f32) -> Vec<Column> {
    let col_h = col_h.max(40.0);
    let mut out: Vec<Column> = Vec::new();
    // Only the song's name (and artist, key...) so far, with room below it for
    // at least the first line of the section that starts at `b0`.
    let name_only = |c: &Column, b0: f32| {
        let no_lines = !row_starts.iter().any(|t| *t >= c.y0 && *t < b0);
        let mut below = row_starts.iter().filter(|t| **t >= b0);
        no_lines && below.next().is_some() && below.next().is_some_and(|second| *second <= c.y0 + col_h)
    };
    // Moving the section `b0..b1` whole would leave a large blank, and at least
    // two of its lines (one, where the blank is larger still) fit there: it
    // starts in this column.
    let flows = |c: &Column, b0: f32, b1: f32| {
        let end = c.y0 + col_h;
        let rows: Vec<f32> = row_starts.iter().copied().filter(|t| *t >= b0 && *t < b1).collect();
        // that many lines end where the next one starts
        let fit = |lines: usize| rows.len() >= lines && rows.get(lines).copied().unwrap_or(b1) <= end;
        let blank = end - b0;
        (blank > col_h * MAX_BLANK && fit(2)) || (blank > col_h * LARGE_BLANK && fit(1))
    };
    let mut cur: Option<Column> = None;
    for (b0, b1) in with_headings(blocks, row_starts, col_h) {
        let mut a = b0;
        if let Some(c) = cur.as_mut() {
            if b1 - c.y0 <= col_h {
                c.y1 = b1;
                continue;
            }
            if name_only(c, b0) || flows(c, b0, b1) {
                a = c.y0;
            } else {
                out.push(*c);
            }
        }
        if b1 - a <= col_h {
            cur = Some(Column { y0: a, y1: b1 });
            continue;
        }
        // Taller than what is left: cut at the last line start that still
        // fits, or one line earlier where a single line would be left over.
        while b1 - a > col_h {
            let limit = a + col_h;
            let fit: Vec<f32> = row_starts.iter().copied().filter(|t| *t > a + 1.0 && *t > b0 && *t <= limit).collect();
            let left_over = row_starts.iter().filter(|t| **t > limit && **t < b1).count();
            let cut = match fit[..] {
                [.., before, _] if left_over == 0 && fit.len() >= 4 => before,
                [.., last] => last,
                _ => limit,
            };
            out.push(Column { y0: a, y1: cut });
            a = cut;
        }
        cur = Some(Column { y0: a, y1: b1 });
    }
    if let Some(c) = cur {
        out.push(c);
    }
    if out.is_empty() {
        out.push(Column { y0: 0.0, y1: 0.0 });
    }
    out
}

/// How many columns fit side by side: the setting (1–3), or automatic: two
/// on a wide screen in landscape, else one.
pub fn column_count(setting: usize, width: f32, height: f32) -> usize {
    match setting {
        1..=3 => setting,
        _ => {
            if width >= 880.0 && width > height * 1.2 {
                2
            } else {
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_is_kept_when_the_pages_change() {
        let sections = |h: f32| (0..4).map(|i| (String::new(), 100.0 + i as f32 * h, 100.0 + (i + 1) as f32 * h)).collect::<Vec<_>>();
        let tall: Pages = (vec![0.0, 296.0], sections(100.0));
        let wide: Pages = (vec![0.0, 96.0, 146.0, 196.0, 246.0, 296.0, 396.0], sections(100.0));
        assert_eq!(same_place(&tall, 1, &wide), 5);
        assert_eq!(same_place(&wide, 5, &tall), 1);
        assert_eq!(same_place(&wide, 3, &tall), 0);
        assert_eq!(same_place(&tall, 0, &wide), 0);
        // just opened from the end, or nothing known of the pages before
        assert_eq!(same_place(&tall, usize::MAX - 1, &wide), usize::MAX - 1);
        assert_eq!(same_place(&(vec![], vec![]), 2, &wide), 2);
        // no sections
        assert_eq!(same_place(&(vec![0.0, 9.0], vec![]), 1, &(vec![0.0, 5.0, 9.0, 15.0], vec![])), 2);
    }

    #[test]
    fn sections_move_whole_to_the_next_column() {
        // header 0-100, sections 100-300, 300-500, 500-560
        let b = blocks(&[100.0, 300.0, 500.0], 560.0);
        assert_eq!(b, vec![(0.0, 100.0), (100.0, 300.0), (300.0, 500.0), (500.0, 560.0)]);
        let c = columns(&b, &[], 350.0);
        // header + first section fit (300); the second section would end at 500 > 350 -> next column
        assert_eq!(c, vec![Column { y0: 0.0, y1: 300.0 }, Column { y0: 300.0, y1: 560.0 }]);
    }

    #[test]
    fn a_huge_section_is_cut_at_a_line_start() {
        let b = blocks(&[50.0], 650.0);
        let rows: Vec<f32> = (0..30).map(|i| 50.0 + i as f32 * 20.0).collect();
        let c = columns(&b, &rows, 250.0);
        // it starts right under the song's name, then cuts at line starts
        assert_eq!(c[0], Column { y0: 0.0, y1: 250.0 });
        assert_eq!(c[1], Column { y0: 250.0, y1: 490.0 });
        for col in &c[..c.len() - 1] {
            assert!(rows.contains(&col.y1), "cut at {} is not a line start", col.y1);
            assert!(col.y1 - col.y0 <= 250.0);
        }
        assert_eq!(c.last().unwrap().y1, 650.0);
    }

    #[test]
    fn the_name_is_not_left_alone_on_a_page() {
        // the first section would fit whole on the next page, but it starts under the name
        let rows = [130.0, 170.0, 210.0, 250.0, 290.0, 360.0, 400.0];
        let b = blocks(&[100.0, 330.0], 440.0);
        let c = columns(&b, &rows, 240.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 210.0 }, Column { y0: 210.0, y1: 440.0 }]);
        // no room for even one line under the name: nothing to gain by cutting
        let c = columns(&b, &rows, 235.0 - 70.0);
        assert_eq!(c[0], Column { y0: 0.0, y1: 100.0 });
        // no room for two lines of a later section: it moves whole
        let b = blocks(&[100.0, 180.0], 380.0);
        let rows = [130.0, 200.0, 240.0, 280.0, 320.0];
        let c = columns(&b, &rows, 220.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 180.0 }, Column { y0: 180.0, y1: 380.0 }]);
        // ...but one line is enough where the blank would be larger
        let c = columns(&b, &rows, 250.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 240.0 }, Column { y0: 240.0, y1: 380.0 }]);
    }

    #[test]
    fn no_large_blank_at_the_end_of_a_column() {
        // two sections of ten lines: the second one starts right after the first
        let rows: Vec<f32> = (0..20).map(|i| i as f32 * 30.0).collect();
        let c = columns(&blocks(&[300.0], 600.0), &rows, 480.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 480.0 }, Column { y0: 480.0, y1: 600.0 }]);
        // little is left under the first one: the second one moves whole
        let c = columns(&blocks(&[300.0], 600.0), &rows, 340.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 300.0 }, Column { y0: 300.0, y1: 600.0 }]);
        // a single line is not left over on the next page
        let c = columns(&blocks(&[300.0], 600.0), &rows, 580.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 540.0 }, Column { y0: 540.0, y1: 600.0 }]);
        // whatever the sizes, everything is shown once, in order, and fits
        for col_h in [200.0, 333.0, 410.0, 777.0] {
            let c = columns(&blocks(&[90.0, 210.0, 420.0], 600.0), &rows, col_h);
            assert_eq!((c[0].y0, c.last().unwrap().y1), (0.0, 600.0));
            assert!(c.windows(2).all(|w| w[0].y1 == w[1].y0));
            assert!(c.iter().all(|c| c.y1 - c.y0 <= col_h && c.y1 > c.y0));
        }
    }

    #[test]
    fn short_song_is_one_column() {
        let c = columns(&blocks(&[80.0, 160.0], 240.0), &[], 600.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 240.0 }]);
    }

    #[test]
    fn a_name_alone_goes_with_what_follows() {
        // header 0-50, a section 50-200, a name alone 200-230, its content 230-400
        let b = blocks(&[50.0, 200.0, 230.0], 400.0);
        let c = columns(&b, &[80.0, 120.0, 260.0, 300.0], 250.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 200.0 }, Column { y0: 200.0, y1: 400.0 }]);
        // content taller than a page: the name still goes with its first line
        let c = columns(&blocks(&[50.0, 200.0, 230.0], 900.0), &[80.0, 260.0, 400.0, 600.0, 800.0], 250.0);
        assert_eq!((c[0].y1, c[1].y0, c[1].y1), (200.0, 200.0, 400.0));
    }

    #[test]
    fn auto_columns() {
        assert_eq!(column_count(0, 960.0, 560.0), 2);
        assert_eq!(column_count(0, 600.0, 900.0), 1);
        assert_eq!(column_count(3, 600.0, 900.0), 3);
    }
}
