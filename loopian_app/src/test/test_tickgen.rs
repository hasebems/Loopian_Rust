#![cfg(test)]
//! ステップ 1-5: 新しい TickGen（絶対 tick）が、前の TickGen（tickgen_ref.rs）と同じ
//! (msr, tick) を出すことを、合成した時刻で確かめる。
//! あわせて、絶対 tick が「小節頭の tick + 小節内 tick」になっていることを確かめる。
use super::tickgen_ref::{RitType as RefRitType, TickGen as RefTickGen};
use crate::common::lpnlib::{DEFAULT_TICK_FOR_ONE_MEASURE, Meter};
use crate::elapse::meter_map::AbsTick;
use crate::elapse::tickgen::{RitEnd, RitType, TempoPos, TickGen};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// 演奏スレッドが TickGen に対して行う操作（stack_elapse.rs の呼び方をまねる）
#[derive(Clone, Copy)]
enum Op {
    Start(i16),  // start(bpm, resume=false)
    Resume(i16), // start(bpm, resume=true)
    Stop,        // gen_tick を呼ばなくなる
    Bpm(i16),
    Meter(i32, i32),
    Rit(i32, i32, i16), // (ratio, bar, target_bpm)
    Fermata,
    Elastic(i16, i16),
    /// swing(depth)。旧の側には「x/4 のときだけ swing」（tick_elapse261127.md 2.3）を小節頭でまねさせる
    Swing(i16),
    /// ここから先は前の TickGen と比べない（前の動きに問題があるところ）
    EndCompare,
    Relative(i16),
}

fn tick_for_onemsr(m: Meter) -> i32 {
    (DEFAULT_TICK_FOR_ONE_MEASURE / m.1) * m.0
}

/// 小節頭の処理のあとの、新しい TickGen の状態
#[derive(Debug, PartialEq)]
struct MsrTop {
    msr: i32,
    meter: (i32, i32),
    real_bpm: i16,
    fermata: bool,
}

