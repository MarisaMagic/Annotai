//! Annotai, on the original 78 x 14 stage. The flat, moving and pin versions share
//! the same disjoint blocks. Coordinates are in pitches (three drawing units).

pub const CENTERS: [f64; 7] = [16.5, 54., 90., 126., 159., 192., 222.];
pub const LAST: usize = CENTERS.len() - 1;
pub const DOT: [u8; 4] = [72, 0, 4, 4];

// Letter index, then left, top, width, height. Keep the rows disjoint so that
// translucent ink has the same density at the corners as on the stems.
pub const BLOCKS: &[(usize, [u8; 4])] = &[
    (0, [4, 1, 3, 2]), (0, [2, 3, 7, 2]), (0, [0, 5, 3, 8]), (0, [8, 5, 3, 8]), (0, [3, 8, 5, 2]),
    (1, [13, 4, 3, 9]), (1, [16, 4, 5, 2]), (1, [20, 6, 3, 7]),
    (2, [25, 4, 3, 9]), (2, [28, 4, 5, 2]), (2, [32, 6, 3, 7]),
    (3, [39, 4, 6, 2]), (3, [37, 6, 3, 5]), (3, [44, 6, 3, 5]), (3, [39, 11, 6, 2]),
    (4, [51, 1, 3, 10]), (4, [49, 4, 2, 2]), (4, [54, 4, 3, 2]), (4, [53, 11, 4, 2]),
    (5, [60, 4, 7, 2]), (5, [66, 6, 3, 7]), (5, [61, 7, 5, 2]), (5, [59, 9, 3, 2]), (5, [61, 11, 5, 2]),
    (6, DOT), (6, [71, 6, 2, 2]), (6, [73, 6, 3, 5]), (6, [71, 11, 7, 2]),
];

pub fn units(block: [u8; 4]) -> [f64; 4] {
    block.map(|v| f64::from(v) * 3.0)
}

// Preserve the board's row-major traversal for the pin renderer and physics.
pub const GRID: [[u8; 78]; 14] = {
    let mut grid = [[0; 78]; 14];
    let mut i = 0;
    while i < BLOCKS.len() {
        let (_, [x, y, w, h]) = BLOCKS[i];
        let mut r = y;
        while r < y + h {
            let mut c = x;
            while c < x + w {
                grid[r as usize][c as usize] = if y == DOT[1] { 3 } else { 2 };
                c += 1;
            }
            r += 1;
        }
        i += 1;
    }
    grid
};
