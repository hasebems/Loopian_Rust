//  Created by Hasebe Masahiko on 2026/11/29.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::rc::Rc;

use super::elapse_base::{Elapse, ElapsePriority, NextTick};
use super::meter_map::AbsTick;
use super::tickgen::CrntTick;

//*******************************************************************
//          Elapse Queue
//*******************************************************************
/// 優先度つきキューに入れる予定。(tick, 優先度, seq) の小さい順に取り出す
/// seq は ElapseStack に入れた順の番号で、同じ時点・同じ優先度のときの順番になる
pub struct Sched {
    tick: AbsTick,
    prio: ElapsePriority,
    pub seq: u64,
    pub elps: Rc<RefCell<dyn Elapse>>,
}
impl Sched {
    fn key(&self) -> (AbsTick, ElapsePriority, u64) {
        (self.tick, self.prio, self.seq)
    }
}
impl PartialEq for Sched {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}
impl Eq for Sched {}
impl PartialOrd for Sched {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Sched {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}
type SchedHeap = BinaryHeap<Reverse<Sched>>;

/// 次に呼ぶ Elapse の予定
/// - Elapse の next() は process() のあとや外からの操作で変わる。取り出すときに先頭を今の next() と
///   照らし、消えたもの・Finished になったものは捨て、遅くなったものは入れ直す（遅延削除）
/// - 早まったものは見つけられないので、外から Elapse を変えたときは reschedule_all() で入れ直す
/// - fermata 中は floating な Elapse だけ進む時点が違うので、キューを分ける
pub struct ElapseQueue {
    normal: SchedHeap,
    floating: SchedHeap,
}
impl ElapseQueue {
    pub fn new() -> Self {
        Self {
            normal: BinaryHeap::new(),
            floating: BinaryHeap::new(),
        }
    }
    pub fn clear(&mut self) {
        self.normal.clear();
        self.floating.clear();
    }
    /// Elapse を、今の next() でキューに入れる
    pub fn schedule(&mut self, seq: u64, elps: Rc<RefCell<dyn Elapse>>) {
        let (next, floating, prio) = {
            let e = elps.borrow();
            let (next, floating) = e.next();
            (next, floating, e.prio())
        };
        if let NextTick::At(tick) = next {
            let s = Sched {
                tick,
                prio,
                seq,
                elps,
            };
            if floating {
                self.floating.push(Reverse(s));
            } else {
                self.normal.push(Reverse(s));
            }
        }
    }
    /// すべて入れ直す
    pub fn reschedule_all(&mut self, elps: impl Iterator<Item = (u64, Rc<RefCell<dyn Elapse>>)>) {
        self.clear();
        for (seq, e) in elps {
            self.schedule(seq, e);
        }
    }
    /// 一番早い予定の時点（先頭を照らしていないので、実際より早いことがある）
    pub fn earliest(&self) -> Option<AbsTick> {
        [&self.normal, &self.floating]
            .iter()
            .filter_map(|q| q.peek().map(|Reverse(s)| s.tick))
            .min()
    }
    /// 処理すべき時点に達した Elapse のうち、(tick, 優先度, seq) の一番小さいものを取り出す
    /// floating な Elapse は、fermata 中は imaginary_tick まで進む
    pub fn pick_up_first(&mut self, crnt_: &CrntTick) -> Option<Sched> {
        Self::clean_top(&mut self.normal);
        Self::clean_top(&mut self.floating);
        let limit_floating = crnt_.imaginary_tick.unwrap_or(crnt_.tick);
        let normal = self
            .normal
            .peek()
            .filter(|Reverse(s)| s.tick <= crnt_.tick)
            .map(|Reverse(s)| s.key());
        let floating = self
            .floating
            .peek()
            .filter(|Reverse(s)| s.tick <= limit_floating)
            .map(|Reverse(s)| s.key());
        let queue = match (normal, floating) {
            (None, None) => return None,
            (Some(_), None) => &mut self.normal,
            (None, Some(_)) => &mut self.floating,
            (Some(n), Some(f)) => {
                if n <= f {
                    &mut self.normal
                } else {
                    &mut self.floating
                }
            }
        };
        queue.pop().map(|Reverse(s)| s)
    }
    /// キューの先頭が今の next() と合っているようにする
    fn clean_top(queue: &mut SchedHeap) {
        while let Some(Reverse(top)) = queue.peek() {
            let next = if top.elps.borrow().destroy_me() {
                NextTick::Finished
            } else {
                top.elps.borrow().next().0
            };
            match next {
                NextTick::At(t) if t == top.tick => break,
                NextTick::At(t) => {
                    let Reverse(mut s) = queue.pop().unwrap();
                    s.tick = t;
                    queue.push(Reverse(s));
                }
                NextTick::Finished => {
                    queue.pop();
                }
            }
        }
    }
}