struct Pair {
    new: TickGen,
    old: RefTickGen,
    during_play: bool,
    beat_stock: Meter,          // 前の stack_elapse が持っていた拍子の予約
    tops: HashMap<i32, i32>,    // 小節番号 → 小節頭の絶対 tick（期待値）
    msr_len: HashMap<i32, i32>, // 小節番号 → その小節の長さ
    last_msr: i32,
    msrtop_count: usize,
    msrtop_log: Vec<MsrTop>,
    meter_at_start: Vec<(i32, i32)>, // start（resume）した直後の拍子
    swing_depth: Option<i16>,
    compare_old: bool,
}
impl Pair {
    fn new() -> Self {
        Self {
            new: TickGen::new(RitType::Sigmoid),
            old: RefTickGen::new(RefRitType::Sigmoid),
            during_play: false,
            beat_stock: Meter(4, 4),
            tops: HashMap::new(),
            msr_len: HashMap::new(),
            last_msr: -1,
            msrtop_count: 0,
            msrtop_log: Vec::new(),
            meter_at_start: Vec::new(),
            swing_depth: None,
            compare_old: true,
        }
    }
    fn apply(&mut self, op: Op, time: Instant) {
        match op {
            Op::Start(bpm) | Op::Resume(bpm) => {
                let resume = matches!(op, Op::Resume(_));
                // 前の TickGen は、play は 0 小節目の頭、resume は止めた小節の頭から進める。
                // 同じ点から進めるよう、play は 1 小節、resume は 0 を開始ののりしろにする
                let margin = if resume {
                    0
                } else {
                    self.new.get_beat_tick().0
                };
                self.new.start(time, bpm, resume, margin);
                self.old.start(time, bpm, resume);
                self.during_play = true;
                // start で予約されていた拍子変更が反映され、目盛りはその拍子 1 つで作り直される
                let start_msr = if resume { self.old.get_tick().0 } else { 0 };
                self.tops.clear();
                self.msr_len.clear();
                self.tops
                    .insert(start_msr, start_msr * self.new.get_beat_tick().0);
                let m = self.new.get_meter();
                self.meter_at_start.push((m.0, m.1));
                self.last_msr = start_msr - 1;
            }
            Op::Stop => {
                self.new.stop();
                self.during_play = false;
            }
            Op::Bpm(bpm) => {
                // 止めている間のテンポ変更は、次の start で渡す
                if self.during_play {
                    self.new
                        .reserve_bpm(TempoPos::msr_top(self.new.next_msr()), bpm);
                }
                self.old.change_bpm(bpm);
            }
            Op::Meter(n, d) => {
                let m = Meter(n, d);
                self.beat_stock = m;
                if self.during_play {
                    self.new.reserve_meter(m, None);
                } else {
                    self.new.set_meter(m);
                    self.old.change_beat_event(tick_for_onemsr(m), m);
                }
            }
            Op::Rit(ratio, bar, target) => {
                let after = match target {
                    0 => RitEnd::Wait,
                    bpm => RitEnd::Bpm(bpm),
                };
                self.new.prepare_rit(ratio, bar, after);
                self.old.prepare_rit(ratio, bar, target);
            }
            Op::Fermata => {
                self.new
                    .reserve_fermata(TempoPos::msr_top(self.new.next_msr()), None);
                self.old.set_fermata();
            }
            Op::Elastic(t, d) => {
                self.new.change_elastic_param(t, d);
                self.old.change_elastic_param(t, d);
            }
            Op::Swing(d) => {
                self.new.change_elastic_param(2, d);
                self.swing_depth = Some(d);
                self.swing_spec_for_old();
            }
            Op::EndCompare => self.compare_old = false,
            Op::Relative(r) => {
                self.new.set_relative_tempo(r);
                self.old.set_relative_tempo(r);
            }
        }
    }
    /// stack_elapse::periodic() の gen_tick 〜 measure_top の部分
    fn tick(&mut self, time: Instant, at: &str) {
        let rn = self.new.gen_tick(time);
        let ro = self.old.gen_tick(time);
        if rn.0 {
            self.msrtop_count += 1;
            if self.beat_stock != self.old.get_meter() {
                self.old
                    .change_beat_event(tick_for_onemsr(self.beat_stock), self.beat_stock);
            }
            self.new.change_meter_at_msrtop();
            self.swing_spec_for_old();
            let cn = self.new.get_crnt_tick();
            let m = self.new.get_meter();
            self.msrtop_log.push(MsrTop {
                msr: cn.msr,
                meter: (m.0, m.1),
                real_bpm: self.new.get_real_bpm(),
                fermata: cn.imaginary_tick.is_some(),
            });
        }
        if self.compare_old {
            let co = self.old.get_crnt_tick();
            if co.tick_in_msr >= co.tick_for_onemsr {
                // 前の TickGen は、小節の終わりで小節内 tick が小節の長さに届くことがあり、そのとき
                // ありえない拍（4/4 の 5 拍目）の拍頭と表示を出していた。新しい方は小節の中に収めるので出さない
            } else {
                assert_eq!(rn, ro, "gen_tick() {at}");
                self.compare(at);
            }
        }
        self.check_abs_tick(at);
    }
    fn swing_spec_for_old(&mut self) {
        if let Some(d) = self.swing_depth {
            if self.old.get_meter().1 == 4 {
                self.old.change_elastic_param(2, d);
            } else {
                self.old.change_elastic_param(0, 0);
            }
        }
    }
    fn compare(&mut self, at: &str) {
        let cn = self.new.get_crnt_tick();
        let co = self.old.get_crnt_tick();
        assert_eq!(
            (
                cn.msr,
                cn.tick_in_msr,
                cn.tick_for_onemsr,
                // 新しい方は絶対 tick で、小節の中に収めている（ステップ 2）
                cn.imaginary_tick.map(|t| t - cn.tick)
            ),
            (
                co.msr,
                co.tick_in_msr,
                co.tick_for_onemsr,
                co.imaginary_tick.map(|i| i.min(co.tick_for_onemsr - 1))
            ),
            "get_crnt_tick() {at}"
        );
        assert_eq!(self.new.get_tick(), self.old.get_tick(), "get_tick() {at}");
        assert_eq!(
            self.new.get_beat_tick(),
            self.old.get_beat_tick(),
            "get_beat_tick() {at}"
        );
        assert!(
            self.new.get_meter() == self.old.get_meter(),
            "get_meter() {at}"
        );
        assert_eq!(
            self.new.get_real_bpm(),
            self.old.get_real_bpm(),
            "get_real_bpm() {at}"
        );
    }
    /// 絶対 tick = 小節頭の tick + 小節内 tick（小節頭の tick は、各小節の長さを足して出す）
    fn check_abs_tick(&mut self, at: &str) {
        let cn = self.new.get_crnt_tick();
        let msr = cn.msr;
        while self.last_msr < msr {
            let next = self.last_msr + 1;
            if !self.tops.contains_key(&next) {
                let top = self.tops[&self.last_msr] + self.msr_len[&self.last_msr];
                self.tops.insert(next, top);
            }
            self.last_msr = next;
        }
        // 小節頭で拍子が反映されたあとの長さが、その小節の長さ
        self.msr_len.insert(msr, cn.tick_for_onemsr);
        // 小節内 tick は小節の長さ未満（そうでないと、絶対 tick が次の小節頭に届き、小節番号と食い違う）
        assert!(
            (0..cn.tick_for_onemsr).contains(&cn.tick_in_msr),
            "tick_in_msr {} {at}",
            cn.tick_in_msr
        );
        assert_eq!(
            cn.tick,
            AbsTick::new(self.tops[&msr] + cn.tick_in_msr),
            "abs tick {at}"
        );
    }
}

