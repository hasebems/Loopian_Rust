//  Created by Hasebe Masahiko on 2023/01/30.
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::meter_map::{AbsTick, MeterMap};
use crate::common::lpnlib::{
    BeatPos, DEFAULT_BPM, DEFAULT_TICK_FOR_ONE_MEASURE, DEFAULT_TICK_FOR_QUARTER, Meter, NO_DATA,
};
use std::time::{Duration, Instant};

//*******************************************************************
//          Current Tick Struct
//*******************************************************************
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CrntTick {
    pub tick: AbsTick, // 現在の絶対 tick（elastic 適用後）
    // 以下は小節単位の処理のための値
    pub msr: i32,
    pub tick_in_msr: i32,
    pub tick_for_onemsr: i32,
    pub imaginary_tick: Option<AbsTick>, // Fermata の時に floating な Elapse だけが使う tick
}
impl Default for CrntTick {
    fn default() -> Self {
        Self {
            tick: AbsTick::new(0),
            msr: 0,
            tick_in_msr: 0,
            tick_for_onemsr: DEFAULT_TICK_FOR_ONE_MEASURE,
            imaginary_tick: None,
        }
    }
}
impl CrntTick {
    pub fn new() -> Self {
        Self {
            msr: NO_DATA, // not during_play
            tick_in_msr: 0,
            tick_for_onemsr: DEFAULT_TICK_FOR_ONE_MEASURE,
            ..Default::default()
        }
    }
    pub fn reset(tick_for_onemsr: i32) -> Self {
        Self {
            msr: NO_DATA, // not during_play
            tick_in_msr: 0,
            tick_for_onemsr,
            ..Default::default()
        }
    }
}

//*******************************************************************
//          Tick Generator Struct
//*******************************************************************
struct ElasticParameter {
    els_type: i16, // 0: Flat, 1: Ballade, 2: Swing
    depth: f64,    // 0-1, 0: no effect, 1: max effect
}
#[allow(dead_code)]
pub enum RitType {
    Linear,
    LinearPrecise,
    Sigmoid,
    Control,
}
/// テンポの変化を起こす位置。拍子は後から変わることがあるので、使うときに絶対 tick にする
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TempoPos {
    MsrBeat(i32, BeatPos), // 小節番号と、その中の拍
    Tick(AbsTick),
}
impl TempoPos {
    pub fn msr_top(msr: i32) -> Self {
        Self::MsrBeat(msr, BeatPos::TOP)
    }
    fn tick(&self, map: &MeterMap) -> AbsTick {
        match self {
            Self::MsrBeat(msr, bp) => {
                let top = map.msr_top(*msr);
                top + bp.tick_in_msr(DEFAULT_TICK_FOR_ONE_MEASURE / map.meter_at(top).1)
            }
            Self::Tick(t) => *t,
        }
    }
}
/// rit. のあと、または指定の位置で、どうするか
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RitEnd {
    Atmp,
    Bpm(i16),
    Wait,                        // fermata。resume を待つ
    Hold(Duration, Option<i16>), // fermata。時間がたったら（指定のテンポで）続ける
}
/// rit. の指定
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RitSpec {
    pub ratio: i32,
    pub start: TempoPos,
    pub bar: i32, // これから rit.する小節数, 0: 次の小節まで、1: 次の次の小節まで
    pub to: Option<BeatPos>, // 最後の小節の、rit. が終わる拍（None: 小節の終わりまで）
    pub after: RitEnd,
}
/// 予約した、テンポの変化
#[derive(Clone, Copy, PartialEq, Debug)]
enum TempoChange {
    Bpm(i16),
    Wait,
    Hold(Duration),
    Rit(RitSpec),
}
impl TempoChange {
    /// 同じ位置にあるときの順番。新しいテンポにしてから止まり、続けるときに rit. を始める
    fn order(&self) -> i32 {
        match self {
            Self::Bpm(_) => 0,
            Self::Wait | Self::Hold(_) => 1,
            Self::Rit(_) => 2,
        }
    }
}
#[derive(Clone, Copy)]
struct TempoEvent {
    pos: TempoPos,
    change: TempoChange,
    quantized: bool, // 位置を指定せずに手で入力した rit.（一つだけ予約する）
}
/// 進行中の rit.
#[derive(Clone, Copy)]
struct RunningRit {
    start_msr: i32,
    end: TempoPos,
    end_msr: i32, // rit. が終わったあとの最初の小節頭。拍子はここまで変えない
    after: RitEnd,
}

pub struct TickGen {
    bpm: i16,
    meter: Meter,
    tick_for_onemsr: i32, // meter によって決まる１小節の tick 数
    tick_for_beat: i32,   // 1拍の tick 数
    origin_time: Instant, // start 時の絶対時間
    meter_map: MeterMap,  // 絶対 tick と小節・拍の目盛り
    base_tick: AbsTick,   // tick 計測の基準点（小節頭よりのりしろ分前）
    tick_from_base: f64,  // base_tick からの経過 tick 数（elastic 適用前）
    crnt_tick: AbsTick,   // 現在の絶対 tick（elastic 適用後）
    crnt_msr: i32,        // 小節番号（最初の小節からイベントを出すため、-1初期化)
    start_msr: i32,       // 鳴らし始める小節（start で決める）
    start_top: AbsTick,   // その小節の頭（その前は開始ののりしろ）
    crnt_tick_inmsr: i32, // 現在の小節内の tick 数
    crnt_time: Instant,   // 現在の時刻
    bpm_rate: f64,        // bpm 変化率 (1.0=変化なし、0.5=1/2、2.0=2倍)
    elastic_param: ElasticParameter,

    events: Vec<TempoEvent>, // これから起きる、テンポの変化
    rit: Option<RunningRit>,
    ritgen: Box<dyn Rit>,

