//  Created by Hasebe Masahiko on 2025/05/03
//  Copyright (c) 2025 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use crate::cmd::txt2seq_cmps::*;
use crate::common::lpnlib::*;
use crate::elapse::elapse_part::PartBasicPrm;
use crate::elapse::stack_elapse::ElapseStack;
use crate::elapse::tickgen::CrntTick;

/// 1 拍ごとに展開した和音（[msr][beat]）。(和音, その拍にイベントがあるか)
type ChordGrid = Vec<Vec<Option<(ChordEvt, bool)>>>;

/// 和音が変わる拍・イベントのある拍
#[derive(Clone, Debug)]
struct ChordPoint {
    pos: (usize, usize), // ループ内の (小節, 拍)
    chord: ChordEvt,
    is_evt: bool, // この拍にイベントがある
}

//*******************************************************************
//          Composition Loop Struct
//*******************************************************************
#[derive(Clone, Debug)]
pub struct CompositionMap {
    // 和音は、ループ内の位置（小節, 拍）の昇順に、和音が変わる拍とイベントのある拍だけを持ち、二分探索で引く。
    // 位置を拍番号で持つので、拍子が変わっても和音は同じ拍番号に残る
    chord_list: Vec<ChordPoint>,
    vari_map: Vec<Option<i16>>,

