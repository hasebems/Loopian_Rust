#![cfg(test)]
//! ステップ 3: CompositionMap を、拍ごとの表（[msr][beat]）から、和音が変わる拍だけの昇順の配列 + 二分探索に
//! 変えた。前の表の作り方（unfold_chord_pedal_evt / reunfold）をここに残し、ランダムな和音の並びと拍子の変更に
//! 対して、scan_chord と gen_damper_ev_map が同じ結果を返すことを確かめる。
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::common::lpnlib::*;
use crate::elapse::tickgen::CrntTick;
use crate::elapse_loop::cmps_map::CompositionMap;

type Grid = Vec<Vec<Option<(ChordEvt, bool)>>>;

/// 前の CompositionMap の和音の表
struct RefMap {
    grid: Grid,
    max_msr: usize,
    max_beat: usize,
}
impl RefMap {
    fn new(evts: &[CmpEvt], whole_tick: i32, msr: usize, beat: usize) -> Self {
        let mut chord_map = vec![vec![None; beat]; msr];
        let tick_for_onemsr = whole_tick as usize / msr;
        let tick_for_onebeat = tick_for_onemsr / beat;
        let mut crnt_idx = 0;
        let mut last_chord = None;
        let max_len = evts.len();
        for (i, chd_m_map) in chord_map.iter_mut().enumerate() {
            for (j, cell) in chd_m_map.iter_mut().enumerate() {
                let crnt_tick = (i * tick_for_onemsr + j * tick_for_onebeat) as i16;
                if crnt_idx < max_len && evts[crnt_idx].tick() <= crnt_tick {
                    loop {
                        if let CmpEvt::Chord(cd) = &evts[crnt_idx] {
                            *cell = Some((cd.clone(), true));
                            last_chord = Some(cd.clone());
                        }
                        crnt_idx += 1;
                        if !(crnt_idx < max_len && evts[crnt_idx].tick() <= crnt_tick) {
                            break;
                        }
                    }
                } else if let Some(ref evt) = last_chord {
                    *cell = Some((evt.clone(), false));
                }
            }
        }
        Self {
            grid: chord_map,
            max_msr: msr,
            max_beat: beat,
        }
    }
    fn reunfold(&mut self, new_beat: usize) {
        let mut new_map = vec![vec![None; new_beat]; self.max_msr];
        for (i, row) in new_map.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                if j >= self.max_beat {
                    // 増えた拍は最後の拍の和音を延ばす（イベントは起こさない）
                    *cell = self.grid[i][self.max_beat - 1]
                        .clone()
                        .map(|(c, _)| (c, false));
                } else {
                    *cell = self.grid[i][j].clone();
                }
            }
        }
        self.grid = new_map;
        self.max_beat = new_beat;
    }
    fn scan_chord(&self, crnt_msr: usize, crnt_beat: usize) -> (i16, i16) {
        let mut msr = crnt_msr.min(self.max_msr - 1) as isize;
        let mut beat = crnt_beat.min(self.max_beat - 1) as isize;
        loop {
            if let Some(Some(c)) = self
                .grid
                .get(msr as usize)
                .and_then(|r| r.get(beat as usize))
            {
                return (c.0.root, c.0.tbl);
            }
            beat -= 1;
            if beat < 0 {
                msr -= 1;
                if msr < 0 {
                    return (0, NO_PED_TBL_NUM);
                }
                beat = (self.max_beat - 1) as isize;
            }
        }
    }
    fn damper(&self, cmsr: usize, max_beat: usize) -> Vec<PedalPos> {
        let mut damper_map = vec![PedalPos::NoEvt; max_beat];
        if self.max_msr > cmsr {
            for (j, damper) in damper_map.iter_mut().enumerate() {
                if matches!(&self.grid[cmsr][j], Some(c) if c.1 && c.0.tbl != NO_PED_TBL_NUM) {
                    *damper = PedalPos::Full;
                }
            }
        }
        damper_map
    }
}

fn random_evts(rng: &mut StdRng, whole_tick: i32) -> Vec<CmpEvt> {
    let mut tick = 0;
    let mut evts = Vec::new();
    // 同じ和音が続く・同じ時点に複数・拍の途中、を含める
    while tick < whole_tick {
        let root = rng.random_range(0..3) * 3 + 1;
        let tbl = if rng.random_bool(0.2) {
            NO_PED_TBL_NUM
        } else {
            rng.random_range(0..3)
        };
        evts.push(CmpEvt::Chord(ChordEvt {
            tick: tick as i16,
            root,
            tbl,
        }));
        tick += [0, 120, 240, 480, 480, 960, 1920][rng.random_range(0..7)];
    }
    evts
}

#[test]
fn same_as_grid() {
    let mut rng = StdRng::seed_from_u64(260_1129);
    for _ in 0..300 {
        let max_beat = rng.random_range(2..=6);
        let max_msr = rng.random_range(1..=5);
        let whole_tick = (max_beat * 480 * max_msr) as i32;
        let evts = random_evts(&mut rng, whole_tick);
        let mut refm = RefMap::new(&evts, whole_tick, max_msr, max_beat);
        let mut cmap = CompositionMap::new(evts, whole_tick, max_msr, max_beat);
        for step in 0..3 {
            if step > 0 {
                // 拍子の変更（拍の数を増やす・減らす）
                let new_beat = rng.random_range(1..=7);
                refm.reunfold(new_beat);
                cmap.fit_beat(new_beat);
            }
            for m in 0..max_msr + 2 {
                for b in 0..refm.max_beat + 2 {
                    assert_eq!(cmap.scan_chord(m, b), refm.scan_chord(m, b), "m{m} b{b}");
                }
                let crnt = CrntTick {
                    msr: m as i32,
                    ..Default::default()
                };
                assert_eq!(
                    cmap.gen_damper_ev_map(&crnt, refm.max_beat),
                    refm.damper(m, refm.max_beat),
                    "m{m}"
                );
            }
        }
    }
}