    during_fermata: bool, // fermata で止まっている状態
    fermata_tps: i32,
    fermata_start_time: Instant,
    fermata_tick_inmsr: i32,
    hold: Option<(Instant, Duration)>, // 時間を決めた fermata で止まっている（始めた時刻と長さ）
    meter_changed: bool,               // 今の小節頭で拍子が変わった
}
impl TickGen {
    pub fn new(tp: RitType) -> Self {
        let rit: Box<dyn Rit> = match tp {
            RitType::Linear => Box::new(RitLinear::new()),
            RitType::LinearPrecise => Box::new(RitLinearPrecise::new()),
            RitType::Sigmoid => Box::new(RitSigmoid::new()),
            RitType::Control => Box::new(RitCtrl::new()),
        };
        Self {
            bpm: DEFAULT_BPM,
            meter: Meter(4, 4),
            tick_for_onemsr: DEFAULT_TICK_FOR_ONE_MEASURE,
            tick_for_beat: DEFAULT_TICK_FOR_ONE_MEASURE / 4,
            origin_time: Instant::now(),
            meter_map: MeterMap::new(Meter(4, 4)),
            base_tick: AbsTick::new(0),
            tick_from_base: 0.0,
            crnt_tick: AbsTick::new(0),
            bpm_rate: 1.0,
            elastic_param: ElasticParameter {
                els_type: 0,
                depth: 0.0,
            },
            crnt_msr: -1,
            start_msr: 0,
            start_top: AbsTick::new(0),
            crnt_tick_inmsr: 0,
            crnt_time: Instant::now(),
            events: Vec::new(),
            rit: None,
            ritgen: rit,
            during_fermata: false,
            fermata_tps: 0,
            fermata_start_time: Instant::now(),
            fermata_tick_inmsr: 0,
            hold: None,
            meter_changed: false,
        }
    }
    /// 再生中の拍子変更。now より後の最初の小節頭から反映する（change_meter_at_msrtop() で）
    /// at_msr: それより後の小節の頭から変えるとき、その小節
    /// rit. の途中では拍子を変えない。rit. の途中の小節頭からの変更は、rit. が終わる小節頭まで延期する
    pub fn reserve_meter(&mut self, meter: Meter, at_msr: Option<i32>) {
        let next_msr = self
            .meter_map
            .to_msr_tick(self.meter_map.next_msr_top(self.crnt_tick))
            .0;
        let msr = at_msr.map_or(next_msr, |m| m.max(next_msr));
        if let Some(end) = self.rit_end_over(msr) {
            println!(">>>Meter change is postponed to the end of rit.: Msr {end}");
            self.meter_map.reserve_at_msr(end, meter);
        } else {
            self.meter_map.reserve_at_msr(msr, meter);
        }
    }
    /// msr 小節目の頭が（進行中か予約した）rit. の途中なら、その rit. が終わったあとの最初の小節
    fn rit_end_over(&self, msr: i32) -> Option<i32> {
        let running = self.rit.map(|r| (r.start_msr, r.end_msr));
        let reserved = self.events.iter().filter_map(|e| match &e.change {
            TempoChange::Rit(spec) => {
                let start = self.msr_of(e.pos);
                Some((start, start + spec.bar + 1))
            }
            _ => None,
        });
        running
            .into_iter()
            .chain(reserved)
            .find(|(start, end)| *start < msr && msr < *end)
            .map(|(_, end)| end)
    }
    fn msr_of(&self, pos: TempoPos) -> i32 {
        match pos {
            TempoPos::MsrBeat(msr, _) => msr,
            TempoPos::Tick(t) => self.meter_map.to_msr_tick(t).0,
        }
    }
    /// 未再生時の拍子変更。すぐに反映する
    pub fn set_meter(&mut self, meter: Meter) {
        self.meter_map.reset(meter);
        self.change_beat_event(meter);
    }
    /// 小節頭で呼ぶ。この小節から拍子が変わっていれば true を返す
    pub fn change_meter_at_msrtop(&mut self) -> bool {
        std::mem::take(&mut self.meter_changed)
    }
    /// 小節頭で、MeterMap の拍子がこの小節から変わっていれば反映する
    /// resume を待つ fermata では反映しない（fermata を優先する。止めて再生し直したときに反映される）
    fn follow_meter_map(&mut self) {
        let meter = self.meter_map.meter_at(self.crnt_tick);
        if meter == self.meter || self.rit.is_some() || self.during_fermata {
            return;
        }
        let waits = self.hold.is_none()
            && self.events.iter().any(|e| {
                e.change == TempoChange::Wait && e.pos.tick(&self.meter_map) <= self.crnt_tick
            });
        if !waits {
            self.change_beat_event(meter);
            self.meter_changed = true;
        }
    }
    fn change_beat_event(&mut self, meter: Meter) {
        self.rit = None;
        self.during_fermata = false;
        // rit. / fermata を打ち切ったときに、その開始点に戻らないよう、今の小節頭に置き直す
        self.base_tick = self.meter_map.msr_top(self.crnt_msr);
        self.tick_from_base = 0.0;
        self.meter = meter;
        // DEFAULT_TICK_FOR_ONE_MEASURE を分母で割った値が 1拍の tick 数で正しい！
        self.tick_for_beat = DEFAULT_TICK_FOR_ONE_MEASURE / self.meter.1;
        self.tick_for_onemsr = self.tick_for_beat * self.meter.0;
        self.change_elastic_param(
            self.elastic_param.els_type,
            (self.elastic_param.depth * 10.0) as i16,
        );
    }
    //---------------------------------------------------------------
    //      テンポの変化の予約（再生中に呼ぶ）
    //---------------------------------------------------------------
    /// 次の小節
    pub fn next_msr(&self) -> i32 {
        self.crnt_msr.max(0) + 1
    }
    /// pos からテンポを変える
    pub fn reserve_bpm(&mut self, pos: TempoPos, bpm: i16) {
        self.reserve(pos, TempoChange::Bpm(bpm), false);
    }
    /// pos で止める。hold が None なら、次の resume まで止まる
    pub fn reserve_fermata(&mut self, pos: TempoPos, hold: Option<Duration>) {
        let change = hold.map_or(TempoChange::Wait, TempoChange::Hold);
        self.reserve(pos, change, false);
    }
    fn reserve(&mut self, pos: TempoPos, change: TempoChange, quantized: bool) {
        // 同じ位置に入れ直したら、新しい方だけにする
        self.events.retain(|e| {
            !(e.pos == pos && e.change.order() == change.order()) && !(quantized && e.quantized)
        });
        self.events.push(TempoEvent {
            pos,
            change,
            quantized,
        });
    }
    /// 時点に達した予約を実行する。rit. や fermata の間は、終わるまで待たせる
    /// reached: 今終わった rit. の、最後のテンポ。続く rit. は、このテンポから始める
    fn do_events(&mut self, mut reached: Option<i16>, time: Instant) {
        while self.rit.is_none() && self.hold.is_none() && !self.during_fermata {
            let next = self
                .events
                .iter()
                .enumerate()
                .map(|(i, e)| ((e.pos.tick(&self.meter_map), e.change.order(), i), i))
                .filter(|((tick, ..), _)| *tick <= self.crnt_tick)
                .min_by_key(|(key, _)| *key);
            let Some((_, i)) = next else {
                return;
            };
            match self.events.remove(i).change {
                TempoChange::Bpm(bpm) => {
                    self.bpm = bpm;
                    reached = None;
                }
                TempoChange::Wait => self.start_fermata(),
                TempoChange::Hold(len) => self.hold = Some((time, len)),
                TempoChange::Rit(spec) => self.start_rit(spec, reached, time),
            }
        }
    }
    /// type: 0: Flat, 1: Ballade, 2: Swing
    /// depth: 0-10, 0: no effect, 10: max effect
    pub fn change_elastic_param(&mut self, els_type: i16, depth: i16) {
        self.elastic_param.els_type = els_type;
        self.elastic_param.depth = (depth as f64 / 10.0).clamp(0.0, 1.0);
    }
    /// 再生を始める。鳴らし始める小節 S の頭の margin tick 前から時刻を進める
    /// S は、play は 1、resume は止めた小節（0 小節目なら 1）。margin は 1 小節までに収める
    pub fn start(&mut self, time: Instant, bpm: i16, resume: bool, margin: i32) {
        // fermata で待っていた予約は、再開したあとに実行する
        if !(resume && self.during_fermata) {
            self.events.clear();
        }
        self.rit = None;
        self.hold = None;
        self.meter_changed = false;
        self.during_fermata = false;
        self.origin_time = time;
        self.crnt_time = time;
        self.bpm = bpm;
        self.fermata_tps = 0;
        self.fermata_tick_inmsr = 0;
        let start_msr = if resume {
            // 開始ののりしろの間に止めたときは、そのとき鳴らし始めるはずだった小節
            self.crnt_msr.max(self.start_msr).max(1)
        } else {
            1
        };
        // 予約されていた拍子変更は、ここで反映する（resume でも、再開した小節から新しい拍子）
        let latest = self.meter_map.latest_meter();
        self.meter_map.reset(latest);
        if latest != self.meter {
            self.change_beat_event(latest);
        }
        self.start_msr = start_msr;
        self.start_top = self.meter_map.msr_top(start_msr);
        let prev_top = self.meter_map.msr_top(start_msr - 1);
        self.base_tick = self.start_top + (-margin.clamp(0, self.start_top - prev_top));
        self.tick_from_base = 0.0;
        self.crnt_tick = self.base_tick; // 最初の gen_tick までの間も、のりしろの間とする
    }
    /// start で決めた、時刻を進め始める tick（鳴らし始める小節の頭 − 開始ののりしろ）
    pub fn start_tick(&self) -> AbsTick {
        self.base_tick
    }
    /// 開始ののりしろの間か（鳴らし始める小節の頭の前）
    pub fn in_start_margin(&self) -> bool {
        self.crnt_tick < self.start_top
    }
    /// 鳴らし始める小節
    pub fn start_msr(&self) -> i32 {
        self.start_msr
    }
    /// 再生を止めたときに呼ぶ。rit. と、テンポの変化の予約をすべてクリアする
    pub fn stop(&mut self) {
        self.events.clear();
        self.rit = None;
        self.hold = None;
    }
    /// 再生中に Tick を進める
    /// @return (new_msr, new_beat, beat_num)
    pub fn gen_tick(&mut self, crnt_time: Instant) -> (bool, bool, i32) {
        let former_msr = self.crnt_msr;
        let former_tick = self.crnt_tick_inmsr;
        let mut last_time = self.crnt_time;
        self.crnt_time = crnt_time;
        if let Some((start, len)) = self.hold
            && crnt_time >= start + len
        {
            // 時間を決めた fermata の終わり。ここから進める
            self.hold = None;
            last_time = start + len;
            self.do_events(None, last_time);
        }
        let mut reached = None;
        if self.rit.is_some() {
            reached = self.gen_rit();
        } else if self.during_fermata {
            let diff = self.crnt_time - self.fermata_start_time;
            self.fermata_tick_inmsr = ((self.fermata_tps as f32) * diff.as_secs_f32()) as i32;
            // tick_for_beat * self.bpm as f32 * diff.as_secs_f32() / 60.0;
        } else if self.hold.is_none() {
            // same bpm
            self.tick_from_base += self.calc_diff_tick(last_time);
            let raw_tick = self.base_tick + self.tick_from_base as i32;
            self.crnt_msr = self.meter_map.to_msr_tick(raw_tick).0;
            let raw_tick_inmsr = (self.base_tick - self.meter_map.msr_top(self.crnt_msr)) as f64
                + self.tick_from_base;
            // 小節番号は切り捨てで決まるが、小節内 tick は四捨五入（と elastic）で出すので、
            // 小節の終わりで小節の長さに届くことがある。届くと絶対 tick が次の小節頭になり、
            // 小節番号と食い違うので、小節の中に収める。
            // swing は拍の頭を前の拍に含めるので、小節頭の直後に −1 になることがある。
            // そのままだと絶対 tick が前の小節に戻るので、0 以上にも収める
            let top = self.meter_map.msr_top(self.crnt_msr);
            let len = self.meter_map.msr_top(self.crnt_msr + 1) - top;
            self.crnt_tick_inmsr = self
                .covert_to_elastic_tick(raw_tick_inmsr)
                .clamp(0, len - 1);
            self.crnt_tick = top + self.crnt_tick_inmsr;
        }

        // Generate Event
        let new_msr = self.crnt_msr != former_msr;
        if new_msr {
            self.follow_meter_map();
        }
        self.do_events(reached, self.crnt_time);
        let beat_num = self.crnt_tick_inmsr / self.tick_for_beat;
        let new_beat = if new_msr {
            true
        } else {
            beat_num != former_tick / self.tick_for_beat
        };
        (new_msr, new_beat, beat_num)
    }
    pub fn get_crnt_tick(&self) -> CrntTick {
        let msr = if self.crnt_msr < 0 { 0 } else { self.crnt_msr }; // 0以上の値にする
        if self.during_fermata {
            CrntTick {
                tick: self.crnt_tick,
                msr,
                tick_in_msr: self.crnt_tick_inmsr,
                tick_for_onemsr: self.tick_for_onemsr,
                // fermata は小節の中で止まるので、次の小節頭には届かせない
                // （次の小節以降のイベントは fermata の間は起きない）
                imaginary_tick: Some(
                    self.crnt_tick + self.fermata_tick_inmsr.min(self.tick_for_onemsr - 1),
                ),
            }
        } else {
            CrntTick {
                imaginary_tick: self.hold_tick(),
                tick: self.crnt_tick,
                msr,
                tick_in_msr: self.crnt_tick_inmsr,
                tick_for_onemsr: self.tick_for_onemsr,
            }
        }
    }
    /// 時間を決めた fermata の間の imaginary tick。
    /// 止まった拍の音は散らしで少し遅れることがあるので、それが鳴る分だけ進める。
    /// 鳴っている音は、続けるまで伸ばしておく
    fn hold_tick(&self) -> Option<AbsTick> {
        const MAX_DELAY: f64 = 0.03; // 散らしの標準偏差は 5ms
        self.hold.map(|(start, _)| {
            let sec = (self.crnt_time - start).as_secs_f64().min(MAX_DELAY);
            self.crnt_tick + (self.tick_for_beat as f64 * self.bpm as f64 * sec / 60.0) as i32
        })
    }
    pub fn set_crnt_msr(&mut self, msr: i32) {
        self.events.clear();
        self.rit = None;
        self.hold = None;
        self.during_fermata = false;
        self.origin_time = Instant::now();
        self.crnt_time = Instant::now();
        self.crnt_msr = msr;
        self.start_msr = msr;
        self.base_tick = self.meter_map.msr_top(msr);
        self.start_top = self.base_tick;
        self.tick_from_base = 0.0;
        self.crnt_tick = self.base_tick;
        self.crnt_tick_inmsr = 0;
    }
    pub fn get_tick(&self) -> (i32, i32, i32, i32) {
        (
            self.crnt_msr,                                   // measure
            (self.crnt_tick_inmsr / self.tick_for_beat) + 1, // beat(1,2,3...)
            self.crnt_tick_inmsr % self.tick_for_beat,       // tick
            self.tick_for_onemsr / self.tick_for_beat,
        )
    }
    pub fn get_beat_tick(&self) -> (i32, i32) {
        (self.tick_for_onemsr, self.tick_for_beat)
    }
    pub fn get_bpm(&self) -> i16 {
        self.bpm
    }
    pub fn get_bpm_rate(&self) -> i16 {
        (self.bpm_rate * 100.0).round() as i16
    }
    pub fn get_real_bpm(&self) -> i16 {
        if self.rit.is_some() {
            self.ritgen.get_real_bpm()
        } else {
            self.bpm
        }
    }
    pub fn get_meter(&self) -> Meter {
        self.meter
    }
    pub fn meter_map(&self) -> &MeterMap {
        &self.meter_map
    }
    pub fn get_origin_time(&self) -> Instant {
        self.origin_time
    }
    pub fn set_relative_tempo(&mut self, ratio: i16) {
        // ratio: -90 to +90[%]
        let br = 1.0 + (ratio as f64) / 100.0;
        if br != self.bpm_rate {
            println!(">>> Set Relative Tempo: {}%", br * 100.0);
            self.bpm_rate = br;
        }
    }
    // 直前の gen_tick 呼び出しからの経過 tick 数(float)を計算する
    fn calc_diff_tick(&self, last_time: Instant) -> f64 {
        let crnt_bpm = (self.bpm as f64) * self.bpm_rate;
        let diff = (self.crnt_time - last_time).as_secs_f64();
        ((self.tick_for_beat as f64) * crnt_bpm * diff) / 60.0
    }
    fn covert_to_elastic_tick(&self, raw_tick_inmsr: f64) -> i32 {
        if self.elastic_param.depth > 0.0 {
            match self.elastic_param.els_type {
                1 => self.ballade_tick(raw_tick_inmsr),
                // swing は 1拍が4分音符の拍子（x/4）のときだけ効く
                2 if self.tick_for_beat == DEFAULT_TICK_FOR_QUARTER => {
                    self.swing_tick(raw_tick_inmsr)
                }
                _ => raw_tick_inmsr.round() as i32,
            }
        } else {
            raw_tick_inmsr.round() as i32
        }
    }
    /// (0,0), (0.5,0.5), (1,1) を通る３次関数で、depth に応じて1/4の点が下に移動する関数
    fn ballade_tick(&self, raw_tick_inmsr: f64) -> i32 {
        let x = raw_tick_inmsr / self.tick_for_onemsr as f64;
        let coef = 2.0 * self.elastic_param.depth / 3.0;
        let y = x - coef * x * (x - 0.5) * (x - 1.0);
        (y * self.tick_for_onemsr as f64).round() as i32
    }
    /// 拍の頭と拍の頭から半拍の位置を中心に、depth に応じて下に移動する関数
    /// 1拍 = 480 tick（x/4）のときだけ呼ばれる
    fn swing_tick(&self, raw_tick_inmsr: f64) -> i32 {
        let clamped_tick = raw_tick_inmsr - 1.0; // 拍の頭は前の拍に含める
        let depth = self.elastic_param.depth;
        let tick_in_beat = clamped_tick % 480.0;
        let past_tick = clamped_tick - tick_in_beat;
        let rate = (depth + 0.9).clamp(1.0, 1.9);
        if tick_in_beat < 240.0 {
            (tick_in_beat * (2.0 - rate) + past_tick).round() as i32
        } else {
            (tick_in_beat * rate - 480.0 * (rate - 1.0) + past_tick).round() as i32
        }
    }
    /// 位置を指定しない rit.。今の次の拍から始める
    /// rit. 中・fermata 中なら、それが終わったところから続ける（一つだけ。後から来た方で置き換える）
    /// @return rit. が終わったあとの最初の小節（続きのときは今の rit. が終わる小節を足した見込み）
    pub fn prepare_rit(&mut self, ratio: i32, bar: i32, after: RitEnd) -> i32 {
        let start = if self.is_rit_chained() {
            println!(">>>Rit. is reserved after the current rit.");
            match self.rit {
                Some(rit) => rit.end,
                None if self.hold.is_some() => TempoPos::Tick(self.crnt_tick),
                None => TempoPos::msr_top(self.crnt_msr),
            }
        } else {
            self.next_beat()
        };
        self.put_rit(
            RitSpec {
                ratio,
                start,
                bar,
                to: None,
                after,
            },
            true,
        )
    }
    /// 始まる位置を指定した rit.
    /// @return rit. が終わったあとの最初の小節
    pub fn reserve_rit(&mut self, spec: RitSpec) -> i32 {
        self.put_rit(spec, false)
    }
    fn put_rit(&mut self, spec: RitSpec, quantized: bool) -> i32 {
        let start_msr = self.msr_of(spec.start);
        let end_msr = start_msr + spec.bar + 1;
        // 続きの rit. が拍子変更に重なるかは、始めるときに見る
        if !self.is_rit_chained() {
            self.postpone_meter(start_msr, end_msr);
        }
        self.reserve(spec.start, TempoChange::Rit(spec), quantized);
        end_msr
    }
    pub fn is_fermata(&self) -> bool {
        self.during_fermata
    }
    /// 今 rit. を入力すると、続きの rit. として予約されるか
    pub fn is_rit_chained(&self) -> bool {
        self.rit.is_some() || self.during_fermata || self.hold.is_some()
    }
    /// rit. がかかる範囲に拍子変更の予約があれば、rit. が終わったあとの小節頭まで延期する
    fn postpone_meter(&mut self, start_msr: i32, end_msr: i32) {
        if let Some(chg) = self.meter_map.next_change_msr(start_msr)
            && chg < end_msr
        {
            println!(">>>Meter change is postponed to the end of rit.: Msr {end_msr}");
            let meter = self.meter_map.latest_meter();
            // rit. を始めるときの拍子で予約し直して元の予約を取り消してから、rit. の終わりに移す
            let crnt = self.meter_map.meter_at(self.meter_map.msr_top(start_msr));
            self.meter_map.reserve_at_msr(chg, crnt);
            self.meter_map.reserve_at_msr(end_msr, meter);
        }
    }
    /// 今の拍の次の拍
    fn next_beat(&self) -> TempoPos {
        let crnt = self.get_crnt_tick();
        let beat = crnt.tick_in_msr / self.tick_for_beat + 1;
        if beat * self.tick_for_beat >= crnt.tick_for_onemsr {
            TempoPos::msr_top(crnt.msr + 1)
        } else {
            TempoPos::MsrBeat(crnt.msr, BeatPos::beat(beat as i16 + 1))
        }
    }
    // rit. 開始
    // reached: 前の rit. に続けて始めるとき、そこで到達したテンポ
    fn start_rit(&mut self, spec: RitSpec, reached: Option<i16>, start_time: Instant) {
        let start_msr = self.crnt_msr;
        // 前の rit. などに待たされて、始まる小節が後ろにずれたときは、小節数を保つ。
        // 終わる拍を指定したものは、その位置を変えない
        let end = match spec.to {
            Some(bp) => TempoPos::MsrBeat(self.msr_of(spec.start) + spec.bar, bp),
            None => TempoPos::msr_top(start_msr + spec.bar + 1),
        };
        let end_tick = end.tick(&self.meter_map);
        let total_tick = end_tick - self.crnt_tick;
        let after = match spec.after {
            RitEnd::Atmp => RitEnd::Bpm(self.bpm),
            RitEnd::Hold(len, None) => RitEnd::Hold(len, Some(self.bpm)),
            other => other,
        };
        if total_tick <= 0 {
            println!(">>>Rit. is ignored: already passed");
            self.finish_rit(after, start_time);
            return;
        }
        let end_msr = self
            .meter_map
            .to_msr_tick(self.meter_map.ceil_msr_top(end_tick))
            .0;
        self.postpone_meter(start_msr, end_msr);
        let bpm = reached.filter(|r| *r > 0).unwrap_or(self.bpm);
        self.ritgen.set_rit(
            bpm as f32,
            start_time,
            self.crnt_tick_inmsr,
            RitPrm {
                ratio: spec.ratio,
                total_tick,
                tick_for_onemsr: self.tick_for_onemsr,
                tick_for_beat: self.tick_for_beat,
            },
        );
        self.rit = Some(RunningRit {
            start_msr,
            end,
            end_msr,
            after,
        });
        // rit. 中の tick は、rit. を始めた小節の頭からの積算で表す
        self.base_tick = self.meter_map.msr_top(self.crnt_msr);
        self.tick_from_base = 0.0;
    }
    /// @return rit. が終わったとき、到達したテンポ
    fn gen_rit(&mut self) -> Option<i16> {
        let rit = self.rit?;
        let (addup_tick, _cross_barline, rit_end) = self.ritgen.calc_tick_rit(self.crnt_time);
        let end_tick = rit.end.tick(&self.meter_map);
        self.crnt_tick = (self.base_tick + addup_tick).min(end_tick);
        (self.crnt_msr, self.crnt_tick_inmsr) = self.meter_map.to_msr_tick(self.crnt_tick);
        // 終わる位置に着いたら、rit. の計算によらず終える
        if !rit_end && self.crnt_tick < end_tick {
            return None;
        }
        let reached = self.ritgen.get_real_bpm();
        self.rit = None;
        self.base_tick = self.meter_map.msr_top(self.crnt_msr);
        self.tick_from_base = self.raw_tick_inmsr(self.crnt_tick_inmsr);
        self.finish_rit(rit.after, self.crnt_time);
        Some(reached)
    }
    /// rit. のあとのテンポにする
    fn finish_rit(&mut self, after: RitEnd, time: Instant) {
        match after {
            RitEnd::Atmp => (), // start_rit() で Bpm にしてある
            RitEnd::Bpm(bpm) => self.bpm = bpm,
            RitEnd::Wait => self.start_fermata(),
            RitEnd::Hold(len, bpm) => {
                self.bpm = bpm.unwrap_or(self.bpm);
                self.hold = Some((time, len));
            }
        }
    }
    /// elastic をかけると小節内 tick が tick になる、かける前の値（elastic は単調に増える）
    fn raw_tick_inmsr(&self, tick: i32) -> f64 {
        let (mut lo, mut hi) = (0, self.tick_for_onemsr);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.covert_to_elastic_tick(mid as f64) >= tick {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo as f64
    }
    fn start_fermata(&mut self) {
        self.bpm = 0;
        self.crnt_tick_inmsr = 0;
        self.crnt_tick = self.meter_map.msr_top(self.crnt_msr);
        self.during_fermata = true;
        self.fermata_tps = 60; // fermata での音符の伸びを設定
        self.fermata_start_time = self.crnt_time;
        self.fermata_tick_inmsr = 0;
        println!(
            ">>>Fermata Start: tps:{}, bpm:{}",
            self.fermata_tps,
            self.get_real_bpm()
        );
    }
}

//*******************************************************************
//          Rit. Trait (Super Class)
//*******************************************************************
#[derive(Clone, Copy, PartialEq, Default)]
pub struct RitPrm {
    ratio: i32, // 継承によって自由な単位とする。通常は 0-100 の間で rit. の遅くなる度合いを調整する
    total_tick: i32, // rit. を始めてから終わるまでの tick 数
    tick_for_onemsr: i32, // 1小節の tick 数
    tick_for_beat: i32, // 1拍の tick 数
}
pub trait Rit {
    // rit 開始時に呼ばれる
    fn set_rit(
        &mut self,
        bpm: f32,            // rit.開始時のテンポ
        start_time: Instant, // rit.開始時の時間
        start_tick: i32,     // rit.開始時のtick
        prm: RitPrm,         // rit.のパラメータ
    );