    // for Composition
    first_msr_num: i32,
    chord_name: String,
    root_for_ui: i16,
    tbl_for_ui: i16,
    vari_num: i16,
    whole_tick: i32,
    max_msr: usize,
    max_beat: usize,
}
impl CompositionMap {
    pub fn new(evts: Vec<CmpEvt>, whole_tick: i32, max_msr: usize, max_beat: usize) -> Self {
        let (grid, vari_map) = Self::unfold_chord_evt(evts, max_msr, max_beat, whole_tick);
        Self {
            chord_list: Self::compress(&grid),
            vari_map,
            first_msr_num: 0,
            chord_name: String::new(),
            root_for_ui: NO_ROOT,
            tbl_for_ui: NO_TABLE,
            vari_num: 0,
            whole_tick,
            max_msr,
            max_beat,
        }
    }
    fn unfold_chord_evt(
        evts: Vec<CmpEvt>,
        msr: usize,
        beat: usize,
        whole_tick: i32,
    ) -> (ChordGrid, Vec<Option<i16>>) {
        let mut chord_map = vec![vec![None; beat]; msr];
        let mut vari_map = vec![None; msr];
        let tick_for_onemsr = whole_tick as usize / msr;
        let tick_for_onebeat = tick_for_onemsr / beat;
        let mut crnt_idx = 0;
        let mut last_chord = None;
        let max_len = evts.len();
        // 1小節の中に、1拍ごとに分けて、イベントを展開する
        for (i, chd_m_map) in chord_map.iter_mut().enumerate() {
            for (j, cell) in chd_m_map.iter_mut().enumerate() {
                let crnt_tick = (i * tick_for_onemsr + j * tick_for_onebeat) as i16;
                if crnt_idx < max_len && evts[crnt_idx].tick() <= crnt_tick {
                    // 同タイミングに複数イベントがある場合のため、loopにて処理
                    loop {
                        match &evts[crnt_idx] {
                            CmpEvt::Chord(cd) => {
                                *cell = Some((cd.clone(), true));
                                last_chord = Some(cd.clone());
                            }
                            CmpEvt::Vari(v) => {
                                vari_map[i] = Some(v.vari);
                            }
                            _ => {}
                        }
                        crnt_idx += 1;
                        if crnt_idx < max_len && evts[crnt_idx].tick() <= crnt_tick {
                            continue;
                        } else {
                            break;
                        }
                    }
                } else if let Some(ref evt) = last_chord {
                    *cell = Some((evt.clone(), false));
                }
            }
        }
        #[cfg(feature = "verbose")]
        println!("Unfolded Composition!");
        (chord_map, vari_map)
    }
    /// 拍ごとの和音から、和音が変わる拍とイベントのある拍だけを取り出す
    fn compress(grid: &ChordGrid) -> Vec<ChordPoint> {
        let mut list: Vec<ChordPoint> = Vec::new();
        for (i, row) in grid.iter().enumerate() {
            for (j, cell) in row.iter().enumerate() {
                if let Some((chord, is_evt)) = cell
                    && (*is_evt || list.last().is_none_or(|p| p.chord != *chord))
                {
                    list.push(ChordPoint {
                        pos: (i, j),
                        chord: chord.clone(),
                        is_evt: *is_evt,
                    });
                }
            }
        }
        list
    }
    /// 拍ごとの和音に戻す
    fn expand(&self) -> ChordGrid {
        (0..self.max_msr)
            .map(|i| (0..self.max_beat).map(|j| self.chord_at(i, j)).collect())
            .collect()
    }
    /// (msr, beat) の拍の和音と、その拍にイベントがあるか。範囲外と、最初の和音より前は None
    fn chord_at(&self, msr: usize, beat: usize) -> Option<(ChordEvt, bool)> {
        if msr >= self.max_msr || beat >= self.max_beat {
            return None;
        }
        let idx = self.chord_list.partition_point(|p| p.pos <= (msr, beat));
        let p = self.chord_list.get(idx.checked_sub(1)?)?;
        Some((p.chord.clone(), p.is_evt && p.pos == (msr, beat)))
    }
    pub fn reunfold(&mut self, new_beat: i32, whole_tick: i32) {
        // beat の変更に伴い、和音を拍番号のまま並べ直す。
        // 増えた拍は各小節の最後の拍を写し、減った拍は捨てる
        let grid = self.expand();
        let mut new_grid: ChordGrid = vec![vec![None; new_beat as usize]; self.max_msr];
        for (i, row) in new_grid.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = grid[i]
                    .get(j.min(self.max_beat.saturating_sub(1)))
                    .cloned()
                    .flatten();
            }
        }
        self.chord_list = Self::compress(&new_grid);
        self.max_beat = new_beat as usize;
        self.whole_tick = whole_tick;
    }
    pub fn first_msr_num(&self) -> i32 {
        self.first_msr_num
    }
    pub fn set_first_msr_num(&mut self, first_msr_num: i32) {
        self.first_msr_num = first_msr_num;
    }
    pub fn whole_tick(&self) -> i32 {
        self.whole_tick
    }
    fn check_msr_beat(msr: isize, beat: isize) -> (isize, isize) {
        if !(0..=100).contains(&msr) || !(0..=20).contains(&beat) {
            // ありえない値
            panic!("Unexpected Number: msr={}, beat={}", msr, beat);
        }
        (msr, beat)
    }
    pub fn loop_msr_beat(&self, crnt_: &CrntTick) -> (isize, isize) {
        let max_beat = self.max_beat.max(1);
        let tick_for_onebeat = (crnt_.tick_for_onemsr / (max_beat as i32)).max(1);
        let mut beat = (crnt_.tick_in_msr / tick_for_onebeat) as isize;
        let max_beat_idx = max_beat.saturating_sub(1) as isize;
        if beat < 0 {
            beat = 0;
        } else if beat > max_beat_idx {
            beat = max_beat_idx;
        }
        let loop_size = (self.whole_tick as isize / (crnt_.tick_for_onemsr as isize).max(1)).max(1);
        let mut msr = if crnt_.msr >= self.first_msr_num {
            (crnt_.msr - self.first_msr_num) as isize
        } else {
            0 // 次の小節が１小節目
        };
        while msr >= loop_size {
            msr -= loop_size;
        }
        Self::check_msr_beat(msr, beat)
    }
    pub fn gen_damper_ev_map(&self, crnt_: &CrntTick, max_beat: usize) -> Vec<PedalPos> {
        let cmsr = if crnt_.msr >= self.first_msr_num {
            (crnt_.msr - self.first_msr_num) as usize
        } else {
            1 // 1小節目から開始
        };
        // 和音のイベントから Damper 情報を生成する
        let mut damper_map = vec![PedalPos::NoEvt; max_beat];
        for (j, damper) in damper_map.iter_mut().enumerate() {
            if matches!(self.chord_at(cmsr, j), Some((c, true)) if c.tbl != NO_PED_TBL_NUM) {
                *damper = PedalPos::Full;
            }
        }
        #[cfg(feature = "verbose")]
        println!("<gen_damper_ev_map for Damper> damper_map={:?}", damper_map);
        damper_map
    }
    pub fn gen_vari_num(&mut self, crnt_: &CrntTick) -> i16 {
        let (msr, _beat) = self.loop_msr_beat(crnt_);
        self.vari_map[msr as usize].unwrap_or(0)
    }
    /// 指定されたタイミングの Chord の root/table を探す
    pub fn scan_chord(&self, crnt_msr: usize, crnt_beat: usize) -> (i16, i16) {
        if self.max_msr == 0 || self.max_beat == 0 {
            return (0, NO_PED_TBL_NUM);
        }
        let msr = crnt_msr.min(self.max_msr - 1);
        let beat = crnt_beat.min(self.max_beat - 1);
        // その拍か、それより前で最後の和音
        let (root, tbl) = self
            .chord_at(msr, beat)
            .map_or((0, NO_PED_TBL_NUM), |(c, _)| (c.root, c.tbl));
        //println!("$$$Chord Data -> root:{}, tbl:{}", root, tbl);
        (root, tbl)
    }
    /// 表示用に定期的に呼ばれ、root と tbl を更新する
    pub fn gen_chord_name(&mut self, crnt_: &CrntTick) -> String {
        let (msr, beat) = self.loop_msr_beat(crnt_);
        let (root, tbl) = self
            .chord_at(msr as usize, beat as usize)
            .map_or((NO_ROOT, NO_TABLE), |(c, _)| (c.root, c.tbl));

        if root != self.root_for_ui || tbl != self.tbl_for_ui {
            // 変化があった場合
            self.root_for_ui = root;
            self.tbl_for_ui = tbl;
            self.prepare_for_display();

            let num = self.vari_num;
            let num_str = if num == 0 {
                ""
            } else {
                &("@".to_string() + self.vari_num.to_string().as_str())
            };
            #[cfg(feature = "verbose")]
            println!(
                "###Chord Data: {}, {}, {}",
                self.chord_name, self.root_for_ui, self.tbl_for_ui
            );
            self.chord_name.clone() + num_str
        } else {
            // 変化がない場合は、前回の値を返す
            self.chord_name.clone()
        }
    }
    fn prepare_for_display(&mut self) {
        // generate chord name 'character' for display
        let tbl_num = self.tbl_for_ui;
        let tbl_name = get_table_name(tbl_num);
        let cname = tbl_name.to_string();
        if cname.chars().nth(0).unwrap_or(' ') == '_' {
            let root_index = ((self.root_for_ui - 1) / 3) as usize;
            let alteration = (self.root_for_ui + 1) % 3;
            let mut root = get_root_name(root_index).to_string();
            if alteration == 1 {
                root += "#";
            } else if alteration == 2 {
                root += "b";
            }
            self.chord_name = root.to_string() + &cname[1..];
        } else {
            self.chord_name = cname;
        }
    }
}