/// ops: (開始からの ms, 操作)。end_ms まで、1〜5ms のばらついた間隔で gen_tick を呼ぶ
fn run(name: &str, ops: &[(u64, Op)], end_ms: u64) -> Pair {
    const STEPS_US: [u64; 7] = [1000, 2300, 1700, 3100, 1000, 4900, 1300];
    let t0 = Instant::now();
    let mut p = Pair::new();
    let mut ops = ops.to_vec();
    ops.sort_by_key(|(ms, _)| *ms);
    let mut next_op = 0;
    let mut us: u64 = 0;
    let mut i = 0;
    while us <= end_ms * 1000 {
        let time = t0 + Duration::from_micros(us);
        // periodic() は 1 回に 1 つのメッセージを処理してから gen_tick する
        if next_op < ops.len() && ops[next_op].0 * 1000 <= us {
            p.apply(ops[next_op].1, time);
            next_op += 1;
        }
        if p.during_play {
            p.tick(time, &format!("[{name}] t={}us", us));
        }
        us += STEPS_US[i % STEPS_US.len()];
        i += 1;
    }
    p
}

/// 小節頭の記録から、msr の小節頭のものを引く（resume などで同じ小節が複数あれば最後のもの）
fn at(p: &Pair, msr: i32) -> &MsrTop {
    p.msrtop_log
        .iter()
        .rev()
        .find(|m| m.msr == msr)
        .unwrap_or_else(|| panic!("no msrtop: {msr}"))
}

#[test]
fn plain() {
    let n = run("plain", &[(0, Op::Start(120))], 20_000).msrtop_count;
    assert!((10..=11).contains(&n), "msrtop: {n}"); // 4/4・120 BPM で 2 秒ごと
}

#[test]
fn tempo_change() {
    run(
        "tempo",
        &[
            (0, Op::Start(120)),
            (3_100, Op::Bpm(90)),
            (9_000, Op::Bpm(200)),
            (12_345, Op::Relative(30)),
            (15_000, Op::Relative(-40)),
        ],
        20_000,
    );
}