    // rit 中、定期的に呼ぶ
    fn calc_tick_rit(
        &mut self,
        crnt_time: Instant, // 現在の時間
    ) -> (i32, bool, bool); // (経過tick, true/false: 小節を超えたか？, true/false: rit終了したか)
    // 2小節以上のrit.の場合、経過tickはrit開始小節からの累積tick

    //  現在の bpm を得る
    fn get_real_bpm(&self) -> i16; // 現在のテンポ
    #[allow(dead_code)]
    fn get_real_tps(&self) -> i32; // 現在の TPS
}

//*******************************************************************
//          Rit. Linear Struct
//*******************************************************************
pub struct RitLinear {
    bpm2tps: f32,
    original_bpm: f32,
    start_time: Instant,
    start_tick: i32,
    tick_for_onemsr: i32,
    delta_bpm: i16,     // realtime に rit. で減るテンポ（微分値）
    delta_tps: f32, // Tick per sec: tick の時間あたりの変化量、bpm 変化量を８倍した値(四分音符が一拍のとき)
    end_tick: i32,  // rit. が終わる tick（rit. を始めた小節の頭から）
    rit_bar_count: i32, // 小節頭で inc.
    last_addup_tick: i32,
    last_addup_time: Instant,
    t0_time: f32,       // tempo=0 到達時間
    t0_addup_tick: i32, // tempo=0 到達時の積算tick
}

impl Rit for RitLinear {
    //==== rit. ======================
    // ratio  0:   tempo 停止
    //        50:  1secで tempo を 50%(1/2)
    //        100: 何もしない
    fn set_rit(
        &mut self,
        bpm: f32,
        start_time: Instant,
        start_tick: i32,
        prm: RitPrm, // rit.のパラメータ
    ) {
        self.bpm2tps = prm.tick_for_beat as f32 / 60.0;
        self.start_time = start_time;
        self.start_tick = start_tick;
        self.tick_for_onemsr = prm.tick_for_onemsr;
        self.original_bpm = bpm;
        self.delta_tps = ((100.0 - prm.ratio as f32) / 100.0) * self.bpm2tps * bpm;
        self.t0_time = bpm * self.bpm2tps / self.delta_tps; // tempo0 time
        self.t0_addup_tick = ((self.delta_tps / 2.0) * self.t0_time * self.t0_time) as i32;
        self.end_tick = start_tick + prm.total_tick;
        self.rit_bar_count = 0;
    }
    fn calc_tick_rit(&mut self, crnt_time: Instant) -> (i32, bool, bool) {
        let tick_from_rit_starts = self.calc_addup_tick_rit(crnt_time) + self.start_tick;
        if self.end_tick < tick_from_rit_starts {
            // stop rit.
            self.delta_bpm = 0;
            (tick_from_rit_starts, true, true)
        } else {
            let r_msr = tick_from_rit_starts / self.tick_for_onemsr;
            let mut cross_barline = false;
            if r_msr > self.rit_bar_count {
                // 小節線を超えたとき
                self.rit_bar_count += 1;
                cross_barline = true;
            }
            (tick_from_rit_starts, cross_barline, false)
        }
    }
    fn get_real_bpm(&self) -> i16 {
        self.original_bpm as i16 - self.delta_bpm
    }
    fn get_real_tps(&self) -> i32 {
        ((self.original_bpm - self.delta_bpm as f32) * self.bpm2tps) as i32
    }
}
impl RitLinear {
    pub fn new() -> Self {
        Self {
            bpm2tps: 0.0,
            original_bpm: 0.0,
            start_time: Instant::now(),
            start_tick: 0,
            tick_for_onemsr: DEFAULT_TICK_FOR_ONE_MEASURE,
            delta_bpm: 0,
            delta_tps: 0.0,
            end_tick: 0,
            rit_bar_count: 0,
            last_addup_tick: 0,
            last_addup_time: Instant::now(),
            t0_time: 0.0,
            t0_addup_tick: 0,
        }
    }
    fn calc_addup_tick_rit(&mut self, crnt_time: Instant) -> i32 {
        const MINIMUM_TEMPO: i16 = 20;
        let start_time = (crnt_time - self.start_time).as_secs_f32();
        let time_to0 = self.t0_time - start_time;
        self.delta_bpm = (self.delta_tps * start_time / self.bpm2tps) as i16;
        let addup_tick: i32;
        if self.original_bpm as i16 - self.delta_bpm > MINIMUM_TEMPO {
            // bpm が MINIMUM_TEMPO 以上
            addup_tick = self.t0_addup_tick - (time_to0 * time_to0 * self.delta_tps / 2.0) as i32; // 積算Tickの算出
            self.last_addup_tick = addup_tick;
            self.last_addup_time = crnt_time;
        } else {
            self.delta_bpm = self.original_bpm as i16 - MINIMUM_TEMPO;
            addup_tick = self.last_addup_tick
                + (self.bpm2tps
                    * (MINIMUM_TEMPO as f32)
                    * (crnt_time - self.last_addup_time).as_secs_f32()) as i32;
        }
        addup_tick
    }
}

//*******************************************************************
//          Rit. Base Struct (common for RitLinearPrecise / RitSigmoid)
//*******************************************************************
struct RitBase {
    bpm2tps: f32,
    start_time: Instant,
    total_time: Duration,
    start_tick: i32,
    total_tick: i32,
    original_tps: i32,
    target_tps: i32,
    crnt_tps: i32,
    tick_for_onemsr: i32,
    bar_count: i32,
}
impl RitBase {
    fn new() -> Self {
        Self {
            bpm2tps: 0.0,
            start_time: Instant::now(),
            total_time: Duration::from_secs(0),
            start_tick: 0,
            total_tick: 0,
            tick_for_onemsr: DEFAULT_TICK_FOR_ONE_MEASURE,
            original_tps: 0,
            target_tps: 0,
            crnt_tps: 0,
            bar_count: 0,
        }
    }
    fn init(&mut self, bpm: f32, start_time: Instant, start_tick: i32, prm: RitPrm) {
        self.bpm2tps = prm.tick_for_beat as f32 / 60.0;
        self.start_time = start_time;
        self.start_tick = start_tick;
        self.tick_for_onemsr = prm.tick_for_onemsr;
        self.original_tps = (bpm * self.bpm2tps) as i32;
        self.crnt_tps = self.original_tps;
        self.target_tps = (self.original_tps * prm.ratio) / 100;
        self.total_tick = prm.total_tick;
        let milli_sec = ((self.total_tick as f32) * 2.0)
            / (self.original_tps as f32 + self.target_tps as f32)
            * 1000.0;
        self.total_time = Duration::from_millis(milli_sec as u64);
        self.bar_count = 0;
        println!(
            ">>>Rit Status: total_tick:{:?}, total_time:{:?}",
            self.total_tick, self.total_time
        );
    }
    fn finalize_calc(&mut self, addup_tick: i32, elapsed_time: Duration) -> (i32, bool, bool) {
        if addup_tick >= self.total_tick {
            println!(">>>Rit End: elapsed_time:{:?}", elapsed_time);
            (self.start_tick + self.total_tick, true, true)
        } else {
            let return_tick = self.start_tick + addup_tick;
            let bar_cnt = return_tick / self.tick_for_onemsr;
            let mut cross_barline = false;
            if bar_cnt > self.bar_count {
                self.bar_count = bar_cnt;
                cross_barline = true;
                println!(
                    ">>>Rit. Crossing barline: elapsed_tick:{:?}/{}",
                    return_tick, self.bar_count
                );
            }
            (return_tick, cross_barline, false)
        }
    }
    fn get_real_bpm(&self) -> i16 {
        (self.crnt_tps as f32 / self.bpm2tps) as i16
    }
    #[allow(dead_code)]
    fn get_real_tps(&self) -> i32 {
        self.crnt_tps
    }
}

//*******************************************************************
//          Rit. Linear Precise Struct
//*******************************************************************
pub struct RitLinearPrecise {
    base: RitBase,
}

impl Rit for RitLinearPrecise {
    //==== rit. ======================
    // ratio  0:   tempo 停止
    //        50:  最終到達点でテンポが 50%(1/2)
    //        100: 何もしない
    fn set_rit(&mut self, bpm: f32, start_time: Instant, start_tick: i32, prm: RitPrm) {
        self.base.init(bpm, start_time, start_tick, prm);
    }
    fn calc_tick_rit(&mut self, crnt_time: Instant) -> (i32, bool, bool) {
        let elapsed_time = crnt_time - self.base.start_time;
        let time_ratio = elapsed_time.as_secs_f32() / self.base.total_time.as_secs_f32();
        self.base.crnt_tps = self.base.original_tps
            - ((self.base.original_tps - self.base.target_tps) as f32 * time_ratio) as i32;
        let addup_tick = (((self.base.original_tps + self.base.crnt_tps) as f32
            * elapsed_time.as_secs_f32())
            / 2.0) as i32;
        self.base.finalize_calc(addup_tick, elapsed_time)
    }
    fn get_real_bpm(&self) -> i16 {
        self.base.get_real_bpm()
    }
    fn get_real_tps(&self) -> i32 {
        self.base.get_real_tps()
    }
}
impl RitLinearPrecise {
    pub fn new() -> Self {
        Self {
            base: RitBase::new(),
        }
    }
}

//*******************************************************************
//          Rit. Sigmoid Struct
//*******************************************************************
const IDX_MAX: usize = 201;
#[rustfmt::skip]
#[allow(clippy::excessive_precision)]
const SIGMOID: [f32; IDX_MAX] = [
    1.0, 0.998, 0.997, 0.995, 0.994, 0.992, 0.99, 0.988, 0.987, 0.985,
    0.983, 0.981, 0.979, 0.977, 0.975, 0.972, 0.97, 0.968, 0.965, 0.963,
    0.961, 0.958, 0.955, 0.953, 0.95, 0.947, 0.944, 0.941, 0.938, 0.935,
    0.932, 0.929, 0.925, 0.922, 0.918, 0.915, 0.911, 0.907, 0.904, 0.9,
    0.896, 0.892, 0.887, 0.883, 0.879, 0.874, 0.87, 0.865, 0.861, 0.856,
    0.851, 0.846, 0.841, 0.836, 0.83, 0.825, 0.819, 0.814, 0.808, 0.803,
    0.797, 0.791, 0.785, 0.779, 0.772, 0.766, 0.76, 0.753, 0.747, 0.74,
    0.733, 0.726, 0.719, 0.712, 0.705, 0.698, 0.691, 0.683, 0.676, 0.668,
    0.661, 0.653, 0.646, 0.638, 0.63, 0.622, 0.614, 0.606, 0.598, 0.59,
    0.582, 0.574, 0.566, 0.558, 0.55, 0.541, 0.533, 0.525, 0.517, 0.508,
    0.5, 0.492, 0.483, 0.475, 0.467, 0.459, 0.45, 0.442, 0.434, 0.426,
    0.418, 0.41, 0.402, 0.394, 0.386, 0.378, 0.37, 0.362, 0.354, 0.347,
    0.339, 0.332, 0.324, 0.317, 0.309, 0.302, 0.295, 0.288, 0.281, 0.274,
    0.267, 0.26, 0.253, 0.247, 0.24, 0.234, 0.228, 0.221, 0.215, 0.209,
    0.203, 0.197, 0.192, 0.186, 0.181, 0.175, 0.17, 0.164, 0.159, 0.154,
    0.149, 0.144, 0.139, 0.135, 0.13, 0.126, 0.121, 0.117, 0.113, 0.108,
    0.104, 0.1, 0.096, 0.093, 0.089, 0.085, 0.082, 0.078, 0.075, 0.071,
    0.068, 0.065, 0.062, 0.059, 0.056, 0.053, 0.05, 0.047, 0.045, 0.042,
    0.039, 0.037, 0.035, 0.032, 0.03, 0.028, 0.025, 0.023, 0.021, 0.019,
    0.017, 0.015, 0.013, 0.012, 0.01, 0.008, 0.006, 0.005, 0.003, 0.002,
    0.0
];
#[rustfmt::skip]
#[allow(clippy::excessive_precision)]
const INTEGRAL_SIGMOID: [f32; IDX_MAX] = [
    0.01,0.02,0.03,0.04,0.05,0.059,0.069,0.079,
    0.089,0.099,0.109,0.118,0.128,0.138,0.147,0.157,
    0.167,0.176,0.186,0.196,0.205,0.215,0.224,0.234,
    0.243,0.253,0.262,0.271,0.281,0.29,0.299,0.308,
    0.317,0.327,0.336,0.345,0.354,0.363,0.372,0.381,
    0.39,0.399,0.408,0.417,0.425,0.434,0.443,0.451,
    0.46,0.468,0.477,0.485,0.494,0.502,0.51,0.518,
    0.527,0.535,0.543,0.551,0.559,0.566,0.574,0.582,
    0.59,0.597,0.605,0.612,0.62,0.627,0.634,0.642,
    0.649,0.656,0.663,0.67,0.677,0.684,0.69,0.697,
    0.703,0.71,0.716,0.723,0.729,0.735,0.741,0.747,
    0.753,0.759,0.765,0.771,0.776,0.782,0.787,0.793,
    0.798,0.803,0.808,0.813,0.818,0.823,0.828,0.833,
    0.838,0.842,0.847,0.851,0.855,0.86,0.864,0.868,
    0.872,0.876,0.879,0.883,0.887,0.891,0.894,0.898,
    0.901,0.904,0.907,0.911,0.914,0.917,0.92,0.922,
    0.925,0.928,0.931,0.933,0.936,0.938,0.941,0.943,
    0.945,0.947,0.95,0.952,0.954,0.956,0.957,0.959,
    0.961,0.963,0.965,0.966,0.968,0.969,0.971,0.972,
    0.974,0.975,0.976,0.978,0.979,0.98,0.981,0.982,
    0.983,0.984,0.985,0.986,0.987,0.988,0.989,0.989,
    0.99,0.991,0.991,0.992,0.993,0.993,0.994,0.994,
    0.995,0.995,0.996,0.996,0.997,0.997,0.997,0.998,
    0.998,0.998,0.998,0.999,0.999,0.999,0.999,0.999,
    1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,
];

pub struct RitSigmoid {
    base: RitBase,
    tps_ratio: f32,
}

impl Rit for RitSigmoid {
    //==== rit. ======================
    // ratio  0:   tempo 停止
    //        50:  最終到達点でテンポが 50%(1/2)
    //        100: 何もしない
    fn set_rit(&mut self, bpm: f32, start_time: Instant, start_tick: i32, prm: RitPrm) {
        self.base.init(bpm, start_time, start_tick, prm);
        self.tps_ratio = self.base.original_tps as f32 / self.base.target_tps as f32;
    }
    fn calc_tick_rit(&mut self, crnt_time: Instant) -> (i32, bool, bool) {
        let elapsed_time = crnt_time - self.base.start_time;
        let time_index = (IDX_MAX as f32 * elapsed_time.as_secs_f32()
            / self.base.total_time.as_secs_f32()) as usize;

        let (index_rate, integral_sig) = if time_index >= IDX_MAX {
            self.base.crnt_tps = self.base.target_tps;
            (1.0, 1.0)
        } else {
            self.base.crnt_tps = self.base.target_tps
                + ((self.base.original_tps - self.base.target_tps) as f32 * SIGMOID[time_index])
                    as i32;
            (
                time_index as f32 / IDX_MAX as f32,
                INTEGRAL_SIGMOID[time_index],
            )
        };
        let tps_rate = 2.0 * self.base.target_tps as f32
            / (self.base.original_tps as f32 - self.base.target_tps as f32);
        let addup_base = (integral_sig + (tps_rate * index_rate)) / (1.0 + tps_rate);
        let addup_tick = (addup_base * (self.base.total_tick as f32)) as i32;
        self.base.finalize_calc(addup_tick, elapsed_time)
    }
    fn get_real_bpm(&self) -> i16 {
        self.base.get_real_bpm()
    }
    fn get_real_tps(&self) -> i32 {
        self.base.get_real_tps()
    }
}
impl RitSigmoid {
    pub fn new() -> Self {
        Self {
            base: RitBase::new(),
            tps_ratio: 0.0,
        }
    }
}

//*******************************************************************
//          Rit. Control Struct
//*******************************************************************
pub struct RitCtrl {}

impl Rit for RitCtrl {
    //==== rit. ======================
    // ratio  0:   tempo 停止
    //        50:  1secで tempo を 50%(1/2)
    //        100: そのまま
    fn set_rit(
        &mut self,
        _bpm: f32,
        _start_time: Instant,
        _start_tick: i32,
        _prm: RitPrm, // rit.のパラメータ
    ) {
    }
    fn calc_tick_rit(&mut self, _crnt_time: Instant) -> (i32, bool, bool) {
        (0, true, true)
    }
    fn get_real_bpm(&self) -> i16 {
        0
    }
    fn get_real_tps(&self) -> i32 {
        0
    }
}

impl RitCtrl {
    pub fn new() -> Self {
        Self {}
    }
}