//*******************************************************************
//          Composition Loop Mediator Struct
//*******************************************************************
pub struct CmpsLoopMediator {
    pub state_reserve: bool,
    clear_cmps_ev: bool, // clear されたかどうか
    first_msr_num: i32,
    start_msr: Option<i32>, // start 直後、鳴らし始める小節（その小節の頭に着くまで）
    loop_id: u32,           // loop sid
    cmps: Option<Box<CompositionMap>>,
    do_loop: bool,
    max_msr: i32,
    max_beat: i32,
    next_cmps: Option<Box<CompositionMap>>,
}
impl CmpsLoopMediator {
    pub fn new() -> Self {
        Self {
            state_reserve: false,
            clear_cmps_ev: false,
            first_msr_num: 1,
            start_msr: None,
            loop_id: 0,
            cmps: None,
            do_loop: true,
            max_msr: 0,
            max_beat: 0,
            next_cmps: None,
        }
    }
    /// start 直後の最初の msrtop の前に呼ぶ。start_msr: 鳴らし始める小節
    pub fn start(&mut self, start_msr: i32) {
        self.first_msr_num = start_msr;
        self.start_msr = Some(start_msr);
        self.state_reserve = true;
    }
    pub fn msrtop(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        if self.state_reserve {
            // 前小節にて phrase/pattern 指定された時
            if self.before_start(crnt_) {
                // start 直後（鳴らし始める小節の前）、Variation 判定が Chord より1小節早く必要になるため、
                // cmps を前倒しで生成する
                self.new_loop(crnt_, estk);
                self.state_reserve = true;
            } else if self.start_msr.take().is_some() {
                // 鳴らし始める小節の頭
                self.state_reserve = false;
                self.new_loop(crnt_, estk);
            } else if self.max_msr == 0 {
                // データのない状態で start し、今回初めて指定された時
                self.state_reserve = false;
                self.new_loop(crnt_, estk);
            } else if self.max_msr != 0 && (crnt_.msr - self.first_msr_num) % (self.max_msr) == 0 {
                // 前小節にて Loop Obj が終了した時
                self.state_reserve = false;
                self.new_loop(crnt_, estk);
            } else if self.max_msr != 0 && pbp.sync_flag {
                // sync コマンドによる強制リセット
                self.state_reserve = false;
                self.new_loop(crnt_, estk);
            } else {
                // 現在の Loop Obj が終了していない時
                // 現在の Phrase より新しい Phrase の whole_tick が大きい場合、
                // 新しい Phrase に更新する
                if self.next_whole_tick() >= self.whole_tick() {
                    self.state_reserve = false;
                    self.proc_forward_cmps_by_evt(estk);
                }
            }
        } else if self.max_msr != 0 && (crnt_.msr - self.first_msr_num) % self.max_msr == 0 {
            // Loop Obj が終了した時
            if self.do_loop {
                // 同じ Loop.Obj を再生する
                self.stay_loop(crnt_);
            } else {
                self.clear_cmp_prm();
            }
        }
    }
    /// Composition Event を受け取り、CompositionMap を生成する
    pub fn rcv_cmp(&mut self, msg: CmpData, tick_for_onemsr: i32, tick_for_onebeat: i32) {
        if msg.evts.is_empty() && msg.whole_tick == 0 {
            self.next_cmps = None;
            self.clear_cmps_ev = true;
        } else {
            let max_msr = (msg.whole_tick as i32 / tick_for_onemsr) as usize;
            let max_beat = (tick_for_onemsr / tick_for_onebeat) as usize;
            self.next_cmps = Some(Box::new(CompositionMap::new(
                msg.evts,
                msg.whole_tick as i32,
                max_msr,
                max_beat,
            )));
            // 新しい CompositionMap の first_msr_num を設定
            if let Some(ref mut nxt) = self.next_cmps {
                let fm = self.first_msr_num + msg.whole_tick as i32 / tick_for_onemsr;
                nxt.set_first_msr_num(fm);
            }
        }
        #[cfg(feature = "verbose")]
        println!("Received next_cmps > {:?}", self.next_cmps);
        self.do_loop = msg.do_loop;
        self.state_reserve = true;
    }
    fn clear_cmp_prm(&mut self) {
        self.first_msr_num = 0;
        self.max_msr = 0;
        self.max_beat = 0;
        self.cmps = None;
        self.next_cmps = None;
        self.do_loop = true;
    }
    /// 新たに Loop Obj.を生成
    fn new_loop(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        if let Some(ref nxcmps) = self.next_cmps {
            #[cfg(feature = "verbose")]
            println!(
                "New Composition Loop! M:{:?},T:{:?}",
                crnt_.msr, crnt_.tick_in_msr
            );
            self.first_msr_num = self.loop_top_msr(crnt_); // 計測開始の更新
            let whole_tick = nxcmps.whole_tick();
            let (tick_for_onemsr, tick_for_beat) = estk.tg().get_beat_tick();
            (self.max_msr, self.max_beat) =
                Self::calc_msr_beat(whole_tick, tick_for_onemsr, tick_for_beat);

            if whole_tick == 0 {
                self.state_reserve = true; // 次小節冒頭で呼ばれるように
                self.cmps = None;
            } else {
                self.loop_id += 1;
                self.cmps = self.next_cmps.take();
                if let Some(ref mut cmp) = self.cmps {
                    cmp.set_first_msr_num(self.first_msr_num);
                }
            }
        } else if self.clear_cmps_ev {
            self.clear_cmp_prm();
            self.clear_cmps_ev = false;
        } else {
            // next_cmps が空の場合: 拍子が変わってイベントが発生したとき、
            // あるいは start 直後に前倒し生成した cmps を、鳴らし始める小節で確定させる時
            // (いずれも self.cmps はそのまま再生し、first_msr_num/beat 情報のみ更新する)
            self.first_msr_num = self.loop_top_msr(crnt_);
            let mut max_msr = 0;
            let mut max_beat = 0;
            if let Some(ref mut cmp) = self.cmps {
                cmp.set_first_msr_num(self.first_msr_num);
                max_msr = cmp.max_msr as i32;
                max_beat = cmp.max_beat as i32;
            }
            let (tick_for_onemsr, tick_for_beat) = estk.tg().get_beat_tick();
            let whole_tick = max_msr * tick_for_onemsr;
            let (_new_msr, new_beat) =
                Self::calc_msr_beat(whole_tick, tick_for_onemsr, tick_for_beat);
            if max_beat != new_beat {
                // 拍子が変わっていたら、Chord Map を更新する
                if let Some(ref mut cmp) = self.cmps {
                    cmp.reunfold(new_beat, whole_tick);
                }
            }
        }
    }
    /// start 直後で、鳴らし始める小節の前か
    fn before_start(&self, crnt_: &CrntTick) -> bool {
        matches!(self.start_msr, Some(s) if crnt_.msr < s)
    }
    /// 新しいループの最初の小節（start 直後の前倒しでは、鳴らし始める小節）
    fn loop_top_msr(&self, crnt_: &CrntTick) -> i32 {
        match self.start_msr {
            Some(s) if crnt_.msr < s => s,
            _ => crnt_.msr,
        }
    }
    fn stay_loop(&mut self, crnt_: &CrntTick) {
        self.first_msr_num = crnt_.msr;
        if let Some(ref mut cmp) = self.cmps {
            cmp.set_first_msr_num(self.first_msr_num);
        }
    }
    /// 新しい Phrase を早送りして更新する
    fn proc_forward_cmps_by_evt(&mut self, estk: &mut ElapseStack) {
        // その時の beat 情報で、whole_tick を loop_measure に換算
        let whole_tick = if let Some(ref nxcmps) = self.next_cmps {
            nxcmps.whole_tick()
        } else {
            0
        };
        let (tick_for_onemsr, tick_for_beat) = estk.tg().get_beat_tick();
        (self.max_msr, self.max_beat) =
            Self::calc_msr_beat(whole_tick, tick_for_onemsr, tick_for_beat);

        // Composition の更新
        self.loop_id += 1;
        let mut fmsrnum = 0;
        if let Some(ref mut cmp) = self.cmps {
            fmsrnum = cmp.first_msr_num();
        }
        self.cmps = self.next_cmps.take();
        if let Some(ref mut cmp) = self.cmps {
            cmp.set_first_msr_num(fmsrnum);
        }
        #[cfg(feature = "verbose")]
        println!("Replace Composition Loop! --whole tick: {whole_tick}");
    }
    /// whole_tick を loop_measure と beat に換算する
    fn calc_msr_beat(whole_tick: i32, tick_for_onemsr: i32, tick_for_beat: i32) -> (i32, i32) {
        // その時の beat 情報で、whole_tick を loop_measure に換算
        let plus_one = if whole_tick % tick_for_onemsr == 0 {
            0
        } else {
            1
        };
        (
            whole_tick / tick_for_onemsr + plus_one,
            tick_for_onemsr / tick_for_beat,
        )
    }
    fn next_whole_tick(&self) -> i32 {
        if let Some(ref nxcmps) = self.next_cmps {
            nxcmps.whole_tick()
        } else {
            0
        }
    }
    fn whole_tick(&self) -> i32 {
        if let Some(ref cmp) = self.cmps {
            cmp.whole_tick()
        } else {
            0
        }
    }

