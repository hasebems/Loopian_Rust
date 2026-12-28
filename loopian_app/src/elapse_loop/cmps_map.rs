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
    max_msr: usize,  // ループの小節数。拍子が変わっても変えない
    max_beat: usize, // 1 小節の拍数。拍子が変わったら合わせる（fit_beat）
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
    /// 1 小節の拍数を beat_num に合わせる。和音は拍番号のまま並べ直し、
    /// 増えた拍は各小節の最後の拍の和音を延ばし（イベントは起こさない）、減った拍は捨てる
    pub fn fit_beat(&mut self, beat_num: usize) {
        if beat_num == self.max_beat || beat_num == 0 {
            return;
        }
        let grid = self.expand();
        let last = self.max_beat.saturating_sub(1);
        let mut new_grid: ChordGrid = vec![vec![None; beat_num]; self.max_msr];
        for (i, row) in new_grid.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = if j < self.max_beat {
                    grid[i][j].clone()
                } else {
                    grid[i][last].clone().map(|(c, _)| (c, false))
                };
            }
        }
        self.chord_list = Self::compress(&new_grid);
        self.max_beat = beat_num;
    }
    pub fn max_msr(&self) -> usize {
        self.max_msr
    }
    pub fn first_msr_num(&self) -> i32 {
        self.first_msr_num
    }
    pub fn set_first_msr_num(&mut self, first_msr_num: i32) {
        self.first_msr_num = first_msr_num;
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
        let loop_size = (self.max_msr as isize).max(1);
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
    /// 受け取った composition（消すことを含む）を始める小節（小節の予定から送られたもの）。
    /// None: 今のループの長さと比べて決める
    reserve_msr: Option<i32>,
    /// 鳴らし始める小節より前から始まっていたものとして、start の前倒しで作った cmps か
    started_before: bool,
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
            reserve_msr: None,
            started_before: false,
        }
    }
    /// start 直後の最初の msrtop の前に呼ぶ。start_msr: 鳴らし始める小節
    pub fn start(&mut self, start_msr: i32) {
        self.first_msr_num = start_msr;
        self.start_msr = Some(start_msr);
        self.started_before = false;
        self.state_reserve = true;
    }
    pub fn msrtop(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        // 受け取った composition を始める小節に、まだ着いていない
        let not_yet = !self.is_next_ready(crnt_);
        if self.state_reserve && (!not_yet || self.start_msr.is_some()) {
            // 前小節にて phrase/pattern 指定された時
            if self.before_start(crnt_) {
                // start 直後（鳴らし始める小節の前）、Variation 判定が Chord より1小節早く必要になるため、
                // cmps を前倒しで生成する
                self.new_loop(crnt_, estk);
                self.state_reserve = true;
            } else if self.start_msr.take().is_some() {
                // 鳴らし始める小節の頭
                self.state_reserve = not_yet;
                self.new_loop(crnt_, estk);
            } else if self.reserve_msr.is_some() {
                // 小節の予定で、始める小節に着いた時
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
                // 現在の Composition より新しい Composition の小節数が同じか多い場合、
                // 新しい Composition に更新する
                if self.next_max_msr() >= self.max_msr {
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
                let next = self.next_cmps.take();
                self.clear_cmp_prm();
                self.next_cmps = next.filter(|_| not_yet);
            }
        }
    }
    /// 受け取った composition（あれば）を、crnt_ の小節から始めてよいか
    fn is_next_ready(&self, crnt_: &CrntTick) -> bool {
        self.reserve_msr
            .is_none_or(|msr| msr <= self.loop_top_msr(crnt_))
    }
    /// 小節の予定から送られた composition を、msr 小節目から始めるか
    pub fn starts_at(&self, msr: i32) -> bool {
        self.reserve_msr == Some(msr)
    }
    /// Composition Event を受け取り、CompositionMap を生成する
    pub fn rcv_cmp(&mut self, msg: CmpData, tick_for_onemsr: i32, tick_for_onebeat: i32) {
        self.reserve_msr = (msg.measure != NOTHING).then_some(msg.measure as i32);
        if msg.evts.is_empty() && msg.whole_tick == 0 {
            self.next_cmps = None;
            self.clear_cmps_ev = true;
        } else {
            let max_msr = (msg.whole_tick as i32 / tick_for_onemsr) as usize;
            let max_beat = (tick_for_onemsr / tick_for_onebeat) as usize;
            let mut nxt = CompositionMap::new(msg.evts, msg.whole_tick as i32, max_msr, max_beat);
            // 新しい CompositionMap の first_msr_num を設定
            nxt.set_first_msr_num(
                self.reserve_msr
                    .unwrap_or(self.first_msr_num + max_msr as i32),
            );
            self.next_cmps = Some(Box::new(nxt));
            self.clear_cmps_ev = false;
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
    /// 拍子が変わったときにコールされる。小節の数え方は続けたまま、1 小節の拍数を合わせる
    pub fn fit_meter(&mut self, beat_num: usize) {
        for cmp in [self.cmps.as_mut(), self.next_cmps.as_mut()]
            .into_iter()
            .flatten()
        {
            cmp.fit_beat(beat_num);
        }
        self.max_beat = beat_num as i32;
    }
    /// 今の拍子の 1 小節の拍数
    fn beat_num(estk: &ElapseStack) -> usize {
        let (tick_for_onemsr, tick_for_beat) = estk.tg().get_beat_tick();
        (tick_for_onemsr / tick_for_beat) as usize
    }
    /// 新たに Loop Obj.を生成
    fn new_loop(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        let ready = self.is_next_ready(crnt_);
        if let Some(nxcmps) = self.next_cmps.as_ref().filter(|_| ready) {
            #[cfg(feature = "verbose")]
            println!(
                "New Composition Loop! M:{:?},T:{:?}",
                crnt_.msr, crnt_.tick_in_msr
            );
            let top_msr = self.loop_top_msr(crnt_);
            let start_msr = self.reserve_msr.take();
            self.max_msr = nxcmps.max_msr() as i32;
            // 計測開始の更新。始まる小節を過ぎていれば、そこから繰り返していたものとして数える
            let passed = start_msr.map_or(0, |s| (top_msr - s) / self.max_msr.max(1));
            self.first_msr_num = start_msr.map_or(top_msr, |s| s + passed * self.max_msr.max(1));
            self.started_before = self.first_msr_num < top_msr;
            if passed > 0 && !self.do_loop {
                // 1 回限りのものが、もう終わっている
                self.clear_cmp_prm();
                return;
            }

            if self.max_msr == 0 {
                self.state_reserve = true; // 次小節冒頭で呼ばれるように
                self.cmps = None;
            } else {
                self.loop_id += 1;
                self.cmps = self.next_cmps.take();
                if let Some(ref mut cmp) = self.cmps {
                    cmp.set_first_msr_num(self.first_msr_num);
                }
            }
        } else if self.clear_cmps_ev && ready {
            self.reserve_msr = None;
            self.clear_cmp_prm();
            self.clear_cmps_ev = false;
        } else {
            // next_cmps が空の場合: sync のとき、あるいは start 直後に前倒し生成した cmps を、
            // 鳴らし始める小節で確定させる時（self.cmps はそのまま再生し、first_msr_num のみ更新する）
            if !std::mem::take(&mut self.started_before) {
                self.first_msr_num = self.loop_top_msr(crnt_);
            }
            if let Some(ref mut cmp) = self.cmps {
                cmp.set_first_msr_num(self.first_msr_num);
            }
        }
        // 受け取ってから拍子が変わっていることがあるので、今の拍子に合わせる
        self.fit_meter(Self::beat_num(estk));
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
    /// 新しい Composition を早送りして更新する
    fn proc_forward_cmps_by_evt(&mut self, estk: &mut ElapseStack) {
        self.max_msr = self.next_max_msr();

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
        self.fit_meter(Self::beat_num(estk));
        #[cfg(feature = "verbose")]
        println!("Replace Composition Loop! --max msr: {}", self.max_msr);
    }
    /// 次の Composition の小節数（なければ 0）
    fn next_max_msr(&self) -> i32 {
        self.next_cmps.as_ref().map_or(0, |c| c.max_msr() as i32)
    }

    /// 一度 Mediator（仲介者）を通してから、CompositionMap のサービスを利用する
    /// いずれ、未来の小節の情報を取得できるようにする (get_damper_ev_map はまだ、get_chord は済)
    /// cmps（現在）か next_cmps（未来）のどちらかを選択する
    pub fn get_damper_ev_map(&self, crnt_: &CrntTick, max_beat: usize) -> Vec<PedalPos> {
        if let Some(ref cmp) = self.cmps {
            cmp.gen_damper_ev_map(crnt_, max_beat)
        } else {
            vec![PedalPos::NoEvt; max_beat]
        }
    }
    pub fn get_chord(&self, designated_: &CrntTick) -> (i16, i16) {
        if self.reserve_msr.is_some_and(|msr| msr <= designated_.msr) {
            // 小節の予定で、指定された小節までに次の composition が始まる
            return self.next_cmps.as_ref().map_or((NO_ROOT, NO_TABLE), |cmp| {
                let (msr, beat) = cmp.loop_msr_beat(designated_);
                cmp.scan_chord(msr as usize, beat as usize)
            });
        }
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
        let cmps = if self.reserve_msr.is_some_and(|msr| msr <= crnt_.msr) {
            &mut self.next_cmps
        } else {
            &mut self.cmps
        };
        if let Some(cmp) = cmps {
            cmp.gen_vari_num(crnt_)
        } else {
            0
        }
    }
}
