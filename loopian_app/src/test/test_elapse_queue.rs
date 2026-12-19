#![cfg(test)]
//! ステップ 2: ElapseQueue（優先度つきキュー）が、前の ElapseStack::pick_up_first（全 Elapse を毎回走査し、
//! (小節, tick) → 優先度 → elapse_vec の順で一番小さいものを選ぶ）と同じ順で Elapse を取り出すことを、
//! ランダムな操作で確かめる。
//! 前の走査は消えた Elapse も選んでいたが、消えた Elapse の process() は何もしないので、比べる側では除く。
use std::cell::RefCell;
use std::rc::Rc;

use crate::elapse::elapse_base::*;
use crate::elapse::elapse_queue::ElapseQueue;
use crate::elapse::meter_map::AbsTick;
use crate::elapse::stack_elapse::ElapseStack;
use crate::elapse::tickgen::CrntTick;

struct Fake {
    next: NextTick,
    prio: ElapsePriority,
    floating: bool,
    destroy: bool,
}
impl Elapse for Fake {
    fn id(&self) -> ElapseId {
        ElapseId {
            pid: 0,
            sid: 0,
            elps_type: ElapseType::TpNote,
        }
    }
    fn prio(&self) -> ElapsePriority {
        self.prio
    }
    fn next(&self) -> (NextTick, bool) {
        (self.next, self.floating)
    }
    fn start(&mut self, _at: AbsTick) {}
    fn stop(&mut self, _estk: &mut ElapseStack) {}
    fn clear(&mut self, _estk: &mut ElapseStack) {}
    fn process(&mut self, _crnt_: &CrntTick, _estk: &mut ElapseStack) {
        unreachable!()
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    fn destroy_me(&self) -> bool {
        self.destroy
    }
}

/// 再現できる乱数（xorshift）
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

struct World {
    elps: Vec<(u64, Rc<RefCell<Fake>>)>, // elapse_vec と同じ順
    next_seq: u64,
    queue: ElapseQueue,
}
impl World {
    fn add(&mut self, rng: &mut Rng, now: i32) {
        let prios = [
            PRI_PART,
            PRI_FLOW,
            PRI_PHR_LOOP,
            PRI_DYNPTN,
            PRI_NOTE,
            PRI_DMPR,
        ];
        let floating = rng.chance(40);
        let f = Rc::new(RefCell::new(Fake {
            next: NextTick::At(AbsTick::new(now + rng.below(300) as i32 - 50)),
            prio: if floating {
                PRI_NOTE
            } else {
                prios[rng.below(prios.len() as u64) as usize]
            },
            floating,
            destroy: false,
        }));
        let seq = self.next_seq;
        self.next_seq += 1;
        self.queue.schedule(seq, f.clone());
        self.elps.push((seq, f));
    }
    /// 前の pick_up_first と同じ選び方
    fn pick_ref(&self, crnt: &CrntTick) -> Option<u64> {
        let mut first: Option<(AbsTick, ElapsePriority, u64)> = None;
        for (seq, e) in self.elps.iter() {
            let e = e.borrow();
            if e.destroy {
                continue;
            }
            let NextTick::At(t) = e.next else { continue };
            let limit = if e.floating {
                crnt.imaginary_tick.unwrap_or(crnt.tick)
            } else {
                crnt.tick
            };
            if t > limit {
                continue;
            }
            match first {
                Some((ft, fp, _)) if !(t < ft || (t == ft && e.prio < fp)) => {}
                _ => first = Some((t, e.prio, *seq)),
            }
        }
        first.map(|f| f.2)
    }
    fn get(&self, seq: u64) -> Rc<RefCell<Fake>> {
        self.elps.iter().find(|(s, _)| *s == seq).unwrap().1.clone()
    }
}

fn run(seed: u64) {
    let mut rng = Rng(seed);
    let mut w = World {
        elps: Vec::new(),
        next_seq: 0,
        queue: ElapseQueue::new(),
    };
    for _ in 0..20 {
        w.add(&mut rng, 0);
    }
    let mut now = 0;
    let mut picks = 0;
    for step in 0..400 {
        now += rng.below(120) as i32;
        // fermata 中は、floating だけが imaginary_tick まで進む
        let imaginary = if step % 50 >= 40 {
            Some(AbsTick::new(now + rng.below(400) as i32))
        } else {
            None
        };
        let crnt = CrntTick {
            tick: AbsTick::new(now),
            imaginary_tick: imaginary,
            ..Default::default()
        };
        loop {
            let expected = w.pick_ref(&crnt);
            let got = w.queue.pick_up_first(&crnt).map(|s| s.seq);
            assert_eq!(got, expected, "seed {seed} step {step}");
            let Some(seq) = got else { break };
            picks += 1;
            // process() の代わり: 次の時点を進める・終わる・Elapse を作る
            let e = w.get(seq);
            match rng.below(10) {
                0 => e.borrow_mut().next = NextTick::Finished,
                1 => e.borrow_mut().destroy = true,
                2 => {
                    w.add(&mut rng, now);
                    let t = AbsTick::new(now + 1 + rng.below(200) as i32);
                    e.borrow_mut().next = NextTick::At(t);
                }
                _ => {
                    // 同じ時点のままにはしない（同じなら無限に取り出される。前の実装でも同じ）
                    let t = AbsTick::new(now + 1 + rng.below(500) as i32);
                    e.borrow_mut().next = NextTick::At(t);
                }
            }
            w.queue.schedule(seq, e);
        }
        // 外からの操作（他の Elapse の process() の中など）: 遅らせる・消す
        for _ in 0..rng.below(3) {
            if w.elps.is_empty() {
                break;
            }
            let i = rng.below(w.elps.len() as u64) as usize;
            let e = w.elps[i].1.clone();
            if rng.chance(50) {
                let next = e.borrow().next;
                if let NextTick::At(t) = next {
                    e.borrow_mut().next = NextTick::At(t + 1 + rng.below(300) as i32);
                }
            } else {
                e.borrow_mut().destroy = true;
            }
        }
        // message の処理: 早めることもある。そのあと入れ直す
        if rng.chance(10) {
            let i = rng.below(w.elps.len() as u64) as usize;
            w.elps[i].1.borrow_mut().next = NextTick::At(AbsTick::new(now - 10));
            w.queue.reschedule_all(
                w.elps
                    .iter()
                    .map(|(s, e)| (*s, e.clone() as Rc<RefCell<dyn Elapse>>)),
            );
        }
        // 終わったものを elapse_vec から外す（キューには残っている）
        w.elps.retain(|(_, e)| !e.borrow().destroy);
        if w.elps.len() < 10 {
            w.add(&mut rng, now);
        }
    }
    assert!(picks > 300, "seed {seed}: picks {picks}");
}

#[test]
fn same_order_as_linear_scan() {
    for seed in 1..=50 {
        run(seed * 7919);
    }
}