#[test]
fn meter_change() {
    run(
        "meter",
        &[
            (0, Op::Start(120)),
            (2_500, Op::Meter(3, 4)),
            (6_100, Op::Meter(6, 8)),
            // 同じ小節のうちに予約し直す・元に戻す
            (9_000, Op::Meter(5, 8)),
            (9_100, Op::Meter(7, 8)),
            (12_000, Op::Meter(2, 4)),
            (12_200, Op::Meter(7, 8)),
            (15_000, Op::Meter(4, 4)),
        ],
        20_000,
    );
}

#[test]
fn meter_change_while_stopped() {
    run(
        "meter_stopped",
        &[
            (0, Op::Start(120)),
            (3_000, Op::Stop),
            (3_500, Op::Meter(3, 4)),
            (4_000, Op::Start(120)),
            (8_000, Op::Meter(6, 8)), // 予約したまま止める
            (8_100, Op::Stop),
            (9_000, Op::Start(100)),
        ],
        15_000,
    );
}

#[test]
fn resume() {
    run(
        "resume",
        &[
            (0, Op::Start(120)),
            (5_300, Op::Stop),
            (6_000, Op::Resume(120)),
            (9_000, Op::Stop),
            (10_000, Op::Resume(140)),
        ],
        16_000,
    );
}

#[test]
fn resume_applies_reserved_meter() {
    // 拍子変更を予約したまま止めると、再開した小節から新しい拍子になる。
    // 前の TickGen は再開した小節を元の拍子で鳴らし、次の小節頭で反映していたので、比べない
    let p = run(
        "resume_meter",
        &[
            (0, Op::Start(120)),
            (3_000, Op::EndCompare),
            (3_100, Op::Meter(3, 4)), // 2 小節目の頭から、のはずが
            (3_200, Op::Stop),        // その前に止める
            (4_000, Op::Resume(120)), // 1 小節目から再開
        ],
        12_000,
    );
    assert_eq!(p.meter_at_start, vec![(4, 4), (3, 4)]);
    assert_eq!(at(&p, 2).meter, (3, 4));
}

#[test]
fn rit() {
    run(
        "rit",
        &[
            (0, Op::Start(120)),
            (2_700, Op::Rit(60, 0, 120)),
            (8_000, Op::Rit(40, 1, 100)),
            (16_000, Op::Rit(80, 0, 0)), // rit. のあと fermata
        ],
        25_000,
    );
}

//*******************************************************************
//  rit. と拍子変更（tick_elapse261127.md 2.4）。前の TickGen とは動きが違うので、
//  拍子変更・rit. の入力より後は比べない
//*******************************************************************
// 4/4・120 BPM の 1 小節は 2 秒。2.7 秒（1 小節目の 2 拍目）の rit. は 3 秒（3 拍目）から始まる

#[test]
fn meter_change_postponed_to_rit_end() {
    // 1 小節目から 3 小節間の rit.（4 小節目の頭で終わる）の途中で拍子を変える
    let p = run(
        "rit_postpone",
        &[
            (0, Op::Start(120)),
            (2_700, Op::Rit(60, 2, 120)),
            (3_100, Op::EndCompare),
            (3_200, Op::Meter(3, 4)), // 2 小節目の頭からのはずが、4 小節目の頭まで延期
        ],
        20_000,
    );
    for msr in [2, 3] {
        assert_eq!(at(&p, msr).meter, (4, 4), "msr {msr}");
        assert!(at(&p, msr).real_bpm < 120, "msr {msr}: rit. の途中");
    }
    assert_eq!(at(&p, 4).meter, (3, 4));
    assert_eq!(at(&p, 4).real_bpm, 120); // rit. はここで終わっている
    assert_eq!(at(&p, 5).meter, (3, 4));
}

#[test]
fn meter_change_postponed_by_rit() {
    // 2 小節目の頭から 3/4 の予約があるところに、1 小節目から 2 小節間の rit. を入れる。
    // rit. は縮まず、拍子変更が rit. の終わる 4 小節目の頭まで延期される
    let p = run(
        "rit_postpone_reserved",
        &[
            (0, Op::Start(120)),
            (2_500, Op::Meter(3, 4)),
            (2_600, Op::EndCompare),
            (2_700, Op::Rit(60, 2, 120)),
        ],
        16_000,
    );
    assert_eq!(at(&p, 2).meter, (4, 4));
    assert_eq!(at(&p, 3).meter, (4, 4));
    assert!(at(&p, 2).real_bpm < 120);
    assert!(at(&p, 3).real_bpm < 120);
    assert_eq!(at(&p, 4).meter, (3, 4));
    assert_eq!(at(&p, 4).real_bpm, 120);
}

