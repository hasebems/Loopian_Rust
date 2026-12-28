//  Created by Hasebe Masahiko on 2025/06/21
//  Copyright (c) 2025 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use crate::elapse::meter_map::AbsTick;
use crate::elapse::tickgen::CrntTick;
use rand_distr::{Distribution, Normal};

/// 本クラスは、PhraseLoop の next_tick を入力すると、その値を時間方向に散らす。
/// Arpeggio のとき和音の Tick をずらしたり、Tick をランダムにしたりするために使用する。
pub struct FloatingTick {
    just_crnt: CrntTick,             //   現在の小節とTickの情報が保持される
    next_real_tick: Option<AbsTick>, //   次に呼ばれる絶対 tick（None: まだ決まっていない）
    next_notational_tick: CrntTick,  //   次に呼ばれる譜面上の小節とTickの情報が保持される
    floating: bool,                  //   FloatingTick が有効かどうか
    normal_dist: Normal<f64>,
}
impl FloatingTick {
    pub const fn max_front_disperse() -> i32 {
        120 // Tick の前への最大散らし幅
    }
    pub const fn note_time_dispersed() -> f64 {
        // sec の散らし幅の標準偏差（テストでは、時点を比べられるように散らさない）
        if cfg!(test) { 0.0 } else { 0.005 }
    }

    pub fn new(floating: bool) -> Self {
        Self {
            just_crnt: CrntTick::default(),
            next_real_tick: None,
            next_notational_tick: CrntTick::default(),
            floating,
            normal_dist: Normal::new(0.0, Self::note_time_dispersed()).unwrap(),
        }
    }
    /// 現在の Tick と、Notational Tick を設定する。new で生成した後に呼び出す。
    pub fn set_crnt(&mut self, crnt_: &CrntTick, ntcrnt_: &CrntTick) {
        self.next_real_tick = Some(crnt_.tick);
        self.next_notational_tick = *ntcrnt_;
    }
    /// Floating を有効にする
    pub fn turnon_floating(&mut self) {
        self.floating = true;
    }
    /// Floating を無効にする
    pub fn turnoff_floating(&mut self) {
        self.floating = false;
    }
    pub fn _is_floating(&self) -> bool {
        self.floating
    }
    pub fn just_crnt(&self) -> &CrntTick {
        &self.just_crnt
    }
    /// 現実の Tick を Notational Tick に変換する。
    pub fn convert_to_notational(&mut self, crnt_: &CrntTick) -> CrntTick {
        self.just_crnt = *crnt_;
        match self.next_real_tick {
            Some(real) if real <= crnt_.tick => self.next_notational_tick,
            _ => *crnt_,
        }
    }
    /// Notational Tick を現実に鳴るべき Tick に変換する。
    /// next_ の tick（絶対 tick）も正しく入れておくこと
    pub fn convert_to_real(&mut self, next_: &CrntTick) -> Option<AbsTick> {
        self.next_notational_tick = *next_;
        if self.floating {
            let real = next_.tick + (-Self::max_front_disperse());
            self.next_real_tick = Some(real);
            Some(real)
        } else {
            self.next_real_tick = Some(next_.tick);
            None
        }
    }
    pub fn disperse_tick(&mut self, evt_tick: AbsTick, bpm: i16) -> AbsTick {
        let disperse_time = self.normal_dist.sample(&mut rand::rng());
        evt_tick + (disperse_time * (bpm as f64) * (480.0 / 60.0)) as i32 // 4分音符基準
    }
}
