//  Created by Hasebe Masahiko on 2026/11/28.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use crate::common::lpnlib::{DEFAULT_TICK_FOR_ONE_MEASURE, Meter};
use std::ops::{Add, Sub};

//*******************************************************************
//          Absolute Tick
//*******************************************************************
/// 再生開始（小節 0 の頭）からの通算 tick
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct AbsTick(i32);
impl AbsTick {
    pub const fn new(tick: i32) -> Self {
        Self(tick)
    }
}
impl Add<i32> for AbsTick {
    type Output = AbsTick;
    fn add(self, rhs: i32) -> AbsTick {
        AbsTick(self.0 + rhs)
    }
}
impl Sub for AbsTick {
    type Output = i32;
    fn sub(self, rhs: AbsTick) -> i32 {
        self.0 - rhs.0
    }
}

//*******************************************************************
//          Meter Map
//*******************************************************************
/// 拍子が変わった点の記録。拍子は小節頭でしか変わらないので、区間はきれいに分かれる
#[derive(Clone, Copy)]
struct MeterSeg {
    start_tick: AbsTick, // この拍子が始まった絶対 tick
    start_msr: i32,      // そのときの小節番号
    meter: Meter,
    tick_for_onemsr: i32,
    tick_for_beat: i32,
}
impl MeterSeg {
    fn new(start_tick: AbsTick, start_msr: i32, meter: Meter) -> Self {
        // DEFAULT_TICK_FOR_ONE_MEASURE を分母で割った値が 1拍の tick 数
        let tick_for_beat = DEFAULT_TICK_FOR_ONE_MEASURE / meter.1;
        Self {
            start_tick,
            start_msr,
            meter,
            tick_for_onemsr: tick_for_beat * meter.0,
            tick_for_beat,
        }
    }
    /// t がこの区間の何小節目（区間の頭から数えて）か
    fn msr_offset(&self, t: AbsTick) -> i32 {
        (t - self.start_tick).div_euclid(self.tick_for_onemsr)
    }
}

/// 絶対 tick と小節・拍の目盛り。演奏スレッドだけが持つ
pub struct MeterMap {
    segs: Vec<MeterSeg>, // start_tick の昇順。先頭は必ず tick 0 / 小節 0
}
impl MeterMap {
    pub fn new(meter: Meter) -> Self {
        Self {
            segs: vec![MeterSeg::new(AbsTick(0), 0, meter)],
        }
    }
    /// 一つの拍子だけの目盛りに作り直す（未再生時の拍子変更・小節の指定）
    pub fn reset(&mut self, meter: Meter) {
        *self = Self::new(meter);
    }
    /// 再生中の拍子変更。now より後の最初の小節頭から meter にする。
    /// それより後に入っていた予約は取り消す
    #[cfg(test)]
    pub fn reserve(&mut self, now: AbsTick, meter: Meter) {
        let msr = self.to_msr_tick(self.next_msr_top(now)).0;
        self.reserve_at_msr(msr, meter);
    }
    /// msr 小節目の頭から meter にする。それより後に入っていた予約は取り消す
    pub fn reserve_at_msr(&mut self, msr: i32, meter: Meter) {
        let top = self.msr_top(msr);
        self.segs.retain(|s| s.start_msr < msr);
        if self.segs.is_empty() {
            *self = Self::new(meter);
        } else if self.seg_at(top).meter != meter {
            self.segs.push(MeterSeg::new(top, msr, meter));
        }
    }
    /// (小節番号, 小節内 tick)
    pub fn to_msr_tick(&self, t: AbsTick) -> (i32, i32) {
        let seg = self.seg_at(t);
        let ofs = seg.msr_offset(t);
        (
            seg.start_msr + ofs,
            (t - seg.start_tick) - ofs * seg.tick_for_onemsr,
        )
    }
    /// 小節頭の絶対 tick
    pub fn msr_top(&self, msr: i32) -> AbsTick {
        let seg = self
            .segs
            .iter()
            .rev()
            .find(|s| s.start_msr <= msr)
            .unwrap_or(&self.segs[0]);
        seg.start_tick + (msr - seg.start_msr) * seg.tick_for_onemsr
    }
    /// t より後の最初の小節頭
    pub fn next_msr_top(&self, t: AbsTick) -> AbsTick {
        let seg = self.seg_at(t);
        // 区間の終わりは次の区間の頭（小節頭）なので、次の区間に入っても正しい
        seg.start_tick + (seg.msr_offset(t) + 1) * seg.tick_for_onemsr
    }
    /// t かそれより後の最初の小節頭（t が小節頭なら t）
    pub fn ceil_msr_top(&self, t: AbsTick) -> AbsTick {
        if self.to_msr_tick(t).1 == 0 {
            t
        } else {
            self.next_msr_top(t)
        }
    }
    /// t より後の最初の拍頭
    pub fn next_beat_top(&self, t: AbsTick) -> AbsTick {
        let seg = self.seg_at(t);
        // 1 小節は拍の整数倍なので、区間の頭からの拍の数え方は小節頭でずれない
        let beat = (t - seg.start_tick).div_euclid(seg.tick_for_beat);
        seg.start_tick + (beat + 1) * seg.tick_for_beat
    }
    pub fn meter_at(&self, t: AbsTick) -> Meter {
        self.seg_at(t).meter
    }
    /// after_msr より後で、最初に拍子が変わる小節（予約）
    pub fn next_change_msr(&self, after_msr: i32) -> Option<i32> {
        self.segs
            .iter()
            .find(|s| s.start_msr > after_msr)
            .map(|s| s.start_msr)
    }
    /// 予約を含めて、最後に入っている拍子
    pub fn latest_meter(&self) -> Meter {
        self.segs[self.segs.len() - 1].meter
    }
    /// 予約を含めて、最後に入っている拍子の (1 小節, 1 拍) の tick 数
    pub fn latest_beat_tick(&self) -> (i32, i32) {
        let seg = &self.segs[self.segs.len() - 1];
        (seg.tick_for_onemsr, seg.tick_for_beat)
    }
    /// t を含む区間。t が先頭より前なら先頭の区間
    fn seg_at(&self, t: AbsTick) -> &MeterSeg {
        self.segs
            .iter()
            .rev()
            .find(|s| s.start_tick <= t)
            .unwrap_or(&self.segs[0])
    }
}