#[test]
fn rit_starting_at_meter_change() {
    // 1 小節目の最後の拍の rit. は 2 小節目の頭から始まる。2 小節目の頭から 3/4 になるので、
    // rit. は変更をまたがず、3/4 で 2 小節間（4 小節目の頭まで）続く
    let p = run(
        "rit_at_change",
        &[
            (0, Op::Start(120)),
            (2_500, Op::Meter(3, 4)),
            (2_600, Op::EndCompare),
            (3_700, Op::Rit(60, 1, 120)),
        ],
        16_000,
    );
    assert_eq!(at(&p, 2).meter, (3, 4));
    assert!(at(&p, 3).real_bpm < 120);
    assert_eq!(at(&p, 4).real_bpm, 120);
    assert_eq!(at(&p, 4).meter, (3, 4));
}

#[test]
fn fermata_has_priority_over_meter_change() {
    // rit. のあと 2 小節目の頭で fermata。そこからの拍子変更は fermata を解かない
    let p = run(
        "rit_fermata_meter",
        &[
            (0, Op::Start(120)),
            (2_700, Op::Rit(80, 0, 0)),
            (3_100, Op::EndCompare),
            (3_200, Op::Meter(3, 4)), // rit. が終わる 2 小節目の頭から（延期しない）
            (8_000, Op::Stop),
            (8_500, Op::Start(120)),
        ],
        12_000,
    );
    let top2 = p.msrtop_log.iter().find(|m| m.msr == 2).unwrap();
    assert_eq!(top2.meter, (4, 4));
    assert!(top2.fermata);
    // 止めて再生し直すと、最初の小節頭で反映される
    assert_eq!(at(&p, 0).meter, (3, 4));
    assert!(!at(&p, 0).fermata);
}

#[test]
fn fermata() {
    run(
        "fermata",
        &[
            (0, Op::Start(120)),
            (3_000, Op::Fermata),
            (8_000, Op::Stop),
            (8_500, Op::Start(120)),
        ],
        12_000,
    );
}

#[test]
fn elastic() {
    run(
        "elastic",
        &[
            (0, Op::Start(120)),
            (1_000, Op::Elastic(1, 5)),  // ballade
            (5_000, Op::Elastic(1, 10)), // ballade
            (8_000, Op::Elastic(2, 5)),  // swing
            (11_000, Op::Elastic(2, 10)),
            (13_000, Op::Meter(3, 4)), // x/4 なので swing は効いたまま
            (17_000, Op::Elastic(0, 0)),
        ],
        20_000,
    );
}

#[test]
fn swing_only_in_quarter_meter() {
    // 新しい仕様: x/4 以外では swing は揺れなしと同じ（tick_elapse261127.md 2.3）
    run(
        "swing",
        &[
            (0, Op::Meter(6, 8)),
            (1, Op::Start(120)),
            (500, Op::Swing(8)),
            (4_000, Op::Meter(4, 4)), // x/4 に戻ると、また効く
            (12_000, Op::Meter(5, 8)),
        ],
        20_000,
    );
}

#[test]
fn stop_clears_rit() {
    // rit. の準備中・rit. 中に止めると、再生し直しても rit. は始まらない
    for (name, stop_ms) in [("rit_pending", 2_800), ("rit_running", 3_500)] {
        let p = run(
            name,
            &[
                (0, Op::Start(120)),
                (2_700, Op::Rit(60, 2, 120)), // 3 秒から始まる
                (2_750, Op::EndCompare),
                (stop_ms, Op::Stop),
                (4_000, Op::Start(120)),
            ],
            12_000,
        );
        let after: Vec<_> = p
            .msrtop_log
            .iter()
            .skip_while(|m| m.msr != 0 || m.real_bpm != 120)
            .collect();
        assert!(after.len() >= 4, "{name}");
        assert!(after.iter().all(|m| m.real_bpm == 120), "{name}");
    }
}

