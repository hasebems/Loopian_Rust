//  Created by Hasebe Masahiko on 2026/12/30.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use loopian_graphic_api::Resize;
use loopian_graphic_api::generative_view::GenerativeView;
use nannou::prelude::*;

//*******************************************************************
//      Screen Graphic
//*******************************************************************
/// 正方形のブロックを、グラフィックイコライザのように積み上げる。
/// 横軸はピアノの 88 鍵を COLS 列に分けたもの、縦軸は velocity の積算値（対数）
pub struct Block {
    downward: bool,           // 棒が上端から下へ伸びるか
    level: [f32; Self::COLS], // 列ごとの velocity の積算値
    prev_time: f32,
}
impl Block {
    const KEYS: usize = 88;
    const COLS: usize = 44; // タイルの横の数（KEYS 以下）。1列に KEYS / COLS 鍵が入る
    const LOWEST_NOTE: i32 = 21; // A0
    // 縦軸の範囲。画面の端が MIN_LEVEL、反対の端が MAX_LEVEL
    const MIN_LEVEL: f32 = 10.0;
    const MAX_LEVEL: f32 = 1000.0;
    const HALF_LIFE: f32 = 2.5; // 積算値が半分になる時間 [sec]
    const GAP_RATIO: f32 = 0.15; // ブロックの隙間の、タイルの幅に対する割合
    const GRAY: u8 = 96; // ブロックの明るさ

    pub fn new(direction: &str, crnt_time: f32) -> Self {
        Self {
            downward: direction == "d",
            level: [0.0; Self::COLS],
            prev_time: crnt_time,
        }
    }
    /// 積算値を、縦軸の中の位置（0.0-1.0）に換算する
    fn height_ratio(level: f32) -> f32 {
        if level <= Self::MIN_LEVEL {
            return 0.0;
        }
        let range = (Self::MAX_LEVEL / Self::MIN_LEVEL).log10();
        ((level / Self::MIN_LEVEL).log10() / range).min(1.0)
    }
    /// 縦に rows 枚のタイルがあるとき、各列で塗るタイルの枚数
    fn lit_tiles(&self, rows: usize) -> [usize; Self::COLS] {
        self.level
            .map(|lv| (Self::height_ratio(lv) * rows as f32).ceil() as usize)
    }
}
impl GenerativeView for Block {
    fn update_model(&mut self, crnt_time: f32, _rs: Resize) {
        let diff_time = (crnt_time - self.prev_time).max(0.0);
        self.prev_time = crnt_time;
        let decay = 0.5_f32.powf(diff_time / Self::HALF_LIFE);
        for lv in self.level.iter_mut() {
            *lv *= decay;
        }
    }
    /// Note Event
    fn note_on(&mut self, nt: i32, vel: i32, _pt: i32, _tm: f32) {
        let key = nt - Self::LOWEST_NOTE;
        if (0..Self::KEYS as i32).contains(&key) {
            let col = key as usize * Self::COLS / Self::KEYS;
            let lv = &mut self.level[col];
            *lv = (*lv + vel as f32).min(Self::MAX_LEVEL);
        }
    }
    fn disp(
        &self,
        draw: Draw,
        _crnt_time: f32, //  起動からの時間
        rs: Resize,
    ) {
        let w = rs.get_full_size_x();
        let h = rs.get_full_size_y();
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        // 棒の根元の y 座標と、伸びる向き
        let (base_y, dir) = if self.downward {
            (h / 2.0, -1.0)
        } else {
            (-h / 2.0, 1.0)
        };
        let tile = w / Self::COLS as f32;
        let rows = (h / tile).ceil() as usize;
        let block = tile * (1.0 - Self::GAP_RATIO);
        let color = Srgba::rgb_u8(Self::GRAY, Self::GRAY, Self::GRAY);
        // 塗るブロックだけを描く。隙間と残りの場所は、画面の背景のまま
        for (col, &lit) in self.lit_tiles(rows).iter().enumerate() {
            let x = -w / 2.0 + (col as f32 + 0.5) * tile;
            for row in 0..lit {
                draw.rect()
                    .x_y(x, base_y + dir * (row as f32 + 0.5) * tile)
                    .w_h(block, block)
                    .color(color);
            }
        }
    }
}

//*******************************************************************
//      Test
//*******************************************************************
#[cfg(test)]
mod tests {
    use super::*;

    /// graph.block は、velocity の積算値を対数の高さで表し、時間とともに下げる
    #[test]
    fn graph_block_level() {
        const ROWS: usize = 60;
        const COLS: usize = Block::COLS;
        let mut eq = Block::new("u", 0.0);
        assert_eq!(eq.lit_tiles(ROWS), [0; COLS]);

        // 88 鍵の両端は、左端と右端の列になる。範囲外の音は無視する
        for nt in [20, 21, 108, 109] {
            eq.note_on(nt, 100, 0, 0.0);
        }
        let tiles = eq.lit_tiles(ROWS);
        assert_eq!((tiles[0], tiles[COLS - 1]), (30, 30)); // 10-1000 の対数の真ん中
        assert!(tiles[1..COLS - 1].iter().all(|&x| x == 0));

        // 同じ列に入る隣の鍵も積算する。積算しても、上端で止まる
        eq.note_on(22, 100, 0, 0.0);
        assert!((31..ROWS).contains(&eq.lit_tiles(ROWS)[0]));
        for _ in 0..20 {
            eq.note_on(21, 100, 0, 0.0);
        }
        assert_eq!(eq.lit_tiles(ROWS)[0], ROWS);

        // 時間とともに下がり、最後は消える
        eq.update_model(2.5, Resize::default());
        assert!((1..ROWS).contains(&eq.lit_tiles(ROWS)[0]));
        eq.update_model(60.0, Resize::default());
        assert_eq!(eq.lit_tiles(ROWS), [0; COLS]);
    }
}