    /// 一度 Mediator（仲介者）を通してから、CompositionMap のサービスを利用する
    /// Not Yet:
    /// いずれ、未来の小節の情報を取得できるようにする
    /// cmps（現在）か next_cmps（未来）のどちらかを選択する
    pub fn get_damper_ev_map(&self, crnt_: &CrntTick, max_beat: usize) -> Vec<PedalPos> {
        if let Some(ref cmp) = self.cmps {
            cmp.gen_damper_ev_map(crnt_, max_beat)
        } else {
            vec![PedalPos::NoEvt; max_beat]
        }
    }
    pub fn get_chord(&self, designated_: &CrntTick) -> (i16, i16) {
        if designated_.msr >= self.first_msr_num + self.max_msr {
            // 指定された小節が、ループサイズを超えている場合 & 現在 Composition Loop が存在する場合
            if self.cmps.is_some()
                && let Some(ref cmp) = self.next_cmps
            {
                let (msr, beat) = cmp.loop_msr_beat(designated_);
                return cmp.scan_chord(msr as usize, beat as usize);
            }
        }
        // 現在と同じ Composition Loop から、情報を取得する
        if let Some(ref cmp) = self.cmps {
            let (msr, beat) = cmp.loop_msr_beat(designated_);
            cmp.scan_chord(msr as usize, beat as usize)
        } else {
            (NO_ROOT, NO_TABLE)
        }
    }
    pub fn get_chord_name(&mut self, crnt_: &CrntTick) -> String {
        if let Some(ref mut cmp) = self.cmps {
            cmp.gen_chord_name(crnt_)
        } else {
            "-".to_string()
        }
    }
    pub fn get_vari_num(&mut self, crnt_: &CrntTick) -> i16 {
        if let Some(ref mut cmp) = self.cmps {
            cmp.gen_vari_num(crnt_)
        } else {
            0
        }
    }
}
