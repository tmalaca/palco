//! Page view: split a laid-out song into screen-sized pages along its
//! sections, as SongbookPro does ("Split songs over several pages",
//! `ChoSectionBuilder`, `blocksPerColumn`, `columnsToPage`).
//!
//! The song is first laid out as one long column. Its blocks (the header,
//! then one block per section) fill columns of the screen's height: a block
//! that doesn't fit in what is left of a column moves whole to the next
//! column, so a section is never cut in two. Only a section taller than a
//! whole column is split, at the start of a line (a chord line and its
//! lyric line stay together). Columns are then grouped into pages.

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

/// Fill columns of height `col_h` with the blocks. `row_starts` are the
/// tops of the lines (where an oversized block may be cut).
pub fn columns(blocks: &[(f32, f32)], row_starts: &[f32], col_h: f32) -> Vec<Column> {
    let col_h = col_h.max(40.0);
    let mut out: Vec<Column> = Vec::new();
    let mut cur: Option<Column> = None;
    for &(b0, b1) in blocks {
        if let Some(c) = cur.as_mut() {
            if b1 - c.y0 <= col_h {
                c.y1 = b1;
                continue;
            }
            out.push(*c);
        }
        if b1 - b0 <= col_h {
            cur = Some(Column { y0: b0, y1: b1 });
            continue;
        }
        // Taller than a column: cut at the last line start that still fits.
        let mut a = b0;
        while b1 - a > col_h {
            let limit = a + col_h;
            let cut = row_starts.iter().copied().filter(|t| *t > a + 1.0 && *t <= limit).fold(None, |m: Option<f32>, t| Some(m.map_or(t, |m| m.max(t)))).unwrap_or(limit);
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
        // header alone (the section can't fit after it), then cuts at line starts
        assert_eq!(c[0], Column { y0: 0.0, y1: 50.0 });
        assert_eq!(c[1], Column { y0: 50.0, y1: 290.0 });
        for col in &c[1..c.len() - 1] {
            assert!(rows.contains(&col.y1), "cut at {} is not a line start", col.y1);
            assert!(col.y1 - col.y0 <= 250.0);
        }
        assert_eq!(c.last().unwrap().y1, 650.0);
    }

    #[test]
    fn short_song_is_one_column() {
        let c = columns(&blocks(&[80.0, 160.0], 240.0), &[], 600.0);
        assert_eq!(c, vec![Column { y0: 0.0, y1: 240.0 }]);
    }

    #[test]
    fn auto_columns() {
        assert_eq!(column_count(0, 960.0, 560.0), 2);
        assert_eq!(column_count(0, 600.0, 900.0), 1);
        assert_eq!(column_count(3, 600.0, 900.0), 3);
    }
}