/// 小節頭が 1 小節ずつ進んでいる（tick が戻ったり飛んだりしていない）
fn assert_msr_continuous(p: &Pair, name: &str) {
    for w in p.msrtop_log.windows(2) {
        assert_eq!(w[1].msr, w[0].msr + 1, "{name}: {:?}", p.msrtop_log);
    }
}

#[test]
fn chained_rit() {
    // 0 小節目から 1 小節間の rit. の途中に、次の rit. を入れる。
    // 次の rit. は 2 小節目の頭から、到達したテンポのまま続けて 2 小節間
    let p = run(
        "rit_chained",
        &[
            (0, Op::Start(120)),
            (500, Op::Rit(60, 1, 120)),
            (600, Op::EndCompare),
            (2_500, Op::Rit(60, 1, 120)),
        ],
        16_000,
    );
    assert_msr_continuous(&p, "rit_chained");
    assert!(at(&p, 1).real_bpm < 120);
    assert!(at(&p, 2).real_bpm < 120);
    assert!(at(&p, 3).real_bpm < at(&p, 2).real_bpm);
    assert_eq!(at(&p, 4).real_bpm, 120);
}

#[test]
fn chained_rit_across_meter_change() {
    // rit. が終わる 2 小節目の頭から 3/4。続きの rit. は 3/4 で行う
    let p = run(
        "rit_chained_meter",
        &[
            (0, Op::Start(120)),
            (500, Op::Rit(60, 1, 120)),
            (600, Op::EndCompare),
            (2_500, Op::Meter(3, 4)),
            (2_600, Op::Rit(60, 1, 120)),
        ],
        16_000,
    );
    assert_msr_continuous(&p, "rit_chained_meter");
    assert_eq!(at(&p, 1).meter, (4, 4));
    assert_eq!(at(&p, 2).meter, (3, 4));
    assert!(at(&p, 2).real_bpm < 120);
    assert!(at(&p, 3).real_bpm < 120);
    assert_eq!(at(&p, 4).real_bpm, 120);
    assert_eq!(at(&p, 4).meter, (3, 4));
}

#[test]
fn chained_rit_held_through_fermata() {
    // fermata で終わる rit. の続きは、fermata の間持っておき、resume した小節の頭から始める
    for (name, ops) in [
        (
            "rit_to_fermata",
            vec![
                (0, Op::Start(120)),
                (500, Op::Rit(60, 0, 0)),
                (600, Op::EndCompare),
                (1_500, Op::Rit(60, 1, 120)),
                (6_000, Op::Resume(120)),
            ],
        ),
        (
            "fermata_only",
            vec![
                (0, Op::Start(120)),
                (500, Op::Fermata),
                (600, Op::EndCompare),
                (4_000, Op::Rit(60, 1, 120)),
                (6_000, Op::Resume(120)),
            ],
        ),
    ] {
        let p = run(name, &ops, 16_000);
        assert_msr_continuous(&p, name);
        assert!(at(&p, 1).fermata, "{name}");
        assert!(at(&p, 2).real_bpm < 120, "{name}");
        assert_eq!(at(&p, 3).real_bpm, 120, "{name}");
    }
}

#[test]
fn stop_clears_chained_rit() {
    // rit. の続きを予約したまま止めると、予約は消える
    let p = run(
        "rit_chained_stop",
        &[
            (0, Op::Start(120)),
            (500, Op::Rit(60, 1, 120)),
            (600, Op::EndCompare),
            (2_500, Op::Rit(60, 1, 120)),
            (3_000, Op::Stop),
            (4_000, Op::Start(120)),
            // 続きの予約が残っていると、fermata を解いたときに始まってしまう
            (4_500, Op::Fermata),
            (8_000, Op::Resume(120)),
        ],
        16_000,
    );
    // 再生し直した 0 小節目から後
    let restart = p.msrtop_log.iter().rposition(|m| m.msr == 0).unwrap();
    let after = &p.msrtop_log[restart..];
    assert!(after.len() >= 4, "{:?}", p.msrtop_log);
    assert!(
        after.iter().all(|m| m.fermata || m.real_bpm == 120),
        "{:?}",
        p.msrtop_log
    );
}

#[test]
fn swing_keeps_tick_monotonic_at_msr_top() {
    // depth が小さい（rate が 1.5 未満）と、swing は小節頭の直後で小節内 tick を −1 にしていた。
    // 小節の中に収めるので、小節内 tick は 0 以上で、絶対 tick は戻らない（tick_elapse261127.md 4.1）
    for depth in [1, 3, 5] {
        let t0 = Instant::now();
        let mut p = Pair::new();
        p.apply(Op::Start(120), t0);
        p.apply(Op::EndCompare, t0);
        p.apply(Op::Swing(depth), t0);
        let mut last = p.new.get_crnt_tick().tick;
        // 1 tick より細かい間隔で、小節頭の直後を必ず通る
        for us in (50..10_000_000).step_by(50) {
            let name = format!("swing depth={depth} t={us}us");
            p.tick(t0 + Duration::from_micros(us), &name);
            let crnt = p.new.get_crnt_tick().tick;
            assert!(crnt >= last, "abs tick goes back: {name}");
            last = crnt;
        }
        assert!(p.msrtop_count >= 4);
    }
}

#[test]
fn start_margin() {
    // ステップ 5.2: 鳴らし始める小節 S の頭の「開始ののりしろ」前から時刻を進める。
    // 4/4・120 BPM で 1 拍（480 tick）は 0.5 秒
    let t0 = Instant::now();
    let ms = |m: u64| t0 + Duration::from_millis(m);
    let mut tg = TickGen::new(RitType::Sigmoid);

    // play: S = 1。0 小節目の 1440 tick から進み、0.5 秒後に 1 小節目の頭
    tg.start(t0, 120, false, 480);
    assert_eq!(tg.start_tick(), AbsTick::new(1440));
    assert_eq!(tg.start_msr(), 1);
    tg.gen_tick(ms(1));
    let c = tg.get_crnt_tick();
    assert_eq!((c.msr, c.tick_in_msr), (0, 1441));
    assert!(tg.in_start_margin());
    tg.gen_tick(ms(499));
    assert!(tg.in_start_margin());
    let (new_msr, _, _) = tg.gen_tick(ms(501));
    let c = tg.get_crnt_tick();
    assert_eq!((c.msr, c.tick_in_msr), (1, 1));
    assert!(new_msr);
    assert!(!tg.in_start_margin());

    // 2 小節目の途中で止めて resume: S = 2。のりしろが 1 小節を超えても、1 小節に収める
    tg.gen_tick(ms(2_700));
    assert_eq!(tg.get_crnt_tick().msr, 2);
    tg.stop();
    tg.start(ms(3_000), 120, true, 2400);
    assert_eq!(tg.start_msr(), 2);
    assert_eq!(tg.start_tick(), AbsTick::new(1920));
    tg.gen_tick(ms(3_001));
    assert_eq!(tg.get_crnt_tick().msr, 1);
    assert!(tg.in_start_margin());

    // のりしろの間に止めて resume すると、同じ小節から鳴らし始める
    tg.stop();
    tg.start(ms(4_000), 120, true, 960);
    assert_eq!(tg.start_msr(), 2);
    assert_eq!(tg.start_tick(), AbsTick::new(3840 - 960));

    // 0 小節目で止めて resume すると、play と同じく 1 小節目から
    let mut tg = TickGen::new(RitType::Sigmoid);
    tg.start(t0, 120, false, 1920);
    tg.gen_tick(ms(100));
    assert_eq!(tg.get_crnt_tick().msr, 0);
    tg.stop();
    tg.start(ms(200), 120, true, 480);
    assert_eq!(tg.start_msr(), 1);
}
